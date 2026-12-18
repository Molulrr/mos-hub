//! Mikrofon (und die Windows-Audioausgabe) über die Windows-Audioschnittstellen.
//! Funktioniert mit jedem USB-Mikrofon, auch ohne Hersteller-Protokoll: stumm, Pegel, Standardgeräte.

use crate::{err, fingerprint};
use mos_core::{range, val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Discover, Opt, State};
use mos_win::audio::{self, model_name, Endpoint, Flow};
use serde_json::{json, Value};

/// Das Mikrofon, das MoS Hub zeigt: ein FIFINE, sonst das Windows-Standardmikrofon.
pub fn pick(list: &[Endpoint]) -> Option<&Endpoint> {
    list.iter()
        .find(|e| e.name.to_ascii_lowercase().contains("fifine"))
        .or_else(|| list.iter().find(|e| e.is_default))
        .or_else(|| list.first())
}

#[derive(Default)]
pub struct MicDiscover {
    last_key: String,
}

impl Discover for MicDiscover {
    fn name(&self) -> &'static str {
        "Mikrofon"
    }
    fn scan(&mut self) -> Vec<String> {
        let (Ok(cap), Ok(ren)) = (audio::list(Flow::Capture), audio::list(Flow::Render)) else { return Vec::new() };
        if cap.is_empty() {
            return Vec::new();
        }
        let key = format!("audio:{}", fingerprint(cap.iter().chain(ren.iter()).flat_map(|e| [e.id.as_str(), e.name.as_str()])));
        if key != self.last_key {
            self.last_key = key.clone();
            for e in &cap {
                log::info!("Audio-Eingang: \"{}\"{}", e.name, if e.is_default { " (Standard)" } else { "" });
            }
            for e in &ren {
                log::info!("Audio-Ausgang: \"{}\"{}", e.name, if e.is_default { " (Standard)" } else { "" });
            }
        }
        vec![key]
    }
    fn open(&mut self, _key: &str) -> DevResult<Box<dyn Device>> {
        let cap = audio::list(Flow::Capture).map_err(err)?;
        let ren = audio::list(Flow::Render).map_err(err)?;
        let target = pick(&cap).ok_or(DevError::Timeout)?.clone();
        Ok(Box::new(Mic::new(target, cap, ren)))
    }
}

pub struct Mic {
    info: DeviceInfo,
    caps: Vec<Capability>,
    target: Endpoint,
}

fn options(list: &[Endpoint]) -> Vec<Opt> {
    list.iter().map(|e| Opt::new(e.id.clone(), model_name(&e.name))).collect()
}

impl Mic {
    fn new(target: Endpoint, cap: Vec<Endpoint>, ren: Vec<Endpoint>) -> Self {
        let model = model_name(&target.name).to_string();
        let fifine = model.to_ascii_lowercase().contains("fifine");
        let caps = vec![
            Capability::new("mute", "Stumm", "Mikrofon", Control::Toggle).hint("Globales Kürzel steht in den Einstellungen, Standard: Strg+Umschalt+M."),
            Capability::new("volume", "Pegel", "Mikrofon", range(0.0, 100.0, 1.0, "%")),
            Capability::new("input", "Standard-Mikrofon", "Mikrofon", Control::Choice { options: options(&cap) }).hint("Gilt für ganz Windows."),
            Capability::new("output", "Ausgabegerät", "Wiedergabe", Control::Choice { options: options(&ren) })
                .hint("Gilt für ganz Windows. Wird pro Profil gespeichert, also auch pro Spiel."),
        ];
        Mic {
            info: DeviceInfo {
                id: "microphone".into(),
                kind: DeviceKind::Microphone,
                name: model.clone(),
                vendor: if fifine { "FIFINE".into() } else { "Windows-Audio".into() },
                model: None,
                link: "USB · Windows-Audio".into(),
                vid: 0,
                pid: 0,
                firmware: None,
            },
            caps,
            target,
        }
    }

    fn levels(&self) -> DevResult<State> {
        let muted = audio::mute(&self.target.id).map_err(err)?;
        let vol = audio::volume(&self.target.id).map_err(err)?;
        Ok(State::from([("mute".to_string(), json!(muted)), ("volume".to_string(), json!((vol * 100.0).round() as u64))]))
    }
}

impl Device for Mic {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<Capability> {
        self.caps.clone()
    }
    fn read_state(&mut self) -> DevResult<State> {
        let mut s = self.levels()?;
        if let Some(e) = audio::list(Flow::Capture).ok().and_then(|l| l.into_iter().find(|e| e.is_default)) {
            s.insert("input".into(), json!(e.id));
        }
        if let Some(e) = audio::list(Flow::Render).ok().and_then(|l| l.into_iter().find(|e| e.is_default)) {
            s.insert("output".into(), json!(e.id));
        }
        Ok(s)
    }
    fn read_live(&mut self) -> DevResult<State> {
        self.levels()
    }
    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        match key {
            "mute" => {
                let on = val::bool(value)?;
                audio::set_mute(&self.target.id, on).map_err(err)?;
                Ok(State::from([("mute".to_string(), json!(on))]))
            }
            "volume" => {
                let v = val::u64(value)?.min(100);
                audio::set_volume(&self.target.id, v as f32 / 100.0).map_err(err)?;
                Ok(State::from([("volume".to_string(), json!(v))]))
            }
            "input" | "output" => {
                let id = value.as_str().ok_or_else(|| DevError::Invalid("Gerät".into()))?.to_string();
                audio::set_default(&id).map_err(err)?;
                if key == "input" {
                    // Stumm und Pegel gelten danach für das neu gewählte Mikrofon.
                    if let Some(e) = audio::list(Flow::Capture).ok().and_then(|l| l.into_iter().find(|e| e.id == id)) {
                        self.target = e;
                    }
                }
                let mut s = self.levels().unwrap_or_default();
                s.insert(key.into(), json!(id));
                Ok(s)
            }
            _ => Err(DevError::Unsupported(key.into())),
        }
    }
}

/// ASTRO A50 als Standardgerät setzen. Nimmt den Kanal "Game", sonst den ersten A50-Ausgang.
pub fn set_a50_default() -> Result<String, String> {
    let ren = audio::list(Flow::Render)?;
    let a50: Vec<&Endpoint> = ren.iter().filter(|e| e.name.to_ascii_lowercase().contains("a50")).collect();
    let target = a50.iter().find(|e| e.name.to_ascii_lowercase().contains("game")).or(a50.first()).ok_or("kein A50-Ausgang gefunden")?;
    if target.is_default {
        return Ok(format!("{} ist schon Standard", target.name));
    }
    audio::set_default(&target.id)?;
    Ok(format!("{} ist jetzt Standard", target.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ep(id: &str, name: &str, d: bool) -> Endpoint {
        Endpoint { id: id.into(), name: name.into(), is_default: d }
    }
    #[test]
    fn picks_fifine_first() {
        let l = vec![ep("a", "Mikrofon (Webcam)", true), ep("b", "Mikrofon (FIFINE K669)", false)];
        assert_eq!(pick(&l).unwrap().id, "b");
        let l = vec![ep("a", "Mikrofon (Webcam)", false), ep("c", "Headset", true)];
        assert_eq!(pick(&l).unwrap().id, "c");
    }
}
