//! Treiber für VIA-Tastaturen (CIDOO QK61 V2 und jede andere VIA-Tastatur).

pub mod proto;

use mos_core::{range, val, Capability, Control, DevError, DevResult, Device, DeviceInfo, DeviceKind, Opt, State};
use mos_hid::hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use mos_hid::{drain, read, write, Probe};
use proto::{Step, Transport};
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
/// Über USB: Output-Report ohne ID. Über Bluetooth je nach Firmware mit Report-ID oder als Feature-Report.
fn xfer(dev: &HidDevice, t: Transport, q: &[u8]) -> DevResult<[u8; 32]> {
    let mut r = [0u8; 32];
    let take = |src: &[u8], r: &mut [u8; 32]| {
        let n = src.len().min(32);
        r[..n].copy_from_slice(&src[..n]);
    };
    match t {
        Transport::Output { id, .. } => {
            drain(dev);
            write(dev, &proto::frame(t, q))?;
            let mut b = [0u8; 65];
            for _ in 0..4 {
                match read(dev, &mut b, 250) {
                    Ok(n) => {
                        // Mit Report-IDs steht die ID vorn im Puffer.
                        let body = if id != 0 && b[0] == id { &b[1..n.max(1)] } else { &b[..n] };
                        take(body, &mut r);
                        if r[0] == q[0] {
                            return Ok(r);
                        }
                        if r[0] == proto::UNHANDLED {
                            return Err(DevError::Unsupported(format!("VIA-Befehl {:02X}", q[0])));
                        }
                    }
                    Err(DevError::Timeout) => {}
                    Err(e) => return Err(e),
                }
            }
            Err(DevError::Timeout)
        }
        Transport::Feature { id, len } => {
            dev.send_feature_report(&proto::frame(t, q)).map_err(|e| DevError::Protocol(format!("Feature senden: {e}")))?;
            let mut b = vec![0u8; 1 + len];
            for _ in 0..4 {
                std::thread::sleep(std::time::Duration::from_millis(40));
                b.fill(0);
                b[0] = id;
                let n = dev.get_feature_report(&mut b).map_err(|e| DevError::Protocol(format!("Feature lesen: {e}")))?;
                take(&b[1..n.max(1)], &mut r);
                if r[0] == q[0] {
                    return Ok(r);
                }
                if r[0] == proto::UNHANDLED {
                    return Err(DevError::Unsupported(format!("VIA-Befehl {:02X}", q[0])));
                }
            }
            Err(DevError::Timeout)
        }
    }
}

/// Läuft die Schnittstelle über Bluetooth? Windows-Pfade enthalten dann die HID-Dienst-UUID.
fn is_bluetooth(d: &HidInfo) -> bool {
    let p = d.path().to_string_lossy().to_ascii_lowercase();
    p.contains("00001812-0000-1000-8000-00805f9b34fb") || p.contains("00001124-0000-1000-8000-00805f9b34fb") || p.contains("bth")
}

/// Jede Schnittstelle nur einmal ausführlich ins Log schreiben (der Scan versucht es alle paar Sekunden).
fn log_once(key: &str, msg: impl FnOnce() -> String) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap();
    if !seen.iter().any(|k| k == key) {
        seen.push(key.to_string());
        log::info!("{}", msg());
    }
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
            let key = d.path().to_string_lossy().to_string();
            let bt = is_bluetooth(d);
            let mut desc = [0u8; 4096];
            let reports = match h.get_report_descriptor(&mut desc) {
                Ok(n) => proto::vendor_reports(&desc[..n], proto::USAGE_PAGE),
                Err(e) => {
                    log_once(&format!("{key}#desc"), || format!("VIA: Deskriptor nicht lesbar ({e})"));
                    Vec::new()
                }
            };
            let mut tried = Vec::new();
            for t in proto::transports(&reports) {
                match xfer(&h, t, &[proto::GET_PROTOCOL]) {
                    Ok(r) => {
                        let protocol = u16::from_be_bytes([r[1], r[2]]);
                        log::info!("VIA: Antwort über {t:?}{}, Protokoll {protocol}", if bt { " (Bluetooth)" } else { "" });
                        return Ok(Box::new(Via::new(h, d, protocol, t, bt)));
                    }
                    Err(e) => tried.push(format!("{t:?}: {e}")),
                }
            }
            log_once(&key, || {
                format!(
                    "VIA: {:04x}:{:04x} Usage {:02x}{} antwortet nicht. Reports laut Deskriptor: {reports:?}. Versuche: {}",
                    d.vendor_id(),
                    d.product_id(),
                    d.usage(),
                    if bt { " über Bluetooth" } else { "" },
                    tried.join(" | ")
                )
            });
        }
        // Kein Weg antwortet: Die Tastatur hängt über Funk (2,4-GHz-Empfänger oder Bluetooth).
        // Dann trotzdem anzeigen, nur ohne Einstellungen.
        let first = ifaces.first().ok_or(DevError::Timeout)?;
        Ok(Box::new(ViaPassive::new(first)))
    }
}

/// Tastatur, deren Firmware über Funk keine VIA-Befehle annimmt. Wird angezeigt, ist aber nicht steuerbar.
pub struct ViaPassive {
    info: DeviceInfo,
    hint: String,
}

