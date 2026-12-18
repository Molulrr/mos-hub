//! Treiber für VIA-Tastaturen (CIDOO QK61 V2 und jede andere VIA-Tastatur).

pub mod proto;

use mos_core::{range, val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Opt, State};
use mos_hid::hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use mos_hid::{drain, read, write, Probe};
use proto::Step;
use serde_json::{json, Value};

/// Effektnamen der QMK-RGB-Matrix in VIA-Reihenfolge. Welche die QK61 wirklich hat, ist noch ungeprüft.
pub const EFFECTS: [&str; 42] = [
    "Aus", "Einfarbig", "Alphas Mods", "Verlauf vertikal", "Verlauf horizontal", "Atmen", "Band Sättigung", "Band Helligkeit",
    "Windrad Sättigung", "Windrad Helligkeit", "Spirale Sättigung", "Spirale Helligkeit", "Farbzyklus", "Zyklus links/rechts",
    "Zyklus hoch/runter", "Regenbogen-Chevron", "Zyklus innen/außen", "Zyklus innen/außen dual", "Zyklus Windrad", "Zyklus Spirale",
    "Doppel-Leuchtfeuer", "Regenbogen-Leuchtfeuer", "Regenbogen-Windräder", "Regentropfen", "Jellybean-Tropfen", "Farbton atmen",
    "Farbton Pendel", "Farbton Welle", "Tipp-Heatmap", "Digitaler Regen", "Reaktiv einfach", "Reaktiv", "Reaktiv breit",
    "Reaktiv Multi-Breit", "Reaktiv Kreuz", "Reaktiv Multi-Kreuz", "Reaktiv Nexus", "Reaktiv Multi-Nexus", "Splash", "Multi-Splash",
    "Einfarbig Splash", "Einfarbig Multi-Splash",
];

pub fn capabilities() -> Vec<Capability> {
    vec![
        Capability::new(
            "light_effect",
            "Effekt",
            "Beleuchtung",
            Control::Choice { options: EFFECTS.iter().enumerate().map(|(i, l)| Opt::new(i, *l)).collect() },
        )
        .unverified(),
        Capability::new("light_brightness", "Helligkeit", "Beleuchtung", range(0.0, 100.0, 1.0, "%")).unverified(),
        Capability::new("light_speed", "Geschwindigkeit", "Beleuchtung", range(0.0, 100.0, 1.0, "%")).unverified(),
        Capability::new("light_color", "Farbe", "Beleuchtung", Control::Color).unverified(),
        Capability::new("keymap", "Belegung", "Belegung", Control::Keymap).unverified(),
        Capability::new("macros", "Makros", "Makros", Control::Macros).unverified(),
    ]
}

