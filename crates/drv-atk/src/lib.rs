//! Treiber VXE R1 Pro Max (ATK-Protokoll).

pub mod proto;

use mos_core::{range, val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Opt, State};
use mos_hid::hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use mos_hid::{drain, read, Probe};
use serde_json::{json, Value};

pub fn capabilities() -> Vec<Capability> {
    vec![
        Capability::new("dpi", "DPI-Stufen", "Leistung", Control::DpiStages { max_stages: proto::MAX_STAGES as u8, min: 50, max: 26000, step: 50 }).unverified(),
        Capability::new(
            "polling",
            "Polling-Rate",
            "Leistung",
            Control::Choice { options: proto::RATES.iter().map(|(hz, _)| Opt::new(*hz, format!("{hz} Hz"))).collect() },
        )
        .unverified()
        .hint("2000 und 4000 Hz nur mit 4K-Empfänger"),
        Capability::new("motion_sync", "Motion Sync", "Sensor", Control::Toggle).unverified(),
        Capability::new("angle_snap", "Angle Snapping", "Sensor", Control::Toggle).unverified(),
        Capability::new("ripple", "Ripple Control", "Sensor", Control::Toggle).unverified(),
        Capability::new("debounce", "Debounce", "Sensor", range(0.0, 20.0, 1.0, "ms")).unverified(),
        Capability::new(
            "sensor_mode",
            "Sensor-Modus",
            "Sensor",
            Control::Choice { options: (0..3).map(|i| Opt::new(i, format!("Stufe {i}"))).collect() },
        )
        .unverified()
        .hint("Welche Stufe welchem ATK-Modus entspricht, ist noch ungeprüft"),
        Capability::new("sleep", "Schlaf-Timer", "Energie", range(1.0, 255.0, 1.0, "")).unverified().hint("Rohwert, die Einheit ist noch ungeprüft"),
        Capability::new("battery", "Akku", "Energie", Control::Battery).readonly(),
        Capability::new("buttons", "Tastenbelegung (Rohdaten)", "Tasten", Control::Raw)
            .readonly()
            .unverified()
            .hint("Nur lesen. Das Schreib-Format kennen wir erst nach dem Mitschnitt mit Wireshark."),
    ]
}

pub struct AtkProbe;

impl Probe for AtkProbe {
    fn name(&self) -> &'static str {
        "VXE R1 Pro Max"
    }

    fn matches(&self, d: &HidInfo) -> bool {
        proto::VIDS.contains(&d.vendor_id())
    }

    /// Die Maus hat mehrere HID-Schnittstellen: nimm die auf der Hersteller-Seite, die auf die Akku-Abfrage antwortet.
    /// Schläft die Maus gerade, nimm die erste Hersteller-Schnittstelle, die die Anfrage wenigstens annimmt.
    fn open(&self, api: &HidApi, ifaces: &[&HidInfo]) -> DevResult<Box<dyn Device>> {
        let mut list: Vec<&&HidInfo> = ifaces.iter().collect();
        list.sort_by_key(|d| !proto::VENDOR_PAGES.contains(&d.usage_page()));
        let mut spare: Option<(HidDevice, &HidInfo)> = None;
        for d in list {
            let Ok(h) = d.open_device(api) else { continue };
            match ask(&h, proto::CMD_BATTERY, 0, 0) {
                Ok(_) => return Ok(Box::new(Atk::new(h, d))),
                // Keine Antwort, aber Anfrage angenommen: richtige Schnittstelle, Maus schläft nur.
                Err(DevError::Timeout) if spare.is_none() && proto::VENDOR_PAGES.contains(&d.usage_page()) => spare = Some((h, *d)),
                // Anfrage abgelehnt ("Unzulässige Funktion"): falsche Schnittstelle, nie als Ersatz nehmen.
                Err(_) => {}
            }
        }
        match spare {
            Some((h, d)) => Ok(Box::new(Atk::new(h, d))),
            None => Err(DevError::Timeout),
        }
    }
}

