//! Gemeinsames Gerätemodell: jeder Treiber erfüllt `Device`, die Oberfläche fragt Fähigkeiten ab.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

mod settings;
pub use settings::*;

/// Aktuelle Werte eines Geräts, Schlüssel = `Capability::key`.
pub type State = BTreeMap<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Mouse,
    Headset,
    Keyboard,
    Microphone,
    Controller,
    Monitor,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceKind::Mouse => "mouse",
            DeviceKind::Headset => "headset",
            DeviceKind::Keyboard => "keyboard",
            DeviceKind::Microphone => "microphone",
            DeviceKind::Controller => "controller",
            DeviceKind::Monitor => "monitor",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::Mouse => "Maus",
            DeviceKind::Headset => "Headset",
            DeviceKind::Keyboard => "Tastatur",
            DeviceKind::Microphone => "Mikrofon",
            DeviceKind::Controller => "Controller",
            DeviceKind::Monitor => "Monitor",
        }
    }
}

/// Drei Zustände: „ruhend“ heißt, das Gerät ist da, antwortet aber gerade nicht.
/// Getrennt wird nur bei einem echten USB-Fehler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnState {
    Connected,
    Asleep,
    Disconnected,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub kind: DeviceKind,
    pub name: String,
    pub vendor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub link: String,
    pub vid: u16,
    pub pid: u16,
    pub firmware: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Opt {
    pub value: Value,
    pub label: String,
}

impl Opt {
    pub fn new(value: impl Into<Value>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into() }
    }
}

/// Welches Bedienelement die Oberfläche zeigt.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Control {
    Range { min: f64, max: f64, step: f64, unit: String },
    Toggle,
    Choice { options: Vec<Opt> },
    Color,
    Info { unit: String },
    Battery,
    Raw,
    Eq { bands: Vec<u32>, min_db: f64, max_db: f64 },
    DpiStages { max_stages: u8, min: u32, max: u32, step: u32 },
    Keymap,
    Macros,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capability {
    pub key: String,
    pub label: String,
    pub group: String,
    pub control: Control,
    pub writable: bool,
    /// An echter Hardware bestätigt?
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Capability {
    pub fn new(key: &str, label: &str, group: &str, control: Control) -> Self {
        Self { key: key.into(), label: label.into(), group: group.into(), control, writable: true, verified: true, hint: None }
    }
    pub fn unverified(mut self) -> Self {
        self.verified = false;
        self
    }
    pub fn readonly(mut self) -> Self {
        self.writable = false;
        self
    }
    pub fn hint(mut self, h: &str) -> Self {
        self.hint = Some(h.into());
        self
    }
}

pub fn range(min: f64, max: f64, step: f64, unit: &str) -> Control {
    Control::Range { min, max, step, unit: unit.into() }
}

#[derive(Debug, Clone)]
pub enum DevError {
    /// Keine Antwort: Gerät schläft oder ist aus. Führt zu „ruhend“, nicht zu „getrennt“.
    Timeout,
    /// Echter USB-/HID-Fehler: Gerät ist weg.
    Disconnected(String),
    /// Diese Einstellung kann das Gerät (noch) nicht.
    Unsupported(String),
    /// Antwort passt nicht zum erwarteten Format.
    Protocol(String),
    /// Ungültiger Wert aus der Oberfläche.
    Invalid(String),
}

impl fmt::Display for DevError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DevError::Timeout => write!(f, "Keine Antwort vom Gerät"),
            DevError::Disconnected(e) => write!(f, "Verbindung verloren: {e}"),
            DevError::Unsupported(e) => write!(f, "Nicht unterstützt: {e}"),
            DevError::Protocol(e) => write!(f, "Protokollfehler: {e}"),
            DevError::Invalid(e) => write!(f, "Ungültiger Wert: {e}"),
        }
    }
}

impl std::error::Error for DevError {}

pub type DevResult<T> = Result<T, DevError>;

