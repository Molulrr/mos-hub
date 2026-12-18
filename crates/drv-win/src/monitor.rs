//! Monitore über DDC/CI: Helligkeit und Kontrast, auch pro Profil.

use crate::err;
use mos_core::{range, val, Capability, DevError, DevResult, Device, DeviceInfo, DeviceKind, Discover, State};
use mos_win::ddc::{self, display_name, PhysicalMonitor, VCP_BRIGHTNESS, VCP_CONTRAST};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Monitore ohne DDC/CI so lange nicht erneut fragen (jede Anfrage dauert spürbar).
const RETRY_FAILED: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct MonitorDiscover {
    failed: HashMap<String, Instant>,
}

impl Discover for MonitorDiscover {
    fn name(&self) -> &'static str {
        "Monitor"
    }
    fn scan(&mut self) -> Vec<String> {
        self.failed.retain(|_, t| t.elapsed() < RETRY_FAILED);
        ddc::monitors()
            .iter()
            .enumerate()
            .map(|(i, m)| format!("monitor:{i}:{}", m.description()))
            .filter(|k| !self.failed.contains_key(k))
            .collect()
    }
    fn open(&mut self, key: &str) -> DevResult<Box<dyn Device>> {
        let index: usize = key.split(':').nth(1).and_then(|s| s.parse().ok()).ok_or(DevError::Invalid(key.into()))?;
        let mon = ddc::monitors().into_iter().nth(index).ok_or(DevError::Timeout)?;
        match mon.get(VCP_BRIGHTNESS) {
            Ok(_) => Ok(Box::new(Monitor::new(mon, index))),
            Err(e) => {
                log::info!("{}: {e}. DDC/CI im Monitor-Menü einschalten, dann geht es.", display_name(&mon.description(), index));
                self.failed.insert(key.to_string(), Instant::now());
                Err(DevError::Unsupported("DDC/CI".into()))
            }
        }
    }
}

pub struct Monitor {
    info: DeviceInfo,
    mon: PhysicalMonitor,
}

impl Monitor {
    fn new(mon: PhysicalMonitor, index: usize) -> Self {
        let name = display_name(&mon.description(), index);
        Monitor {
            info: DeviceInfo {
                id: format!("monitor-{index}"),
                kind: DeviceKind::Monitor,
                name,
                vendor: "Monitor".into(),
                model: None,
                link: "DDC/CI".into(),
                vid: 0,
                pid: 0,
                firmware: None,
            },
            mon,
        }
    }

    /// Wert als Prozent lesen (manche Monitore haben ein anderes Maximum als 100).
    fn percent(&self, code: u8) -> DevResult<u64> {
        let (cur, max) = self.mon.get(code).map_err(|_| DevError::Timeout)?;
        Ok(if max == 0 { cur as u64 } else { (cur as u64 * 100 + max as u64 / 2) / max as u64 })
    }

    fn set_percent(&self, code: u8, pct: u64) -> DevResult<()> {
        let (_, max) = self.mon.get(code).map_err(err)?;
        let max = if max == 0 { 100 } else { max as u64 };
        self.mon.set(code, ((pct.min(100) * max + 50) / 100) as u32).map_err(err)
    }
}

impl Device for Monitor {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<Capability> {
        vec![
            Capability::new("brightness", "Helligkeit", "Bild", range(0.0, 100.0, 1.0, "%")).hint("Über DDC/CI, wie im Monitor-Menü. Wird pro Profil gespeichert."),
            Capability::new("contrast", "Kontrast", "Bild", range(0.0, 100.0, 1.0, "%")),
        ]
    }
    fn read_state(&mut self) -> DevResult<State> {
        let mut s = State::new();
        s.insert("brightness".into(), json!(self.percent(VCP_BRIGHTNESS)?));
        if let Ok(c) = self.percent(VCP_CONTRAST) {
            s.insert("contrast".into(), json!(c));
        }
        Ok(s)
    }
    fn read_live(&mut self) -> DevResult<State> {
        // DDC/CI ist langsam: laufend nichts abfragen, nur beim vollen Lesen alle 2 Minuten.
        Ok(State::new())
    }
    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        let code = match key {
            "brightness" => VCP_BRIGHTNESS,
            "contrast" => VCP_CONTRAST,
            _ => return Err(DevError::Unsupported(key.into())),
        };
        let pct = val::u64(value)?.min(100);
        self.set_percent(code, pct)?;
        Ok(State::from([(key.to_string(), json!(pct))]))
    }
}
