//! Demo-Geräte ohne Hardware: für die Oberfläche, Tests und Vorführungen.
//! Gleiche Fähigkeiten wie die echten Treiber, Werte liegen nur im Speicher.

use mos_core::{DevError, DevResult, Device, DeviceInfo, DeviceKind, State};
use serde_json::{json, Value};
use std::time::Instant;

pub struct Mock {
    info: DeviceInfo,
    caps: Vec<mos_core::Capability>,
    state: State,
    started: Instant,
    drain_per_min: f64,
}

fn info(id: &str, kind: DeviceKind, name: &str, vendor: &str, link: &str) -> DeviceInfo {
    DeviceInfo { id: id.into(), kind, name: name.into(), vendor: vendor.into(), model: None, link: link.into(), vid: 0, pid: 0, firmware: Some("Demo".into()) }
}

fn state(v: Value) -> State {
    v.as_object().map(|m| m.clone().into_iter().collect()).unwrap_or_default()
}

pub fn all() -> Vec<Box<dyn Device>> {
    let qk61: Vec<Vec<u16>> = vec![
        vec![0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A],
        vec![0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31],
        vec![0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x28, 0x00],
        vec![0xE1, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x00, 0x00],
        vec![0xE0, 0xE3, 0xE2, 0x2C, 0xE6, 0x5221, 0x65, 0xE4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];
    let trans: Vec<Vec<u16>> = qk61.iter().map(|r| r.iter().map(|c| if *c == 0 { 0 } else { 1 }).collect()).collect();
    vec![
        Box::new(Mock {
            info: info("demo-mouse", DeviceKind::Mouse, "VXE R1 Pro Max", "Demo", "2,4 GHz · Empfänger"),
            caps: mos_drv_atk::capabilities(),
            state: state(json!({
                "battery": 78, "charging": false, "polling": 1000,
                "dpi": { "active": 1, "stages": [
                    { "dpi": 800, "color": "#FF4D6D" }, { "dpi": 1600, "color": "#5B8CFF" },
                    { "dpi": 3200, "color": "#3DDC97" }, { "dpi": 6400, "color": "#F5C451" } ] },
                "motion_sync": true, "angle_snap": false, "ripple": true, "debounce": 2, "sensor_mode": 1, "sleep": 10,
                "buttons": ["01 00 01 53", "01 00 02 52", "01 00 04 50", "01 00 08 4C", "01 00 10 44"]
            })),
            started: Instant::now(),
            drain_per_min: 0.05,
        }),
        Box::new(Mock {
            info: DeviceInfo { model: Some("Gen 5".into()), ..info("demo-headset", DeviceKind::Headset, "ASTRO A50", "Demo", "Basisstation · USB") },
            caps: mos_drv_a50::capabilities(),
            state: state(json!({
                "battery": 54, "charging": false, "chatmix": 6, "volume": 14, "sidetone": 3, "noise_gate": 1, "led": 60,
                "eq": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
            })),
            started: Instant::now(),
            drain_per_min: 0.1,
        }),
        Box::new(Mock {
            info: info("demo-keyboard", DeviceKind::Keyboard, "QK61 V2", "Demo", "USB-Kabel · VIA"),
            caps: mos_drv_via::capabilities(),
            state: state(json!({
                "light_effect": 27, "light_brightness": 80, "light_speed": 50, "light_color": "#5B8CFF",
                "keymap": { "protocol": 12, "layers": 4, "rows": 5, "cols": 14, "map": [qk61, trans.clone(), trans.clone(), trans] },
                "macros": { "count": 16, "size": 1024, "list": [[{ "t": "text", "v": "gg wp" }, { "t": "tap", "v": 40 }]] }
            })),
            started: Instant::now(),
            drain_per_min: 0.0,
        }),
    ]
}

impl Device for Mock {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<mos_core::Capability> {
        self.caps.clone()
    }
    fn read_state(&mut self) -> DevResult<State> {
        let mut s = self.state.clone();
        s.extend(self.read_live()?);
        Ok(s)
    }
    fn read_live(&mut self) -> DevResult<State> {
        let Some(start) = self.state.get("battery").and_then(|v| v.as_f64()) else { return Ok(State::new()) };
        let now = (start - self.started.elapsed().as_secs_f64() / 60.0 * self.drain_per_min).max(5.0).round();
        Ok(State::from([("battery".to_string(), json!(now as u64))]))
    }
    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        if !self.caps.iter().any(|c| c.key == key && c.writable) {
            return Err(DevError::Unsupported(key.into()));
        }
        if key == "keymap" {
            let (l, r, c) = (value["layer"].as_u64().unwrap_or(0) as usize, value["row"].as_u64().unwrap_or(0) as usize, value["col"].as_u64().unwrap_or(0) as usize);
            if let Some(cell) = self.state.get_mut("keymap").and_then(|k| k.pointer_mut(&format!("/map/{l}/{r}/{c}"))) {
                *cell = value["code"].clone();
            }
            return Ok(State::new());
        }
        if key == "macros" {
            if let Some(m) = self.state.get_mut("macros") {
                m["list"] = value.clone();
            }
            return Ok(State::from([("macros".to_string(), self.state["macros"].clone())]));
        }
        self.state.insert(key.into(), value.clone());
        Ok(State::from([(key.to_string(), value.clone())]))
    }
}
