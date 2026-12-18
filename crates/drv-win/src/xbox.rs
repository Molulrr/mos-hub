//! Xbox-Controller über XInput: Akkustand. Per Kabel, Xbox-Funkadapter oder Bluetooth.

use mos_core::{Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Discover, State};
use mos_win::xinput::{self, level_percent, Battery};
use serde_json::{json, Value};

pub struct XboxDiscover;

impl Discover for XboxDiscover {
    fn name(&self) -> &'static str {
        "Xbox-Controller"
    }
    fn scan(&mut self) -> Vec<String> {
        xinput::connected().into_iter().map(|i| format!("xbox:{i}")).collect()
    }
    fn open(&mut self, key: &str) -> DevResult<Box<dyn Device>> {
        let slot: u32 = key.trim_start_matches("xbox:").parse().map_err(|_| DevError::Invalid(key.into()))?;
        let wired = xinput::battery(slot) == Some(Battery::Wired);
        Ok(Box::new(Xbox {
            slot,
            info: DeviceInfo {
                id: format!("controller-xbox-{slot}"),
                kind: DeviceKind::Controller,
                name: "Xbox Controller".into(),
                vendor: "Microsoft".into(),
                model: None,
                link: if wired { "USB-Kabel · XInput".into() } else { "Funk · XInput".into() },
                vid: 0x045E,
                pid: 0,
                firmware: None,
            },
        }))
    }
}

pub struct Xbox {
    slot: u32,
    info: DeviceInfo,
}

impl Device for Xbox {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::new("battery", "Akku", "Controller", Control::Battery).readonly().hint("Xbox-Controller melden nur vier Stufen: leer, niedrig, mittel, voll.")]
    }
    fn read_state(&mut self) -> DevResult<State> {
        self.read_live()
    }
    fn read_live(&mut self) -> DevResult<State> {
        Ok(match xinput::battery(self.slot) {
            Some(Battery::Level(l)) => State::from([("battery".to_string(), json!(level_percent(l))), ("charging".to_string(), json!(false))]),
            Some(Battery::Wired) => State::from([("charging".to_string(), json!(true))]),
            _ => State::new(),
        })
    }
    fn apply(&mut self, key: &str, _value: &Value) -> DevResult<State> {
        Err(DevError::Unsupported(key.into()))
    }
}
