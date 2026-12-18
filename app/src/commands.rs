//! Befehle, die die Oberfläche aufruft (`invoke`).

use crate::hub::{Hub, Snapshot};
use log::info;
use mos_core::{Profile, Settings};
use mos_hid::Cmd;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tauri::{AppHandle, Emitter, Manager, State};

type R<T> = Result<T, String>;

/// Diese Werte leben im Speicher der Tastatur, nicht im Profil.
/// Werte, die nicht ins Profil gehören: Belegung und Makros liegen in der Tastatur, Stumm und Mikrofon-Wahl gelten immer.
const NOT_IN_PROFILE: [&str; 5] = ["keymap", "macros", "mute", "input", "volume"];

#[tauri::command]
pub fn snapshot(app: AppHandle, hub: State<'_, Hub>) -> Snapshot {
    hub.snapshot(app.package_info().version.to_string())
}

#[tauri::command]
pub fn apply(hub: State<'_, Hub>, id: String, key: String, value: Value) -> R<()> {
    let (kind, writable, name) = {
        let devs = hub.devices.lock().unwrap();
        let d = devs.get(&id).ok_or("Gerät nicht gefunden")?;
        let cap = d.caps.iter().find(|c| c.key == key).ok_or_else(|| format!("{} kennt „{key}“ nicht", d.info.name))?;
        (d.info.kind, cap.writable, d.info.name.clone())
    };
    if !writable {
        return Err(format!("„{key}“ lässt sich nur lesen"));
    }
    if !id.starts_with("demo-") && !hub.settings.lock().unwrap().may_write(kind) {
        return Err(format!("Schreiben an {name} ist in den Einstellungen ausgeschaltet"));
    }
    if !NOT_IN_PROFILE.contains(&key.as_str()) {
        {
            let mut p = hub.profiles.lock().unwrap();
            p.active_mut().values.entry(kind.as_str().to_string()).or_default().insert(key.clone(), value.clone());
        }
        hub.mark_profiles_dirty();
        if let Some(d) = hub.devices.lock().unwrap().get_mut(&id) {
            d.state.insert(key.clone(), value.clone());
        }
    }
    hub.mgr().send(Cmd::Apply { id, key, value });
    Ok(())
}

#[tauri::command]
pub fn refresh(hub: State<'_, Hub>, id: String) {
    hub.mgr().send(Cmd::Refresh(Some(id)));
}

#[tauri::command]
pub fn save_settings(app: AppHandle, hub: State<'_, Hub>, settings: Settings) -> R<Settings> {
    let old = hub.settings.lock().unwrap().clone();
    if settings.overlay_hotkey != old.overlay_hotkey || settings.mic_hotkey != old.mic_hotkey {
        crate::register_hotkeys(&app, &settings.overlay_hotkey, &settings.mic_hotkey)?;
    }
    if settings.autostart != old.autostart {
        crate::set_autostart(&app, settings.autostart);
    }
    *hub.settings.lock().unwrap() = settings.clone();
    hub.save_settings();
    info!("Einstellungen gespeichert");
    Ok(settings)
}

#[tauri::command]
pub fn create_profile(app: AppHandle, hub: State<'_, Hub>, name: String) -> R<Profile> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name fehlt".into());
    }
    let p = {
        let mut store = hub.profiles.lock().unwrap();
        let p = Profile { id: store.new_id(name), name: name.into(), exe: None, values: BTreeMap::new() };
        store.profiles.push(p.clone());
        p
    };
    hub.mark_profiles_dirty();
    crate::tray::refresh(&app);
    Ok(p)
}

