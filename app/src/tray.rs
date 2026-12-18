//! Tray-Icon mit Akkuständen und Menü (öffnen, Overlay, Profil wechseln, beenden).

use crate::hub::hub;
use mos_core::{battery_eta, eta_text, ConnState, DeviceKind};
use std::sync::Mutex;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

const TRAY_ID: &str = "main";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("MoS Hub")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id.as_ref();
            match id {
                "open" => crate::show_main(app),
                "overlay" => crate::toggle_overlay(app),
                "quit" => {
                    hub(app).persist();
                    app.exit(0);
                }
                other => {
                    if let Some(pid) = other.strip_prefix("profile:") {
                        let h = hub(app);
                        *h.manual.lock().unwrap() = pid.to_string();
                        *h.auto_exe.lock().unwrap() = None;
                        let _ = h.activate_profile(app, pid);
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                crate::show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    refresh_tooltip(app);
    Ok(())
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let (profiles, active) = {
        let h = hub(app);
        let p = h.profiles.lock().unwrap();
        (p.profiles.iter().map(|x| (x.id.clone(), x.name.clone())).collect::<Vec<_>>(), p.active.clone())
    };
    let items: Vec<CheckMenuItem<Wry>> = profiles
        .iter()
        .map(|(id, name)| CheckMenuItem::with_id(app, format!("profile:{id}"), name, true, *id == active, None::<&str>))
        .collect::<tauri::Result<_>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    let sub = Submenu::with_items(app, "Profil wechseln", true, &refs)?;
    let open = MenuItem::with_id(app, "open", "MoS Hub öffnen", true, None::<&str>)?;
    let overlay = MenuItem::with_id(app, "overlay", "Overlay ein/aus", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &overlay, &sep, &sub, &sep2, &quit])
}

/// Menü neu bauen, z. B. nach einem Profilwechsel.
pub fn refresh(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
    refresh_tooltip(app);
}

/// Tooltip mit Akkuständen und Restlaufzeit, dazu das Icon (Akku-Balken, roter Punkt bei stummem Mikro).
pub fn refresh_tooltip(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let h = hub(app);
    let now = crate::hub::now_ms();
    let history = h.history.lock().unwrap().clone();
    let mut lines = vec!["MoS Hub".to_string()];
    let mut lowest: Option<u8> = None;
    let mut mic_muted = false;
    for d in h.devices.lock().unwrap().values() {
        let charging = d.state.get("charging").and_then(|v| v.as_bool()) == Some(true);
        if d.info.kind == DeviceKind::Microphone && d.conn != ConnState::Disconnected {
            mic_muted = d.state.get("mute").and_then(|v| v.as_bool()) == Some(true);
        }
        let state = match d.conn {
            ConnState::Disconnected => "getrennt".to_string(),
            ConnState::Asleep => "ruht".to_string(),
            ConnState::Connected => match d.state.get("battery").and_then(|v| v.as_u64()) {
                Some(b) if charging => format!("{b} % · lädt"),
                Some(b) => {
                    lowest = Some(lowest.map_or(b as u8, |l| l.min(b as u8)));
                    match history.get(&d.info.id).and_then(|hst| battery_eta(hst, now)) {
                        Some(eta) => format!("{b} % · {}", eta_text(eta)),
                        None => format!("{b} %"),
                    }
                }
                None if d.info.kind == DeviceKind::Microphone => if mic_muted { "stumm".into() } else { "an".into() },
                None => "verbunden".to_string(),
            },
        };
        lines.push(format!("{}: {state}", d.info.kind.label()));
    }
    let _ = tray.set_tooltip(Some(lines.join("\n")));
    refresh_icon(app, &tray, lowest, mic_muted);
}

/// Zuletzt gezeichnetes Icon, damit nicht bei jedem Ereignis neu gezeichnet wird.
static LAST_ICON: Mutex<Option<(Option<u8>, bool)>> = Mutex::new(None);

fn refresh_icon(app: &AppHandle, tray: &TrayIcon, lowest: Option<u8>, muted: bool) {
    // Auf 5 % runden: so ändert sich das Icon nur selten.
    let key = (lowest.map(|b| b / 5 * 5), muted);
    {
        let mut last = LAST_ICON.lock().unwrap();
        if *last == Some(key) {
            return;
        }
        *last = Some(key);
    }
    let Some(base) = app.default_window_icon() else { return };
    let (w, hgt) = (base.width(), base.height());
    let mut px = base.rgba().to_vec();
    draw_overlay(&mut px, w as usize, hgt as usize, key.0, muted);
    let _ = tray.set_icon(Some(Image::new_owned(px, w, hgt)));
}

/// Unten ein Akku-Balken (grün, gelb, rot), oben rechts ein roter Punkt, wenn das Mikro stumm ist.
fn draw_overlay(px: &mut [u8], w: usize, h: usize, battery: Option<u8>, muted: bool) {
    let mut put = |x: usize, y: usize, c: [u8; 4]| {
        if x < w && y < h {
            let i = (y * w + x) * 4;
            px[i..i + 4].copy_from_slice(&c);
        }
    };
    if let Some(b) = battery {
        let bar_h = (h / 6).max(3);
        let fill = (w * b as usize + 50) / 100;
        let color = if b > 50 { [61, 220, 151, 255] } else if b > 20 { [255, 196, 61, 255] } else { [255, 92, 92, 255] };
        for y in h - bar_h..h {
            for x in 0..w {
                put(x, y, if x < fill { color } else { [20, 22, 27, 255] });
            }
        }
    }
    if muted {
        let r = (w / 5).max(3) as i64;
        let (cx, cy) = (w as i64 - r - 1, r + 1);
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let d = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if d <= r * r {
                    put(x as usize, y as usize, [255, 92, 92, 255]);
                } else if d <= (r + 1) * (r + 1) {
                    put(x as usize, y as usize, [8, 9, 11, 255]);
                }
            }
        }
    }
}