/// Die gemeinsame Schnittstelle aller Treiber.
pub trait Device: Send {
    fn info(&self) -> &DeviceInfo;
    fn capabilities(&self) -> Vec<Capability>;
    /// Alle Werte vom Gerät lesen (beim Verbinden und nach dem Aufwachen).
    fn read_state(&mut self) -> DevResult<State>;
    /// Günstige Abfrage für laufende Werte (Akku, Laden, ChatMix). Wird alle paar Sekunden gerufen.
    fn read_live(&mut self) -> DevResult<State>;
    /// Einen Wert schreiben. Gibt die Werte zurück, die sich dadurch geändert haben.
    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State>;
    /// Nur angezeigt, nicht steuerbar (z. B. Tastatur über Funk). Der Scan prüft solche Geräte
    /// neu, sobald sich ihre Schnittstellen ändern, falls doch noch ein steuerbarer Weg auftaucht.
    fn passive(&self) -> bool {
        false
    }
}

/// Geräte, die nicht über HID gefunden werden (Windows-Audio, Monitore über DDC/CI, Xbox über XInput).
/// Der HID-Thread fragt `scan` alle paar Sekunden ab und öffnet neue Einträge mit `open`.
pub trait Discover: Send {
    fn name(&self) -> &'static str;
    /// Schlüssel aller Geräte, die gerade da sind. Ändert sich ein Schlüssel, wird das Gerät neu geöffnet.
    fn scan(&mut self) -> Vec<String>;
    fn open(&mut self, key: &str) -> DevResult<Box<dyn Device>>;
}

/// Restlaufzeit in Stunden aus dem Akkuverlauf (Zeit in ms, Prozent).
/// Nimmt nur den Abschnitt seit dem letzten Laden. Braucht mindestens 30 Minuten und 3 % Abfall.
pub fn battery_eta(hist: &[(i64, u8)], now: i64) -> Option<f64> {
    let start = hist.windows(2).rposition(|w| w[1].1 > w[0].1).map(|i| i + 1).unwrap_or(0);
    let seg = &hist[start..];
    let (&(t0, p0), &(t1, p1)) = (seg.first()?, seg.last()?);
    let hours = (t1 - t0) as f64 / 3_600_000.0;
    if hours < 0.5 || p0 < p1 + 3 || now - t1 > 6 * 3_600_000 {
        return None;
    }
    let per_hour = (p0 - p1) as f64 / hours;
    Some(p1 as f64 / per_hour)
}

/// "etwa 6 Std." oder "etwa 40 Min."
pub fn eta_text(hours: f64) -> String {
    if hours >= 1.5 {
        format!("noch etwa {} Std.", hours.round() as u64)
    } else {
        format!("noch etwa {} Min.", ((hours * 60.0 / 10.0).round() as u64 * 10).max(10))
    }
}

/// Ereignisse vom HID-Thread an die App (und weiter an die Oberfläche).
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Added { info: DeviceInfo, caps: Vec<Capability>, state: State, conn: ConnState },
    State { id: String, patch: State },
    Conn { id: String, conn: ConnState },
    Removed { id: String },
    Error { id: Option<String>, message: String },
}

/// JSON-Datei lesen; fehlt sie oder ist sie kaputt, gibt es den Standardwert.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// JSON-Datei sicher schreiben: erst in eine Temp-Datei, dann umbenennen.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path)
}

/// Hilfen für Treiber: Werte aus der Oberfläche lesen.
pub mod val {
    use super::{DevError, DevResult};
    use serde_json::Value;

    pub fn u64(v: &Value) -> DevResult<u64> {
        v.as_f64().filter(|x| *x >= 0.0).map(|x| x.round() as u64).ok_or_else(|| DevError::Invalid(format!("Zahl erwartet, bekam {v}")))
    }
    pub fn f64(v: &Value) -> DevResult<f64> {
        v.as_f64().ok_or_else(|| DevError::Invalid(format!("Zahl erwartet, bekam {v}")))
    }
    pub fn bool(v: &Value) -> DevResult<bool> {
        v.as_bool().ok_or_else(|| DevError::Invalid(format!("Ja/Nein erwartet, bekam {v}")))
    }
    /// "#RRGGBB" -> [r, g, b]
    pub fn hex_color(v: &Value) -> DevResult<[u8; 3]> {
        let s = v.as_str().ok_or_else(|| DevError::Invalid("Farbe erwartet".into()))?;
        let s = s.trim_start_matches('#');
        if s.len() != 6 {
            return Err(DevError::Invalid(format!("Farbe {s}")));
        }
        let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| DevError::Invalid(format!("Farbe {s}")));
        Ok([p(0)?, p(2)?, p(4)?])
    }
    pub fn to_hex([r, g, b]: [u8; 3]) -> String {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}
