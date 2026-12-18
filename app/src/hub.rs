//! Zustand der App: Geräte, Einstellungen, Profile, Akkuverlauf. Rust hält den Zustand, die Oberfläche bekommt Events.

use log::{info, warn};
use mos_core::{load_json, save_json, Capability, ConnState, DeviceInfo, DeviceKind, Event, Profile, ProfileStore, Settings, State};
use mos_hid::{Cmd, Manager};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager as _};

/// Akkuverlauf: ein Punkt alle 10 Minuten, 7 Tage lang.
const HISTORY_STEP_MS: i64 = 10 * 60 * 1000;
const HISTORY_KEEP_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Clone, Serialize)]
pub struct DeviceView {
    pub info: DeviceInfo,
    pub caps: Vec<Capability>,
    pub state: State,
    pub conn: ConnState,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub version: String,
    pub demo: bool,
    pub devices: Vec<DeviceView>,
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    pub active: String,
}

pub struct Hub {
    pub dir: PathBuf,
    pub mgr: OnceLock<Manager>,
    pub devices: Mutex<BTreeMap<String, DeviceView>>,
    pub settings: Mutex<Settings>,
    pub profiles: Mutex<ProfileStore>,
    pub history: Mutex<BTreeMap<String, Vec<(i64, u8)>>>,
    notified: Mutex<HashSet<String>>,
    /// Vom Nutzer gewähltes Profil und (falls automatisch gewechselt) das Spiel, das den Wechsel ausgelöst hat.
    pub manual: Mutex<String>,
    pub auto_exe: Mutex<Option<String>>,
    profiles_dirty: AtomicBool,
    history_dirty: AtomicBool,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Hub {
    pub fn load(dir: PathBuf) -> Hub {
        let settings: Settings = load_json(&dir.join("settings.json"));
        let mut profiles: ProfileStore = load_json(&dir.join("profiles.json"));
        profiles.repair();
        let history = load_json(&dir.join("history.json"));
        let manual = profiles.active.clone();
        Hub {
            dir,
            mgr: OnceLock::new(),
            devices: Mutex::new(BTreeMap::new()),
            settings: Mutex::new(settings),
            profiles: Mutex::new(profiles),
            history: Mutex::new(history),
            notified: Mutex::new(HashSet::new()),
            manual: Mutex::new(manual),
            auto_exe: Mutex::new(None),
            profiles_dirty: AtomicBool::new(false),
            history_dirty: AtomicBool::new(false),
        }
    }

    pub fn mgr(&self) -> &Manager {
        self.mgr.get().expect("HID-Manager läuft noch nicht")
    }

    pub fn snapshot(&self, version: String) -> Snapshot {
        let settings = self.settings.lock().unwrap().clone();
        let p = self.profiles.lock().unwrap();
        let hist = self.history.lock().unwrap();
        let devices = self
            .devices
            .lock()
            .unwrap()
            .values()
            .cloned()
            .map(|mut d| {
                if let Some(h) = hist.get(&d.info.id) {
                    d.state.insert("history".into(), json!(h));
                }
                d
            })
            .collect();
        Snapshot { version, demo: settings.demo_devices, devices, settings, profiles: p.profiles.clone(), active: p.active.clone() }
    }

    pub fn save_settings(&self) {
        let s = self.settings.lock().unwrap().clone();
        if let Err(e) = save_json(&self.dir.join("settings.json"), &s) {
            warn!("Einstellungen speichern: {e}");
        }
    }

    pub fn mark_profiles_dirty(&self) {
        self.profiles_dirty.store(true, Ordering::Relaxed);
    }

    /// Wird regelmäßig und beim Beenden aufgerufen: schreibt nur, was sich geändert hat.
    pub fn persist(&self) {
        if self.profiles_dirty.swap(false, Ordering::Relaxed) {
            let p = self.profiles.lock().unwrap().clone();
            if let Err(e) = save_json(&self.dir.join("profiles.json"), &p) {
                warn!("Profile speichern: {e}");
            }
        }
        if self.history_dirty.swap(false, Ordering::Relaxed) {
            let h = self.history.lock().unwrap().clone();
            let _ = save_json(&self.dir.join("history.json"), &h);
        }
    }

    /// Werte des aktiven Profils auf ein Gerät spielen (nur was geschrieben werden darf).
    pub fn apply_profile_to(&self, id: &str, kind: DeviceKind) {
        let may = self.settings.lock().unwrap().may_write(kind) || id.starts_with("demo-");
        if !may {
            return;
        }
        // Beim Start kann ein Gerät gemeldet werden, bevor der Manager eingetragen ist. Dann holt main.rs das nach.
        let Some(mgr) = self.mgr.get() else { return };
        let values = self.profiles.lock().unwrap().active().values.get(kind.as_str()).cloned().unwrap_or_default();
        for (key, value) in values {
            mgr.send(Cmd::Apply { id: id.into(), key, value });
        }
    }

    pub fn activate_profile(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        {
            let mut p = self.profiles.lock().unwrap();
            if !p.profiles.iter().any(|x| x.id == id) {
                return Err("Profil gibt es nicht".into());
            }
            p.active = id.into();
        }
        self.mark_profiles_dirty();
        info!("Profil aktiv: {id}");
        let devs: Vec<(String, DeviceKind)> = self.devices.lock().unwrap().values().filter(|d| d.conn != ConnState::Disconnected).map(|d| (d.info.id.clone(), d.info.kind)).collect();
        for (dev, kind) in devs {
            self.apply_profile_to(&dev, kind);
        }
        let _ = app.emit("profile", json!({ "active": id }));
        crate::tray::refresh(app);
        Ok(())
    }

    /// Ereignis vom HID-Thread verarbeiten und an alle Fenster weitergeben.
    pub fn on_event(&self, app: &AppHandle, ev: Event) {
        let mut extra: Option<Event> = None;
        match &ev {
            Event::Added { info, caps, state, conn } => {
                let view = DeviceView { info: info.clone(), caps: caps.clone(), state: state.clone(), conn: *conn };
                self.devices.lock().unwrap().insert(info.id.clone(), view);
                self.apply_profile_to(&info.id, info.kind);
                if info.kind == DeviceKind::Headset && *conn == ConnState::Connected {
                    self.a50_default_audio();
                }
                extra = self.track_battery(app, &info.id, &info.name, state);
            }
            Event::State { id, patch } => {
                let name = {
                    let mut d = self.devices.lock().unwrap();
                    let Some(v) = d.get_mut(id) else { return };
                    v.state.extend(patch.clone());
                    v.info.name.clone()
                };
                extra = self.track_battery(app, id, &name, patch);
            }
            Event::Conn { id, conn } => {
                let mut was_headset_waking = false;
                if let Some(v) = self.devices.lock().unwrap().get_mut(id) {
                    was_headset_waking = v.info.kind == DeviceKind::Headset && v.conn != ConnState::Connected && *conn == ConnState::Connected;
                    v.conn = *conn;
                }
                if was_headset_waking {
                    self.a50_default_audio();
                }
            }
            Event::Removed { id } => {
                if let Some(v) = self.devices.lock().unwrap().get_mut(id) {
                    v.conn = ConnState::Disconnected;
                }
            }
            Event::Error { .. } => {}
        }
        let _ = app.emit("device", &ev);
        if let Some(e) = extra {
            let _ = app.emit("device", &e);
        }
        if !matches!(ev, Event::Error { .. }) {
            crate::tray::refresh_tooltip(app);
        }
    }

    /// ASTRO A50 als Windows-Standardgerät setzen (Einstellung „A50 automatisch als Standard“).
    /// Läuft in einem eigenen Thread, damit der HID-Thread nicht wartet.
    fn a50_default_audio(&self) {
        if !self.settings.lock().unwrap().a50_default_audio {
            return;
        }
        std::thread::spawn(|| match mos_drv_win::mic::set_a50_default() {
            Ok(msg) => info!("Audio: {msg}"),
            Err(e) => warn!("Audio: A50 nicht als Standard gesetzt: {e}"),
        });
    }

    /// Akkuverlauf führen und bei niedrigem Akku einmal pro Ladung melden.
    fn track_battery(&self, app: &AppHandle, id: &str, name: &str, patch: &State) -> Option<Event> {
        let pct = patch.get("battery").and_then(Value::as_u64)? as u8;
        let charging = self.devices.lock().unwrap().get(id).and_then(|d| d.state.get("charging").and_then(Value::as_bool)).unwrap_or(false);

        let threshold = self.settings.lock().unwrap().low_battery;
        let mut notified = self.notified.lock().unwrap();
        if pct <= threshold && !charging && !id.starts_with("demo-") {
            if notified.insert(id.to_string()) {
                use tauri_plugin_notification::NotificationExt;
                let _ = app.notification().builder().title(format!("{name}: Akku bei {pct} %")).body("Bald aufladen, damit es nicht mitten im Spiel ausgeht.").show();
            }
        } else if charging || pct > threshold.saturating_add(5) {
            notified.remove(id);
        }
        drop(notified);

        let now = now_ms();
        let mut hist = self.history.lock().unwrap();
        let h = hist.entry(id.to_string()).or_default();
        if h.last().is_none_or(|(t, _)| now - t >= HISTORY_STEP_MS) {
            h.push((now, pct));
            h.retain(|(t, _)| now - t <= HISTORY_KEEP_MS);
            self.history_dirty.store(true, Ordering::Relaxed);
            return Some(Event::State { id: id.into(), patch: State::from([("history".to_string(), json!(h))]) });
        }
        None
    }
}

/// Hub aus einem AppHandle holen.
pub fn hub(app: &AppHandle) -> tauri::State<'_, Hub> {
    app.state::<Hub>()
}