/// Ganze Nachricht schicken und Antwort mit gleichem Befehl lesen. 0xFF = Befehl unbekannt.
fn via(dev: &HidDevice, q: &[u8]) -> DevResult<[u8; 32]> {
    drain(dev);
    write(dev, &proto::report(q))?;
    let mut r = [0u8; 32];
    for _ in 0..4 {
        match read(dev, &mut r, 250) {
            Ok(_) if r[0] == q[0] => return Ok(r),
            Ok(_) if r[0] == proto::UNHANDLED => return Err(DevError::Unsupported(format!("VIA-Befehl {:02X}", q[0]))),
            Ok(_) | Err(DevError::Timeout) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(DevError::Timeout)
}

pub struct ViaProbe;

impl Probe for ViaProbe {
    fn name(&self) -> &'static str {
        "VIA-Tastatur"
    }
    fn matches(&self, d: &HidInfo) -> bool {
        d.usage_page() == proto::USAGE_PAGE
    }
    fn open(&self, api: &HidApi, ifaces: &[&HidInfo]) -> DevResult<Box<dyn Device>> {
        let mut list: Vec<&&HidInfo> = ifaces.iter().collect();
        list.sort_by_key(|d| d.usage() != proto::USAGE);
        for d in list {
            let Ok(h) = d.open_device(api) else { continue };
            if let Ok(r) = via(&h, &[proto::GET_PROTOCOL]) {
                let protocol = u16::from_be_bytes([r[1], r[2]]);
                return Ok(Box::new(Via::new(h, d, protocol)));
            }
        }
        Err(DevError::Timeout)
    }
}

pub struct Via {
    info: DeviceInfo,
    dev: HidDevice,
    protocol: u16,
    channel: Option<u8>,
    layers: usize,
    rows: usize,
    cols: usize,
    macro_count: usize,
    macro_size: usize,
}

impl Via {
    fn new(dev: HidDevice, d: &HidInfo, protocol: u16) -> Self {
        let product = d.product_string().unwrap_or("").trim().to_string();
        let maker = d.manufacturer_string().unwrap_or("").trim().to_string();
        Via {
            info: DeviceInfo {
                id: format!("keyboard-{:04x}-{:04x}", d.vendor_id(), d.product_id()),
                kind: DeviceKind::Keyboard,
                name: if product.is_empty() { "VIA-Tastatur".into() } else { product },
                vendor: if maker.is_empty() { "VIA".into() } else { maker },
                model: None,
                link: "USB-Kabel · VIA".into(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                firmware: Some(format!("VIA-Protokoll {protocol}")),
            },
            dev,
            protocol,
            channel: None,
            layers: 0,
            rows: 5,
            cols: 14,
            macro_count: 0,
            macro_size: 0,
        }
    }

    fn light_get(&self, ch: u8, id: u8) -> DevResult<[u8; 2]> {
        let r = via(&self.dev, &proto::light_query(self.protocol, ch, id, false, &[]))?;
        let o = proto::light_offset(self.protocol);
        Ok([r[o], r[o + 1]])
    }

    fn light_set(&self, id: u8, v: &[u8]) -> DevResult<()> {
        let ch = self.channel.ok_or(DevError::Unsupported("Beleuchtung".into()))?;
        via(&self.dev, &proto::light_query(self.protocol, ch, id, true, v))?;
        via(&self.dev, &proto::light_save(self.protocol, ch)).map(|_| ())
    }

    fn read_buffer(&self, cmd: u8, total: usize) -> DevResult<Vec<u8>> {
        let mut out = Vec::with_capacity(total);
        let mut off = 0usize;
        while off < total {
            let n = proto::CHUNK.min(total - off);
            let r = via(&self.dev, &proto::buffer_query(cmd, off as u16, n as u8))?;
            out.extend_from_slice(&r[4..4 + n]);
            off += n;
        }
        Ok(out)
    }

    fn read_lighting(&mut self, s: &mut State) {
        let channels: Vec<u8> = if self.protocol >= 12 { proto::CHANNELS.to_vec() } else { vec![0] };
        for ch in channels {
            let Ok(eff) = self.light_get(ch, proto::L_EFFECT) else { continue };
            self.channel = Some(ch);
            let bri = self.light_get(ch, proto::L_BRIGHTNESS).unwrap_or([0, 0]);
            let spd = self.light_get(ch, proto::L_SPEED).unwrap_or([0, 0]);
            let col = self.light_get(ch, proto::L_COLOR).unwrap_or([0, 0]);
            s.insert("light_effect".into(), json!(eff[0]));
            s.insert("light_brightness".into(), json!(pct(bri[0])));
            s.insert("light_speed".into(), json!(pct(spd[0])));
            s.insert("light_color".into(), json!(val::to_hex(proto::hs_to_rgb(col[0], col[1]))));
            return;
        }
    }

    fn read_keymap(&mut self) -> DevResult<Value> {
        let l0 = proto::keycodes(&self.read_buffer(proto::KEYMAP_GET, 2 * 5 * 21)?);
        if let Some(c) = proto::guess_cols(&l0) {
            self.cols = c;
        }
        let total = self.layers * self.rows * self.cols * 2;
        let codes = proto::keycodes(&self.read_buffer(proto::KEYMAP_GET, total)?);
        let map: Vec<Vec<Vec<u16>>> = codes.chunks(self.rows * self.cols).map(|l| l.chunks(self.cols).map(|r| r.to_vec()).collect()).collect();
        Ok(json!({ "protocol": self.protocol, "layers": self.layers, "rows": self.rows, "cols": self.cols, "map": map }))
    }

    fn read_macros(&mut self) -> DevResult<Value> {
        let buf = self.read_buffer(proto::MACRO_GET, self.macro_size)?;
        let list: Vec<Value> = proto::decode_macros(&buf, self.macro_count).iter().map(|m| steps_to_json(m)).collect();
        Ok(json!({ "count": self.macro_count, "size": self.macro_size, "list": list }))
    }
}

fn pct(v: u8) -> u64 {
    (v as f64 / 255.0 * 100.0).round() as u64
}

fn from_pct(v: &Value) -> DevResult<u8> {
    Ok((val::f64(v)?.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8)
}

fn steps_to_json(m: &[Step]) -> Value {
    Value::Array(
        m.iter()
            .map(|s| match s {
                Step::Text(t) => json!({ "t": "text", "v": t }),
                Step::Tap(c) => json!({ "t": "tap", "v": c }),
                Step::Down(c) => json!({ "t": "down", "v": c }),
                Step::Up(c) => json!({ "t": "up", "v": c }),
                Step::Delay(ms) => json!({ "t": "delay", "v": ms }),
            })
            .collect(),
    )
}

fn json_to_steps(v: &Value) -> DevResult<Vec<Step>> {
    let arr = v.as_array().ok_or(DevError::Invalid("Makro: Liste erwartet".into()))?;
    arr.iter()
        .map(|s| {
            let n = || s["v"].as_u64().ok_or(DevError::Invalid(format!("Makro-Schritt {s}")));
            Ok(match s["t"].as_str().unwrap_or("") {
                "text" => Step::Text(s["v"].as_str().unwrap_or("").into()),
                "tap" => Step::Tap(n()? as u8),
                "down" => Step::Down(n()? as u8),
                "up" => Step::Up(n()? as u8),
                "delay" => Step::Delay(n()? as u32),
                t => return Err(DevError::Invalid(format!("Makro-Schritt {t}"))),
            })
        })
        .collect()
}

impl Device for Via {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> Vec<Capability> {
        capabilities()
    }

    fn read_state(&mut self) -> DevResult<State> {
        let r = via(&self.dev, &[proto::GET_PROTOCOL])?;
        self.protocol = u16::from_be_bytes([r[1], r[2]]);
        self.layers = via(&self.dev, &[proto::LAYER_COUNT]).map(|r| r[1] as usize).unwrap_or(4).max(1);
        self.macro_count = via(&self.dev, &[proto::MACRO_COUNT]).map(|r| r[1] as usize).unwrap_or(0);
        self.macro_size = via(&self.dev, &[proto::MACRO_SIZE]).map(|r| u16::from_be_bytes([r[1], r[2]]) as usize).unwrap_or(0);

        let mut s = State::new();
        self.read_lighting(&mut s);
        s.insert("keymap".into(), self.read_keymap()?);
        if self.macro_count > 0 && self.macro_size > 0 {
            s.insert("macros".into(), self.read_macros()?);
        }
        Ok(s)
    }

    /// Kein Akku: nur prüfen, ob die Tastatur antwortet.
    fn read_live(&mut self) -> DevResult<State> {
        via(&self.dev, &[proto::GET_PROTOCOL]).map(|_| State::new())
    }

    fn apply(&mut self, key: &str, value: &Value) -> DevResult<State> {
        match key {
            "light_effect" => self.light_set(proto::L_EFFECT, &[val::u64(value)?.min(255) as u8])?,
            "light_brightness" => self.light_set(proto::L_BRIGHTNESS, &[from_pct(value)?])?,
            "light_speed" => self.light_set(proto::L_SPEED, &[from_pct(value)?])?,
            "light_color" => {
                let (h, s) = proto::rgb_to_hs(val::hex_color(value)?);
                self.light_set(proto::L_COLOR, &[h, s])?
            }
            "keymap" => {
                let (layer, row, col) = (val::u64(&value["layer"])? as usize, val::u64(&value["row"])? as usize, val::u64(&value["col"])? as usize);
                let code = val::u64(&value["code"])? as u16;
                if layer >= self.layers || row >= self.rows || col >= self.cols {
                    return Err(DevError::Invalid("Taste außerhalb der Matrix".into()));
                }
                // Puffer-Offset statt Zeile/Spalte, wie im alten Projekt.
                let off = (((layer * self.rows + row) * self.cols + col) * 2) as u16;
                via(&self.dev, &[proto::KEYMAP_SET, (off >> 8) as u8, off as u8, 2, (code >> 8) as u8, code as u8])?;
                return Ok(State::new());
            }
            "macros" => {
                let list = value.as_array().ok_or(DevError::Invalid("Makros: Liste erwartet".into()))?;
                let steps: Vec<Vec<Step>> = list.iter().map(json_to_steps).collect::<DevResult<_>>()?;
                let mut data = proto::encode_macros(&steps).map_err(DevError::Invalid)?;
                if data.len() > self.macro_size {
                    return Err(DevError::Invalid(format!("Makros zu lang ({} von {} Bytes)", data.len(), self.macro_size)));
                }
                data.resize(self.macro_size, 0);
                for (i, c) in data.chunks(proto::CHUNK).enumerate() {
                    let mut q = proto::buffer_query(proto::MACRO_SET, (i * proto::CHUNK) as u16, c.len() as u8).to_vec();
                    q.extend_from_slice(c);
                    via(&self.dev, &q)?;
                }
                return Ok(State::from([("macros".to_string(), self.read_macros()?)]));
            }
            _ => return Err(DevError::Unsupported(key.into())),
        }
        Ok(State::from([(key.to_string(), value.clone())]))
    }
}
