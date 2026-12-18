//! Treiber PS5 DualSense (und Edge): Akku lesen, Lichtleiste setzen. Per USB-Kabel und Bluetooth.

pub mod proto;

use mos_core::{val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, State};
use mos_hid::hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use mos_hid::Probe;
use serde_json::{json, Value};

pub fn capabilities() -> Vec<Capability> {
    vec![
        Capability::new("battery", "Akku", "Controller", Control::Battery).readonly(),
        Capability::new("lightbar", "Lichtleiste", "Controller", Control::Color)
            .unverified()
            .hint("Schwarz schaltet sie aus. Der Controller merkt sich die Farbe nicht: MoS Hub setzt sie beim Verbinden neu."),
    ]
}

fn is_bluetooth(d: &HidInfo) -> bool {
    let p = d.path().to_string_lossy().to_ascii_lowercase();
    p.contains("00001124-0000-1000-8000-00805f9b34fb") || p.contains("bth")
}

pub struct DsProbe;

impl Probe for DsProbe {
    fn name(&self) -> &'static str {
        "DualSense"
    }
    fn matches(&self, d: &HidInfo) -> bool {
        d.vendor_id() == proto::VID && proto::PIDS.contains(&d.product_id())
    }
    fn open(&self, api: &HidApi, ifaces: &[&HidInfo]) -> DevResult<Box<dyn Device>> {
        let d = ifaces.first().ok_or(DevError::Protocol("keine Schnittstelle".into()))?;
        let dev = d.open_device(api).map_err(|e| DevError::Disconnected(e.to_string()))?;
        let bt = is_bluetooth(d);
        if bt {
            // Schaltet den Controller auf den vollen Report 0x31 mit Akkustand um.
            let mut f = [0u8; proto::FEATURE_CALIBRATION_LEN];
            f[0] = proto::FEATURE_CALIBRATION;
            let _ = dev.get_feature_report(&mut f);
        }
        let edge = d.product_id() == proto::PIDS[1];
        let info = DeviceInfo {
            id: format!("controller-{:04x}-{:04x}", d.vendor_id(), d.product_id()),
            kind: DeviceKind::Controller,
            name: if edge { "DualSense Edge".into() } else { "DualSense".into() },
            vendor: "Sony".into(),
            model: None,
            link: if bt { "Bluetooth".into() } else { "USB-Kabel".into() },
            vid: d.vendor_id(),
            pid: d.product_id(),
            firmware: None,
        };
        log::info!("DualSense über {}", info.link);
        Ok(Box::new(DualSense { info, dev, bt, seq: 0, lightbar: None, setup_done: false }))
    }
}

pub struct DualSense {
    info: DeviceInfo,
    dev: HidDevice,
    bt: bool,
    seq: u8,
    lightbar: Option<[u8; 3]>,
    setup_done: bool,
}

impl DualSense {
    /// Der Controller schickt laufend Reports. Die gepufferten überspringen und den neuesten nehmen.
    fn latest_status(&self) -> DevResult<u8> {
        let mut b = [0u8; 80];
        let mut last = None;
        for _ in 0..64 {
            match self.dev.read_timeout(&mut b, 0) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(s) = proto::status_of(&b[..n]) {
                        last = Some(s);
                    }
                }
                Err(e) => return Err(DevError::Disconnected(e.to_string())),
            }
        }
        if let Some(s) = last {
            return Ok(s);
        }
        for _ in 0..6 {
            match self.dev.read_timeout(&mut b, 100) {
                Ok(0) => continue,
                Ok(n) => {
                    if let Some(s) = proto::status_of(&b[..n]) {
                        return Ok(s);
                    }
                }
                Err(e) => return Err(DevError::Disconnected(e.to_string())),
            }
        }
        Err(DevError::Timeout)
    }

    fn write_lightbar(&mut self, rgb: [u8; 3]) -> DevResult<()> {
        let first = !self.setup_done;
        let res = if self.bt {
            self.seq = self.seq.wrapping_add(1) & 0x0F;
            self.dev.write(&proto::lightbar_bt(rgb, first, self.seq))
        } else {
            self.dev.write(&proto::lightbar_usb(rgb, first))
        };
        res.map_err(|e| DevError::Disconnected(e.to_string()))?;
        self.setup_done = true;
        self.lightbar = Some(rgb);
        Ok(())
    }
}

impl Device for DualSense {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<Capability> {
        capabilities()
    }
    fn read_state(&mut self) -> DevResult<State> {
        let mut s = self.read_live()?;
        if let Some(rgb) = self.lightbar {
            s.insert("lightbar".into(), json!(val::to_hex(rgb)));
        }
        Ok(s)
    }
    fn read_live(&mut self) -> DevResult<State> {
        let (pct, charging) = proto::battery(self.latest_status()?);
        Ok(State::from([("battery".to_string(), json!(pct)), ("charging".to_string(), json!(charging))]))
    }
    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        match key {
            "lightbar" => {
                let rgb = val::hex_color(value)?;
                self.write_lightbar(rgb)?;
                Ok(State::from([("lightbar".to_string(), json!(val::to_hex(rgb)))]))
            }
            _ => Err(DevError::Unsupported(key.into())),
        }
    }
}
