//! Treiber ASTRO A50 Gen 5.

pub mod proto;

use mos_core::{range, val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Opt, State};
use mos_hid::hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use mos_hid::{drain, read, write, Probe};
use serde_json::{json, Value};

pub fn capabilities() -> Vec<Capability> {
    vec![
        Capability::new(
            "eq",
            "Equalizer",
            "Equalizer",
            Control::Eq { bands: proto::EQ_FREQS.iter().map(|f| *f as u32).collect(), min_db: proto::EQ_MIN_DB, max_db: proto::EQ_MAX_DB },
        ),
        Capability::new("volume", "Lautstärke", "Audio & Mikro", range(0.0, proto::VOLUME_MAX as f64, 1.0, "")).unverified(),
        Capability::new("sidetone", "Sidetone", "Audio & Mikro", range(0.0, 6.0, 1.0, "")),
        Capability::new(
            "noise_gate",
            "Noise Gate",
            "Audio & Mikro",
            Control::Choice { options: vec![Opt::new(0, "Aus"), Opt::new(1, "Stufe 1"), Opt::new(4, "Stufe 4")] },
        ),
        Capability::new("chatmix", "ChatMix (Rohwert)", "Audio & Mikro", Control::Info { unit: String::new() }).readonly().unverified().hint("Skala noch ungeprüft"),
        Capability::new("led", "LED-Helligkeit", "Licht", range(0.0, 100.0, 1.0, "%")),
        Capability::new("battery", "Akku", "Audio & Mikro", Control::Battery).readonly(),
    ]
}

pub fn info() -> DeviceInfo {
    DeviceInfo {
        id: format!("headset-{:04x}-{:04x}", proto::VID, proto::PID),
        kind: DeviceKind::Headset,
        name: "ASTRO A50".into(),
        vendor: "Logitech G".into(),
        model: Some("Gen 5".into()),
        link: "Basisstation · USB".into(),
        vid: proto::VID,
        pid: proto::PID,
        firmware: None,
    }
}

pub struct A50Probe;

impl Probe for A50Probe {
    fn name(&self) -> &'static str {
        "ASTRO A50"
    }
    fn matches(&self, d: &HidInfo) -> bool {
        d.vendor_id() == proto::VID && d.product_id() == proto::PID && d.usage_page() == proto::USAGE_PAGE
    }
    fn open(&self, api: &HidApi, ifaces: &[&HidInfo]) -> DevResult<Box<dyn Device>> {
        let d = ifaces.first().ok_or(DevError::Protocol("keine Schnittstelle".into()))?;
        let dev = d.open_device(api).map_err(|e| DevError::Disconnected(e.to_string()))?;
        Ok(Box::new(A50 { info: info(), dev, cache: State::new() }))
    }
}

pub struct A50 {
    info: DeviceInfo,
    dev: HidDevice,
    /// Werte, die sich nicht lesen lassen (EQ, Sidetone, Noise Gate, LED): zuletzt geschrieben.
    cache: State,
}

impl A50 {
    fn ask(&self, cmd: (u8, u8)) -> DevResult<[u8; 64]> {
        drain(&self.dev);
        write(&self.dev, &proto::frame(cmd, &[]))?;
        let mut b = [0u8; 64];
        for _ in 0..8 {
            match read(&self.dev, &mut b, 120) {
                Ok(_) if proto::is_reply(&b, cmd.0) => return Ok(b),
                Ok(_) | Err(DevError::Timeout) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(DevError::Timeout)
    }

    fn send(&self, cmd: (u8, u8), payload: &[u8]) -> DevResult<()> {
        write(&self.dev, &proto::frame(cmd, payload))
    }
}

impl Device for A50 {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> Vec<Capability> {
        capabilities()
    }

    fn read_state(&mut self) -> DevResult<State> {
        let mut s = self.read_live()?;
        if let Ok(b) = self.ask(proto::VOLUME_GET) {
            if let Some(v) = proto::volume(&b) {
                s.insert("volume".into(), json!(v));
            }
        }
        s.extend(self.cache.clone());
        Ok(s)
    }

    fn read_live(&mut self) -> DevResult<State> {
        let b = self.ask(proto::BATTERY)?;
        let (pct, charging) = proto::battery(&b);
        let mut s = State::new();
        s.insert("battery".into(), json!(pct));
        s.insert("charging".into(), json!(charging));
        if let Ok(b) = self.ask(proto::CHATMIX) {
            s.insert("chatmix".into(), json!(proto::chatmix(&b)));
        }
        Ok(s)
    }

    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        match key {
            "sidetone" => self.send(proto::SIDETONE, &proto::sidetone(val::u64(value)?.min(6) as u8))?,
            "led" => self.send(proto::LED, &[val::u64(value)?.min(100) as u8])?,
            "volume" => self.send(proto::VOLUME_SET, &proto::volume_set(val::u64(value)?.min(255) as u8))?,
            "noise_gate" => {
                let n = val::u64(value)? as u8;
                if !proto::NOISE_GATE.contains(&n) {
                    return Err(DevError::Invalid(format!("Noise Gate {n}")));
                }
                self.send(proto::NOISE, &[n])?
            }
            "eq" => {
                let gains: Vec<f64> = value.as_array().ok_or(DevError::Invalid("EQ: Liste erwartet".into()))?.iter().map(|g| g.as_f64().unwrap_or(0.0)).collect();
                if gains.len() != proto::EQ_FREQS.len() {
                    return Err(DevError::Invalid(format!("EQ: {} Bänder statt 10", gains.len())));
                }
                self.send(proto::EQ, &proto::eq_payload(&gains))?
            }
            _ => return Err(DevError::Unsupported(key.into())),
        }
        if key != "volume" {
            self.cache.insert(key.into(), value.clone());
        }
        Ok(State::from([(key.to_string(), value.clone())]))
    }
}
