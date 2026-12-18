//! Einstellungen und Profile. Liegen als JSON mit Versionsnummer in %APPDATA%\MoS Hub\.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const SETTINGS_VERSION: u32 = 1;
pub const PROFILES_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EqPreset {
    pub name: String,
    pub gains: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub autostart: bool,
    pub start_minimized: bool,
    pub overlay_hotkey: String,
    pub low_battery: u8,
    pub auto_profiles: bool,
    /// Schreiben pro Gerät freischalten. Maus und Tastatur sind aus, bis das Protokoll an der Hardware bestätigt ist.
    pub write_mouse: bool,
    pub write_headset: bool,
    pub write_keyboard: bool,
    pub demo_devices: bool,
    /// Beim Start und alle 6 Stunden auf GitHub nach einer neuen Version sehen.
    pub auto_update: bool,
    /// ASTRO A50 als Windows-Standardgerät setzen, sobald die Basisstation da ist.
    pub a50_default_audio: bool,
    /// Globales Kürzel: Mikrofon stumm schalten und wieder an.
    pub mic_hotkey: String,
    pub onboarded: bool,
    pub eq_presets: Vec<EqPreset>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            autostart: true,
            start_minimized: true,
            overlay_hotkey: "Alt+O".into(),
            low_battery: 20,
            auto_profiles: true,
            write_mouse: false,
            write_headset: true,
            write_keyboard: false,
            demo_devices: false,
            auto_update: true,
            a50_default_audio: true,
            mic_hotkey: "Ctrl+Shift+M".into(),
            onboarded: false,
            eq_presets: Vec::new(),
        }
    }
}

impl Settings {
    pub fn may_write(&self, kind: crate::DeviceKind) -> bool {
        match kind {
            crate::DeviceKind::Mouse => self.write_mouse,
            crate::DeviceKind::Headset => self.write_headset,
            crate::DeviceKind::Keyboard => self.write_keyboard,
            // Laufen über Standard-Schnittstellen von Windows bzw. ein gut dokumentiertes Protokoll.
            crate::DeviceKind::Microphone | crate::DeviceKind::Controller | crate::DeviceKind::Monitor => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Programmdatei, z. B. "valorant.exe". `None` = kein automatischer Wechsel.
    pub exe: Option<String>,
    /// Gerätetyp ("mouse") -> Einstellung -> Wert
    #[serde(default)]
    pub values: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileStore {
    pub version: u32,
    pub active: String,
    pub profiles: Vec<Profile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            version: PROFILES_VERSION,
            active: "default".into(),
            profiles: vec![Profile { id: "default".into(), name: "Standard".into(), exe: None, values: BTreeMap::new() }],
        }
    }
}

impl ProfileStore {
    /// Sorgt dafür, dass das Standardprofil existiert und `active` gültig ist.
    pub fn repair(&mut self) {
        if !self.profiles.iter().any(|p| p.id == "default") {
            self.profiles.insert(0, Profile { id: "default".into(), name: "Standard".into(), exe: None, values: BTreeMap::new() });
        }
        if !self.profiles.iter().any(|p| p.id == self.active) {
            self.active = "default".into();
        }
    }

    pub fn active(&self) -> &Profile {
        self.profiles.iter().find(|p| p.id == self.active).unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut Profile {
        let i = self.profiles.iter().position(|p| p.id == self.active).unwrap_or(0);
        &mut self.profiles[i]
    }

    /// Profil für ein Programm im Vordergrund, Groß-/Kleinschreibung egal.
    pub fn for_exe(&self, exe: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.exe.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(exe)))
    }

    /// Neue, eindeutige ID aus dem Namen.
    pub fn new_id(&self, name: &str) -> String {
        let base: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let base = base.trim_matches('-').to_string();
        let base = if base.is_empty() { "profil".to_string() } else { base };
        let mut id = base.clone();
        let mut n = 2;
        while self.profiles.iter().any(|p| p.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut s = ProfileStore::default();
        let id = s.new_id("Counter Strike 2");
        assert_eq!(id, "counter-strike-2");
        s.profiles.push(Profile { id: id.clone(), name: "x".into(), exe: Some("cs2.exe".into()), values: Default::default() });
        assert_eq!(s.new_id("Counter Strike 2"), "counter-strike-2-2");
        assert_eq!(s.for_exe("CS2.EXE").map(|p| p.id.as_str()), Some("counter-strike-2"));
    }

    #[test]
    fn repair_keeps_default() {
        let mut s = ProfileStore { version: 1, active: "weg".into(), profiles: vec![] };
        s.repair();
        assert_eq!(s.active, "default");
        assert_eq!(s.profiles.len(), 1);
    }
}