/// Nur Name und Programmdatei übernehmen. Die Werte verwaltet Rust.
#[tauri::command]
pub fn update_profile(app: AppHandle, hub: State<'_, Hub>, profile: Profile) -> R<()> {
    {
        let mut store = hub.profiles.lock().unwrap();
        let p = store.profiles.iter_mut().find(|p| p.id == profile.id).ok_or("Profil gibt es nicht")?;
        p.name = profile.name.trim().to_string();
        p.exe = if p.id == "default" { None } else { profile.exe.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()) };
    }
    hub.mark_profiles_dirty();
    crate::tray::refresh(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_profile(app: AppHandle, hub: State<'_, Hub>, id: String) -> R<()> {
    if id == "default" {
        return Err("Das Standardprofil bleibt".into());
    }
    let was_active = {
        let mut store = hub.profiles.lock().unwrap();
        store.profiles.retain(|p| p.id != id);
        store.active == id
    };
    hub.mark_profiles_dirty();
    if was_active {
        *hub.manual.lock().unwrap() = "default".into();
        hub.activate_profile(&app, "default")?;
    } else {
        crate::tray::refresh(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn activate_profile(app: AppHandle, hub: State<'_, Hub>, id: String) -> R<()> {
    *hub.manual.lock().unwrap() = id.clone();
    *hub.auto_exe.lock().unwrap() = None;
    hub.activate_profile(&app, &id)
}

#[tauri::command]
pub fn export_profiles(hub: State<'_, Hub>) -> R<String> {
    let store = hub.profiles.lock().unwrap();
    serde_json::to_string_pretty(&json!({ "app": "MoS Hub", "version": store.version, "profiles": store.profiles })).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_profiles(app: AppHandle, hub: State<'_, Hub>, json: String) -> R<Vec<Profile>> {
    let data: Value = serde_json::from_str(&json).map_err(|e| format!("Keine gültige Datei: {e}"))?;
    let incoming: Vec<Profile> = serde_json::from_value(data["profiles"].clone()).map_err(|e| format!("Keine Profile gefunden: {e}"))?;
    let list = {
        let mut store = hub.profiles.lock().unwrap();
        for mut p in incoming.into_iter().filter(|p| p.id != "default") {
            if store.profiles.iter().any(|q| q.id == p.id) {
                p.id = store.new_id(&p.name);
                p.name = format!("{} (importiert)", p.name);
            }
            store.profiles.push(p);
        }
        store.profiles.clone()
    };
    hub.mark_profiles_dirty();
    crate::tray::refresh(&app);
    let _ = app.emit("profiles", &list);
    Ok(list)
}

#[tauri::command(async)]
pub fn diagnostics(app: AppHandle) -> String {
    let hub = app.state::<Hub>();
    let mut out = String::new();
    out.push_str(&format!("MoS Hub {}\n", app.package_info().version));
    out.push_str(&format!("System: {} {}\n", std::env::consts::OS, std::env::consts::ARCH));
    out.push_str(&format!("Daten: {}\n\n", hub.dir.display()));
    let conflicts = crate::sys::conflicts();
    out.push_str(&format!("Störende Programme: {}\n\n", if conflicts.is_empty() { "keine".into() } else { conflicts.join(", ") }));
    out.push_str("Geräte:\n");
    for d in hub.devices.lock().unwrap().values() {
        out.push_str(&format!("  {}  {:04x}:{:04x}  {:?}  {}\n", d.info.id, d.info.vid, d.info.pid, d.conn, d.info.firmware.clone().unwrap_or_default()));
    }
    out.push_str("\nHID-Schnittstellen:\n");
    out.push_str(&hub.mgr().enumerate());
    out.push_str("\nEinstellungen:\n");
    out.push_str(&serde_json::to_string_pretty(&*hub.settings.lock().unwrap()).unwrap_or_default());
    out.push_str("\n\nLetzte Log-Zeilen:\n");
    let log = std::fs::read_to_string(hub.dir.join("logs").join("moshub.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    for l in &lines[lines.len().saturating_sub(150)..] {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// Wartet kurz, damit der Nutzer ins Spiel wechseln kann, und liefert dann das Programm im Vordergrund.
#[tauri::command(async)]
pub fn capture_foreground(delay_ms: u64) -> Option<String> {
    std::thread::sleep(std::time::Duration::from_millis(delay_ms.min(15_000)));
    crate::sys::foreground_exe().filter(|e| e != "mos-hub.exe" && e != "mos hub.exe")
}

#[tauri::command]
pub fn conflicts() -> Vec<String> {
    crate::sys::conflicts()
}

#[tauri::command]
pub fn toggle_overlay(app: AppHandle) {
    crate::toggle_overlay(&app);
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> R<Option<crate::update::UpdateInfo>> {
    crate::update::check(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> R<()> {
    crate::update::install(&app).await
}

#[tauri::command]
pub fn pending_update() -> Option<crate::update::UpdateInfo> {
    crate::update::pending()
}
