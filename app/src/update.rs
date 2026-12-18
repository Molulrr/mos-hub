//! Auto-Update über GitHub Releases.
//!
//! Die App fragt `latest.json` aus dem neuesten Release ab (Adresse steht in tauri.conf.json).
//! Jede Installer-Datei ist mit dem privaten Schlüssel signiert; die App prüft die Signatur
//! mit dem öffentlichen Schlüssel, bevor sie etwas installiert.

use crate::hub::hub;
use log::{info, warn};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Debug, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: String,
}

#[derive(Clone, Serialize)]
struct Progress {
    phase: &'static str,
    done: u64,
    total: Option<u64>,
}

/// Zuletzt gefundenes Update, damit ein später geöffnetes Fenster es auch anzeigt.
static PENDING: Mutex<Option<UpdateInfo>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn pending() -> Option<UpdateInfo> {
    PENDING.lock().unwrap().clone()
}

pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let found = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Update-Prüfung fehlgeschlagen: {e}"))?;
    let info = found.map(|u| UpdateInfo { version: u.version.clone(), current: u.current_version.clone(), notes: u.body.clone().unwrap_or_default() });
    *PENDING.lock().unwrap() = info.clone();
    if let Some(u) = &info {
        let _ = app.emit("update", u);
    }
    Ok(info)
}

/// Lädt das Update, prüft die Signatur, startet den Installer und beendet die App.
/// Der Installer läuft im Modus "passive" (nur Fortschrittsbalken) und startet MoS Hub danach neu.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Das Update läuft schon".into());
    }
    let res = install_inner(app).await;
    BUSY.store(false, Ordering::SeqCst);
    res
}

async fn install_inner(app: &AppHandle) -> Result<(), String> {
    let up = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Update-Prüfung fehlgeschlagen: {e}"))?
        .ok_or("Kein neues Update gefunden")?;
    info!("Update {} wird geladen", up.version);

    let emitter = app.clone();
    let mut done = 0u64;
    let bytes = up
        .download(
            move |chunk, total| {
                done += chunk as u64;
                let _ = emitter.emit("update-progress", Progress { phase: "download", done, total });
            },
            || {},
        )
        .await
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;

    // Vor dem Installer alles sichern und den HID-Thread sauber beenden:
    // unter Windows beendet install() die App sofort.
    let _ = app.emit("update-progress", Progress { phase: "install", done: 0, total: None });
    let h = hub(app);
    h.persist();
    if let Some(m) = h.mgr.get() {
        m.send(mos_hid::Cmd::Shutdown);
    }
    info!("Update {} wird installiert", up.version);
    up.install(bytes).map_err(|e| format!("Installation fehlgeschlagen: {e}"))?;
    app.restart();
}

/// 20 Sekunden nach dem Start und danach alle 6 Stunden nachsehen. Meldet jede neue Version einmal.
pub fn spawn_auto_check(app: AppHandle) {
    std::thread::Builder::new()
        .name("mos-update".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            let mut told = String::new();
            loop {
                let on = hub(&app).settings.lock().unwrap().auto_update;
                if on {
                    match tauri::async_runtime::block_on(check(&app)) {
                        Ok(Some(u)) if u.version != told => {
                            info!("Update {} verfügbar", u.version);
                            use tauri_plugin_notification::NotificationExt;
                            let _ = app
                                .notification()
                                .builder()
                                .title(format!("MoS Hub {} ist da", u.version))
                                .body("Öffne MoS Hub und klick auf „Jetzt aktualisieren“.")
                                .show();
                            told = u.version;
                        }
                        Ok(_) => {}
                        Err(e) => warn!("{e}"),
                    }
                }
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        })
        .expect("Update-Thread");
}
