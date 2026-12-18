// Kein Konsolenfenster im Release-Build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod hub;
mod sys;
mod tray;
mod update;

use hub::{hub, Hub};
use log::{info, warn};
use mos_hid::{Manager as HidManager, Probe};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

/// %APPDATA%\MoS Hub\
fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("MoS Hub")
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Overlay oben rechts auf dem Hauptbildschirm ein- oder ausblenden.
pub fn toggle_overlay(app: &AppHandle) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    if let (Ok(Some(m)), Ok(size)) = (w.primary_monitor(), w.outer_size()) {
        let margin = (24.0 * m.scale_factor()) as i32;
        let x = m.position().x + m.size().width as i32 - size.width as i32 - margin;
        let y = m.position().y + margin;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    let _ = w.show();
}

fn parse_shortcut(keys: &str) -> Result<Option<Shortcut>, String> {
    let keys = keys.trim();
    if keys.is_empty() {
        return Ok(None);
    }
    keys.parse().map(Some).map_err(|_| format!("Das Kürzel „{keys}“ kenne ich nicht. Beispiel: Alt+O"))
}

/// Overlay- und Mikrofon-Kürzel neu registrieren.
pub fn register_hotkeys(app: &AppHandle, overlay: &str, mic: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let (o, m) = (parse_shortcut(overlay)?, parse_shortcut(mic)?);
    if o.is_some() && o == m {
        return Err("Overlay und Mikrofon brauchen verschiedene Kürzel".into());
    }
    for (sc, keys) in [(o, overlay), (m, mic)] {
        if let Some(sc) = sc {
            gs.register(sc).map_err(|e| format!("Kürzel „{}“ ist schon belegt: {e}", keys.trim()))?;
        }
    }
    Ok(())
}

/// Mikrofon stumm schalten oder wieder an. Der Zustand zeigt sich im Tray-Icon (roter Punkt).
pub fn toggle_mic(app: &AppHandle) {
    let h = hub(app);
    let target = h
        .devices
        .lock()
        .unwrap()
        .values()
        .find(|d| d.info.kind == mos_core::DeviceKind::Microphone && d.conn != mos_core::ConnState::Disconnected)
        .map(|d| (d.info.id.clone(), d.state.get("mute").and_then(|v| v.as_bool()).unwrap_or(false)));
    match target {
        Some((id, muted)) => {
            info!("Mikrofon {}", if muted { "an" } else { "stumm" });
            h.mgr().send(mos_hid::Cmd::Apply { id, key: "mute".into(), value: serde_json::json!(!muted) });
        }
        None => warn!("Mikrofon-Kürzel: kein Mikrofon gefunden"),
    }
}

pub fn set_autostart(app: &AppHandle, on: bool) {
    let al = app.autolaunch();
    let res = if on { al.enable() } else { al.disable() };
    if let Err(e) = res {
        warn!("Autostart: {e}");
    }
}

/// Alle 2 Sekunden: Profil zum Spiel im Vordergrund wählen; alle 10 Sekunden Geändertes speichern.
fn spawn_background(app: AppHandle) {
    std::thread::Builder::new()
        .name("mos-background".into())
        .spawn(move || {
            let mut tick = 0u64;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                tick += 1;
                let h = hub(&app);
                if tick % 5 == 0 {
                    h.persist();
                }
                let auto = h.settings.lock().unwrap().auto_profiles;
                if auto {
                    auto_profile(&app, &h);
                }
            }
        })
        .expect("Hintergrund-Thread");
}

fn auto_profile(app: &AppHandle, h: &Hub) {
    let fg = sys::foreground_exe();
    let target = fg.as_deref().and_then(|exe| h.profiles.lock().unwrap().for_exe(exe).map(|p| (p.id.clone(), exe.to_string())));
    let active = h.profiles.lock().unwrap().active.clone();
    match target {
        Some((id, exe)) => {
            if id != active {
                info!("{exe} im Vordergrund: Profil {id}");
                *h.auto_exe.lock().unwrap() = Some(exe);
                let _ = h.activate_profile(app, &id);
            }
        }
        None => {
            // Zurück zum selbst gewählten Profil erst, wenn das Spiel wirklich beendet ist (nicht beim Alt+Tab).
            let auto = h.auto_exe.lock().unwrap().clone();
            if let Some(exe) = auto {
                if !sys::process_names().contains(&exe) {
                    *h.auto_exe.lock().unwrap() = None;
                    let manual = h.manual.lock().unwrap().clone();
                    if manual != active {
                        info!("{exe} beendet: zurück zu {manual}");
                        let _ = h.activate_profile(app, &manual);
                    }
                }
            }
        }
    }
}

fn main() {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(dir.join("logs"));
    let minimized_start = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        // Muss das erste Plugin sein: ein zweiter Start holt nur das Fenster nach vorn.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(Target::new(TargetKind::Folder { path: dir.join("logs"), file_name: Some("moshub".into()) }))
                .target(Target::new(TargetKind::Stdout))
                .level(log::LevelFilter::Info)
                .max_file_size(512_000)
                .rotation_strategy(RotationStrategy::KeepOne)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let mic = parse_shortcut(&hub(app).settings.lock().unwrap().mic_hotkey).ok().flatten();
                    if mic.as_ref() == Some(shortcut) {
                        toggle_mic(app);
                    } else {
                        toggle_overlay(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Hub::load(dir))
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::apply,
            commands::refresh,
            commands::save_settings,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::activate_profile,
            commands::export_profiles,
            commands::import_profiles,
            commands::diagnostics,
            commands::capture_foreground,
            commands::conflicts,
            commands::toggle_overlay,
            commands::check_update,
            commands::install_update,
            commands::pending_update,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let h = hub(&handle);
            let settings = h.settings.lock().unwrap().clone();
            info!("MoS Hub {} startet", handle.package_info().version);

            let probes: Vec<Box<dyn Probe>> = vec![
                Box::new(mos_drv_a50::A50Probe),
                Box::new(mos_drv_atk::AtkProbe),
                Box::new(mos_drv_via::ViaProbe),
                Box::new(mos_drv_ds::DsProbe),
            ];
            let discovers = mos_drv_win::discovers();
            let virtuals = if settings.demo_devices { mos_drv_mock::all() } else { Vec::new() };
            let emit_handle = handle.clone();
            let mgr = HidManager::start(probes, discovers, virtuals, move |ev| hub(&emit_handle).on_event(&emit_handle, ev));
            let _ = h.mgr.set(mgr);
            // Geräte, die schon vor dem Eintragen des Managers gemeldet wurden, bekommen jetzt ihr Profil.
            let early: Vec<_> = h.devices.lock().unwrap().values().map(|d| (d.info.id.clone(), d.info.kind)).collect();
            for (id, kind) in early {
                h.apply_profile_to(&id, kind);
            }

            tray::create(&handle)?;
            if let Err(e) = register_hotkeys(&handle, &settings.overlay_hotkey, &settings.mic_hotkey) {
                warn!("{e}");
            }
            if settings.autostart != handle.autolaunch().is_enabled().unwrap_or(!settings.autostart) {
                set_autostart(&handle, settings.autostart);
            }
            if !(minimized_start && settings.start_minimized) {
                show_main(&handle);
            }
            spawn_background(handle.clone());
            update::spawn_auto_check(handle.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Schließen = in den Tray. Beenden geht über das Tray-Menü.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("MoS Hub konnte nicht starten");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(m) = hub(app).mgr.get() {
                m.send(mos_hid::Cmd::Shutdown);
            }
            hub(app).persist();
        }
    });
}
