//! Tray-Icon mit Akkuständen und Menü (öffnen, Overlay, Profil wechseln, beenden).

use crate::hub::hub;
use mos_core::ConnState;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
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

/// Tooltip mit den Akkuständen.
pub fn refresh_tooltip(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let h = hub(app);
    let mut lines = vec!["MoS Hub".to_string()];
    for d in h.devices.lock().unwrap().values() {
        let state = match d.conn {
            ConnState::Disconnected => "getrennt".to_string(),
            ConnState::Asleep => "ruht".to_string(),
            ConnState::Connected => match d.state.get("battery").and_then(|v| v.as_u64()) {
                Some(b) if d.state.get("charging").and_then(|v| v.as_bool()) == Some(true) => format!("{b} % · lädt"),
                Some(b) => format!("{b} %"),
                None => "verbunden".to_string(),
            },
        };
        lines.push(format!("{}: {state}", d.info.kind.label()));
    }
    let _ = tray.set_tooltip(Some(lines.join("\n")));
}
