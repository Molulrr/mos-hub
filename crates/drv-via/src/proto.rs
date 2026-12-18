//! VIA Raw HID (Usage Page 0xFF60, Usage 0x61): 32 Bytes pro Nachricht, beim Schreiben mit Report-ID 0 davor.
//! Quelle: VIA-Spezifikation und das alte MoS Hub. An der QK61 V2 noch nicht getestet.
//! Nur Standardbibliothek, damit die Tests ohne Abhängigkeiten laufen.

pub const USAGE_PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;

pub const GET_PROTOCOL: u8 = 0x01;
pub const CUSTOM_SET: u8 = 0x07;
pub const CUSTOM_GET: u8 = 0x08;
pub const CUSTOM_SAVE: u8 = 0x09;
pub const MACRO_COUNT: u8 = 0x0C;
pub const MACRO_SIZE: u8 = 0x0D;
pub const MACRO_GET: u8 = 0x0E;
pub const MACRO_SET: u8 = 0x0F;
pub const LAYER_COUNT: u8 = 0x11;
pub const KEYMAP_GET: u8 = 0x12;
pub const KEYMAP_SET: u8 = 0x13;
pub const UNHANDLED: u8 = 0xFF;
pub const CHUNK: usize = 28;

/// Licht-Werte: 1 Helligkeit, 2 Effekt, 3 Geschwindigkeit, 4 Farbe (Farbton, Sättigung).
pub const L_BRIGHTNESS: u8 = 1;
pub const L_EFFECT: u8 = 2;
pub const L_SPEED: u8 = 3;
pub const L_COLOR: u8 = 4;
/// Kanäle ab Protokoll 12: 3 = RGB-Matrix, 2 = RGB-Light, 1 = Backlight.
pub const CHANNELS: [u8; 3] = [3, 2, 1];

pub fn report(q: &[u8]) -> [u8; 33] {
    let mut b = [0u8; 33];
    b[1..1 + q.len()].copy_from_slice(q);
    b
}

/// Licht-Anfrage. Neue Firmware (≥ 12): [cmd, Kanal, ID], alte: [cmd, 0x7F + ID].
pub fn light_query(protocol: u16, ch: u8, id: u8, set: bool, val: &[u8]) -> Vec<u8> {
    let cmd = if set { CUSTOM_SET } else { CUSTOM_GET };
    let mut q = if protocol >= 12 { vec![cmd, ch, id] } else { vec![cmd, 0x7F + id] };
    q.extend_from_slice(val);
    q
}

/// Wo in der Antwort der Wert steht.
pub fn light_offset(protocol: u16) -> usize {
    if protocol >= 12 { 3 } else { 2 }
}

pub fn light_save(protocol: u16, ch: u8) -> Vec<u8> {
    if protocol >= 12 { vec![CUSTOM_SAVE, ch] } else { vec![CUSTOM_SAVE] }
}

pub fn buffer_query(cmd: u8, offset: u16, len: u8) -> [u8; 4] {
    [cmd, (offset >> 8) as u8, offset as u8, len]
}

pub fn keycodes(bytes: &[u8]) -> Vec<u16> {
    bytes.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect()
}

/// Matrix-Breite raten: In Ebene 0 steht Q direkt unter 1 (Spalte 1, Zeile 1) und A in Zeile 2, Spalte 1.
pub fn guess_cols(layer0: &[u16]) -> Option<usize> {
    const KC_Q: u16 = 0x14;
    const KC_A: u16 = 0x04;
    (10..=20).find(|&c| layer0.get(c + 1) == Some(&KC_Q) && layer0.get(2 * c + 1) == Some(&KC_A))
}

/* ---------- Makros ---------- */

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Text(String),
    Tap(u8),
    Down(u8),
    Up(u8),
    Delay(u32),
}