impl ViaPassive {
    fn new(d: &HidInfo) -> Self {
        let bt = is_bluetooth(d);
        let product = d.product_string().unwrap_or("").trim().to_string();
        let generic = product.is_empty() || ["receiver", "dongle", "wireless", "2.4"].iter().any(|w| product.to_ascii_lowercase().contains(w));
        let name = if d.vendor_id() == 0x36B0 { "CIDOO QK61 V2".to_string() } else if generic { "Funktastatur".to_string() } else { product.clone() };
        let link = if bt { "Bluetooth" } else { "2,4-GHz-Empfänger" };
        log::info!("VIA: {name} über {link} angezeigt, ohne Einstellungen (Empfänger meldet sich als \"{product}\")");
        ViaPassive {
            info: DeviceInfo {
                id: format!("keyboard-{:04x}-{:04x}", d.vendor_id(), d.product_id()),
                kind: DeviceKind::Keyboard,
                name,
                vendor: "CIDOO".into(),
                model: None,
                link: format!("{link} · nur Anzeige"),
                vid: d.vendor_id(),
                pid: d.product_id(),
                firmware: None,
            },
            hint: format!(
                "Über {} nimmt die Tastatur keine Einstellungen an. Zum Ändern kurz per Kabel anschließen: Licht, Belegung und Makros bleiben danach auch kabellos gespeichert.",
                if bt { "Bluetooth" } else { "den 2,4-GHz-Empfänger" }
            ),
        }
    }
}

impl Device for ViaPassive {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }
    fn capabilities(&self) -> Vec<Capability> {
        Vec::new()
    }
    fn read_state(&mut self) -> DevResult<State> {
        Ok(State::from([("hint".to_string(), json!(self.hint))]))
    }
    fn read_live(&mut self) -> DevResult<State> {
        self.read_state()
    }
    fn apply(&mut self, key: &str, _value: &Value) -> DevResult<State> {
        Err(DevError::Unsupported(format!("{key}: nur per Kabel")))
    }
    fn passive(&self) -> bool {
        true
    }
}

pub struct Via {
    info: DeviceInfo,
    dev: HidDevice,
    transport: Transport,
    protocol: u16,
    channel: Option<u8>,
    layers: usize,
    rows: usize,
    cols: usize,
    macro_count: usize,
    macro_size: usize,
}

impl Via {
    fn new(dev: HidDevice, d: &HidInfo, protocol: u16, transport: Transport, bt: bool) -> Self {
        let product = d.product_string().unwrap_or("").trim().to_string();
        let maker = d.manufacturer_string().unwrap_or("").trim().to_string();
        Via {
            info: DeviceInfo {
                id: format!("keyboard-{:04x}-{:04x}", d.vendor_id(), d.product_id()),
                kind: DeviceKind::Keyboard,
                name: if product.is_empty() { "VIA-Tastatur".into() } else { product },
                vendor: if maker.is_empty() { "VIA".into() } else { maker },
                model: None,
                link: if bt { "Bluetooth · VIA".into() } else { "USB-Kabel · VIA".into() },
                vid: d.vendor_id(),
                pid: d.product_id(),
                firmware: Some(format!("VIA-Protokoll {protocol}")),
            },
            dev,
            transport,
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
        let r = xfer(&self.dev, self.transport, &proto::light_query(self.protocol, ch, id, false, &[]))?;
        let o = proto::light_offset(self.protocol);
        Ok([r[o], r[o + 1]])
    }

    fn light_set(&self, id: u8, v: &[u8]) -> DevResult<()> {
        let ch = self.channel.ok_or(DevError::Unsupported("Beleuchtung".into()))?;
        xfer(&self.dev, self.transport, &proto::light_query(self.protocol, ch, id, true, v))?;
        xfer(&self.dev, self.transport, &proto::light_save(self.protocol, ch)).map(|_| ())
    }

    fn read_buffer(&self, cmd: u8, total: usize) -> DevResult<Vec<u8>> {
        let mut out = Vec::with_capacity(total);
        let mut off = 0usize;
        while off < total {
            let n = proto::CHUNK.min(total - off);
            let r = xfer(&self.dev, self.transport, &proto::buffer_query(cmd, off as u16, n as u8))?;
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
        let r = xfer(&self.dev, self.transport, &[proto::GET_PROTOCOL])?;
        self.protocol = u16::from_be_bytes([r[1], r[2]]);
        self.layers = xfer(&self.dev, self.transport, &[proto::LAYER_COUNT]).map(|r| r[1] as usize).unwrap_or(4).max(1);
        self.macro_count = xfer(&self.dev, self.transport, &[proto::MACRO_COUNT]).map(|r| r[1] as usize).unwrap_or(0);
        self.macro_size = xfer(&self.dev, self.transport, &[proto::MACRO_SIZE]).map(|r| u16::from_be_bytes([r[1], r[2]]) as usize).unwrap_or(0);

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
        xfer(&self.dev, self.transport, &[proto::GET_PROTOCOL]).map(|_| State::new())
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
                xfer(&self.dev, self.transport, &[proto::KEYMAP_SET, (off >> 8) as u8, off as u8, 2, (code >> 8) as u8, code as u8])?;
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
                    xfer(&self.dev, self.transport, &q)?;
                }
                return Ok(State::from([("macros".to_string(), self.read_macros()?)]));
            }
            _ => return Err(DevError::Unsupported(key.into())),
        }
        Ok(State::from([(key.to_string(), value.clone())]))
    }
}