/// Anfrage senden und passende Antwort lesen. Wie im alten Projekt: erst Output-Report, sonst Feature-Report.
fn ask(dev: &HidDevice, cmd: u8, addr: u8, len: u8) -> DevResult<[u8; 64]> {
    drain(dev);
    let req = proto::packet(cmd, addr, len, &[]);
    if dev.write(&req).is_err() {
        dev.send_feature_report(&req).map_err(|e| DevError::Disconnected(e.to_string()))?;
    }
    let mut b = [0u8; 64];
    for _ in 0..6 {
        match read(dev, &mut b, 60) {
            Ok(n) if n >= 16 && proto::is_reply(&b, cmd, addr, len) => return Ok(b),
            Ok(_) | Err(DevError::Timeout) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(DevError::Timeout)
}

#[derive(Clone, Default)]
struct Main {
    rate: u8,
    count: u8,
    active: u8,
}

#[derive(Clone, Default)]
struct Perf {
    debounce: u8,
    motion: bool,
    sleep: u8,
    angle: bool,
    ripple: bool,
    sensor_keep: u8,
    mode: u8,
}

pub struct Atk {
    info: DeviceInfo,
    dev: HidDevice,
    main: Main,
    perf: Perf,
    /// Rohe 8-Byte-Blöcke der DPI- und Farbpaare (Adresse -> Daten), damit beim Schreiben die Nachbarstufe erhalten bleibt.
    dpi_raw: Vec<[u8; 8]>,
    color_raw: Vec<[u8; 8]>,
}

impl Atk {
    fn new(dev: HidDevice, d: &HidInfo) -> Self {
        let name = d.product_string().unwrap_or("").trim().to_string();
        let wired = d.product_id() == 0x1273;
        Atk {
            info: DeviceInfo {
                id: format!("mouse-{:04x}-{:04x}", d.vendor_id(), d.product_id()),
                kind: DeviceKind::Mouse,
                name: "VXE R1 Pro Max".into(),
                vendor: if name.is_empty() { "VXE".into() } else { name },
                model: None,
                link: if wired { "Kabel".into() } else { "2,4 GHz · Empfänger".into() },
                vid: d.vendor_id(),
                pid: d.product_id(),
                firmware: None,
            },
            dev,
            main: Main::default(),
            perf: Perf::default(),
            dpi_raw: vec![[0; 8]; 4],
            color_raw: vec![[0; 8]; 4],
        }
    }

    fn get(&self, addr: u8, len: u8) -> DevResult<[u8; 64]> {
        ask(&self.dev, proto::CMD_READ, addr, len)
    }

    /// Schreiben wie Lesen: erst als Output-Report (darüber antwortet die Maus auch beim Lesen),
    /// sonst als Feature-Report. Danach zurücklesen, damit nur ein wirklich übernommener Wert als Erfolg gilt.
    /// Lehnt die Schnittstelle beides ab, ist das kein Trennen: die Maus bleibt verbunden.
    fn set(&self, addr: u8, data: &[u8]) -> DevResult<()> {
        let req = proto::write_req(addr, data);
        drain(&self.dev);
        if let Err(out) = self.dev.write(&req) {
            if let Err(feat) = self.dev.send_feature_report(&req) {
                return Err(DevError::Unsupported(format!("Die Maus nimmt den Schreibbefehl nicht an (Output: {out}; Feature: {feat})")));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        let back = self.get(addr, data.len() as u8)?;
        if back[6..6 + data.len()] != *data {
            return Err(DevError::Protocol("Die Maus hat den Wert nicht übernommen".into()));
        }
        Ok(())
    }

    fn dpi_value(&self) -> Value {
        let stages: Vec<Value> = (0..self.main.count.clamp(1, proto::MAX_STAGES as u8) as usize)
            .map(|i| {
                let (_, o) = proto::stage_slot(0, i);
                let d = &self.dpi_raw[i / 2];
                let c = &self.color_raw[i / 2];
                let (x, _) = proto::dpi_dec(d[o], d[o + 1], d[o + 2]);
                json!({ "dpi": x, "color": val::to_hex([c[o], c[o + 1], c[o + 2]]) })
            })
            .collect();
        json!({ "active": self.main.active, "stages": stages })
    }

    fn perf_state(&self, s: &mut State) {
        let p = &self.perf;
        s.insert("debounce".into(), json!(p.debounce));
        s.insert("motion_sync".into(), json!(p.motion));
        s.insert("sleep".into(), json!(p.sleep));
        s.insert("angle_snap".into(), json!(p.angle));
        s.insert("ripple".into(), json!(p.ripple));
        s.insert("sensor_mode".into(), json!(p.mode));
    }

    fn write_main(&self) -> DevResult<()> {
        let m = &self.main;
        self.set(proto::ADDR_MAIN, &proto::pairs(&[m.rate, m.count, m.active.min(m.count.saturating_sub(1))]))
    }

    fn write_perf(&self) -> DevResult<()> {
        let p = &self.perf;
        self.set(proto::ADDR_PERF, &proto::pairs(&[p.debounce, p.motion as u8, p.sleep.max(1), p.angle as u8, p.ripple as u8]))?;
        self.set(proto::ADDR_SENSOR, &proto::pairs(&[p.sensor_keep, p.sleep.max(1), p.mode.min(2)]))
    }

    fn apply_dpi(&mut self, v: &Value) -> DevResult<()> {
        let active = val::u64(&v["active"])? as u8;
        let stages = v["stages"].as_array().ok_or(DevError::Invalid("DPI: Stufen fehlen".into()))?;
        if stages.is_empty() || stages.len() > proto::MAX_STAGES {
            return Err(DevError::Invalid(format!("DPI: {} Stufen", stages.len())));
        }
        let mut dpi_raw = self.dpi_raw.clone();
        let mut color_raw = self.color_raw.clone();
        for (i, st) in stages.iter().enumerate() {
            let dpi = val::u64(&st["dpi"])? as u32;
            let [r, g, b] = val::hex_color(&st["color"])?;
            let (_, o) = proto::stage_slot(0, i);
            dpi_raw[i / 2][o..o + 4].copy_from_slice(&proto::dpi_enc(dpi, dpi));
            color_raw[i / 2][o..o + 4].copy_from_slice(&proto::group(r, g, b));
        }
        for k in 0..4 {
            if dpi_raw[k] != self.dpi_raw[k] {
                self.set(proto::ADDR_DPI + 8 * k as u8, &dpi_raw[k])?;
            }
            if color_raw[k] != self.color_raw[k] {
                self.set(proto::ADDR_COLOR + 8 * k as u8, &color_raw[k])?;
            }
        }
        self.dpi_raw = dpi_raw;
        self.color_raw = color_raw;
        let count = stages.len() as u8;
        if count != self.main.count || active != self.main.active {
            self.main.count = count;
            self.main.active = active.min(count - 1);
            self.write_main()?;
        }
        Ok(())
    }
}

impl Device for Atk {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> Vec<Capability> {
        capabilities()
    }

    fn read_state(&mut self) -> DevResult<State> {
        let mut s = self.read_live()?;
        let b = self.get(proto::ADDR_MAIN, 6)?;
        self.main = Main { rate: b[6], count: b[8].clamp(1, 8), active: b[10] };
        let a9 = self.get(proto::ADDR_PERF, 10)?;
        let b5 = self.get(proto::ADDR_SENSOR, 6)?;
        self.perf = Perf { debounce: a9[6], motion: a9[8] == 1, sleep: a9[10], angle: a9[12] == 1, ripple: a9[14] == 1, sensor_keep: b5[6], mode: b5[10] };
        for k in 0..4u8 {
            let d = self.get(proto::ADDR_DPI + 8 * k, 8)?;
            let c = self.get(proto::ADDR_COLOR + 8 * k, 8)?;
            self.dpi_raw[k as usize].copy_from_slice(&d[6..14]);
            self.color_raw[k as usize].copy_from_slice(&c[6..14]);
        }
        let mut buttons = Vec::new();
        for k in 0..3u8 {
            let b = self.get(proto::ADDR_KEYS + 8 * k, 8)?;
            for o in [6usize, 10] {
                buttons.push(format!("{:02X} {:02X} {:02X} {:02X}", b[o], b[o + 1], b[o + 2], b[o + 3]));
            }
        }
        buttons.truncate(proto::BUTTONS);

        s.insert("polling".into(), proto::rate_hz(self.main.rate).map(|h| json!(h)).unwrap_or(json!(null)));
        s.insert("dpi".into(), self.dpi_value());
        self.perf_state(&mut s);
        s.insert("buttons".into(), json!(buttons));
        Ok(s)
    }

    fn read_live(&mut self) -> DevResult<State> {
        let b = ask(&self.dev, proto::CMD_BATTERY, 0, 0)?;
        let (pct, charging, mv) = proto::battery(&b);
        Ok(State::from([
            ("battery".to_string(), json!(pct)),
            ("charging".to_string(), json!(charging)),
            ("battery_mv".to_string(), json!(mv)),
        ]))
    }

    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        let mut s = State::new();
        match key {
            "polling" => {
                let hz = val::u64(value)? as u32;
                self.main.rate = proto::rate_code(hz).ok_or(DevError::Invalid(format!("{hz} Hz")))?;
                self.write_main()?;
                s.insert(key.into(), json!(hz));
            }
            "dpi" => {
                self.apply_dpi(value)?;
                s.insert(key.into(), self.dpi_value());
            }
            "debounce" | "motion_sync" | "angle_snap" | "ripple" | "sleep" | "sensor_mode" => {
                let p = &mut self.perf;
                match key {
                    "debounce" => p.debounce = val::u64(value)?.min(255) as u8,
                    "motion_sync" => p.motion = val::bool(value)?,
                    "angle_snap" => p.angle = val::bool(value)?,
                    "ripple" => p.ripple = val::bool(value)?,
                    "sleep" => p.sleep = val::u64(value)?.clamp(1, 255) as u8,
                    _ => p.mode = val::u64(value)?.min(2) as u8,
                }
                self.write_perf()?;
                self.perf_state(&mut s);
            }
            _ => return Err(DevError::Unsupported(key.into())),
        }
        Ok(s)
    }
}