/// Makro-Puffer: Makros durch 0x00 getrennt. Aktionen [1, aktion, code], Pause [1, 4, ziffern…, '|'].
pub fn decode_macros(buf: &[u8], count: usize) -> Vec<Vec<Step>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let flush = |text: &mut String, cur: &mut Vec<Step>| {
        if !text.is_empty() {
            cur.push(Step::Text(std::mem::take(text)));
        }
    };
    while i < buf.len() && out.len() < count {
        match buf[i] {
            0x00 => {
                flush(&mut text, &mut cur);
                out.push(std::mem::take(&mut cur));
                i += 1;
            }
            0x01 => {
                flush(&mut text, &mut cur);
                let action = buf.get(i + 1).copied().unwrap_or(0);
                if action == 4 {
                    let end = buf[i + 2..].iter().position(|&c| c == b'|').map(|p| i + 2 + p).unwrap_or(buf.len());
                    let ms = std::str::from_utf8(&buf[i + 2..end]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
                    cur.push(Step::Delay(ms));
                    i = end + 1;
                } else {
                    let code = buf.get(i + 2).copied().unwrap_or(0);
                    cur.push(match action {
                        2 => Step::Down(code),
                        3 => Step::Up(code),
                        _ => Step::Tap(code),
                    });
                    i += 3;
                }
            }
            c => {
                text.push(c as char);
                i += 1;
            }
        }
    }
    if out.len() < count {
        flush(&mut text, &mut cur);
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out.resize(count, Vec::new());
    out
}

pub fn encode_macros(macros: &[Vec<Step>]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for (n, m) in macros.iter().enumerate() {
        for st in m {
            match st {
                Step::Text(t) => {
                    if let Some(c) = t.chars().find(|c| !c.is_ascii() || c.is_ascii_control()) {
                        return Err(format!("M{n}: Zeichen „{c}“ kann die Tastatur nicht tippen, bitte als Taste eintragen"));
                    }
                    out.extend_from_slice(t.as_bytes());
                }
                Step::Tap(c) => out.extend([1, 1, *c]),
                Step::Down(c) => out.extend([1, 2, *c]),
                Step::Up(c) => out.extend([1, 3, *c]),
                Step::Delay(ms) => {
                    out.extend([1, 4]);
                    out.extend(ms.to_string().as_bytes());
                    out.push(b'|');
                }
            }
        }
        out.push(0);
    }
    Ok(out)
}

/* ---------- Farbe ---------- */

/// VIA speichert Farbe als Farbton/Sättigung (0–255). Hier für die Anzeige als RGB.
pub fn hs_to_rgb(h: u8, s: u8) -> [u8; 3] {
    let h = h as f64 / 255.0 * 6.0;
    let s = s as f64 / 255.0;
    let i = h.floor() as i32 % 6;
    let f = h - h.floor();
    let (p, q, t) = (1.0 - s, 1.0 - s * f, 1.0 - s * (1.0 - f));
    let (r, g, b) = match i {
        0 => (1.0, t, p),
        1 => (q, 1.0, p),
        2 => (p, 1.0, t),
        3 => (p, q, 1.0),
        4 => (t, p, 1.0),
        _ => (1.0, p, q),
    };
    [(r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8]
}

pub fn rgb_to_hs([r, g, b]: [u8; 3]) -> (u8, u8) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max == 0.0 { 0.0 } else { d / max };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (((h / 6.0) * 255.0).round() as u8, (s * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries() {
        assert_eq!(light_query(12, 3, L_EFFECT, false, &[]), vec![0x08, 3, 2]);
        assert_eq!(light_query(9, 3, L_EFFECT, true, &[5]), vec![0x07, 0x81, 5]);
        assert_eq!(buffer_query(KEYMAP_GET, 300, 28), [0x12, 0x01, 0x2C, 28]);
        assert_eq!(report(&[0x01])[..3], [0, 1, 0]);
    }

    #[test]
    fn matrix_guess() {
        let mut l0 = vec![0u16; 70];
        l0[14 + 1] = 0x14;
        l0[28 + 1] = 0x04;
        assert_eq!(guess_cols(&l0), Some(14));
        assert_eq!(guess_cols(&[0; 70]), None);
    }

    #[test]
    fn macro_roundtrip() {
        let m = vec![
            vec![Step::Text("gg wp".into()), Step::Tap(0x28)],
            vec![Step::Down(0xE0), Step::Tap(0x06), Step::Up(0xE0), Step::Delay(120)],
            vec![],
        ];
        let buf = encode_macros(&m).unwrap();
        assert_eq!(&buf[..9], b"gg wp\x01\x01\x28\x00");
        assert_eq!(decode_macros(&buf, 4), vec![m[0].clone(), m[1].clone(), vec![], vec![]]);
        assert!(encode_macros(&[vec![Step::Text("ä".into())]]).is_err());
    }

    #[test]
    fn color_roundtrip() {
        assert_eq!(hs_to_rgb(0, 255), [255, 0, 0]);
        assert_eq!(hs_to_rgb(0, 0), [255, 255, 255]);
        let (h, s) = rgb_to_hs([0, 0, 255]);
        assert_eq!(hs_to_rgb(h, s), [0, 0, 255]);
    }
}
