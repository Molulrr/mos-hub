//! ASTRO A50 Gen 5 (Basisstation 046d:0b1c, Usage Page 0xFF32).
//! Frame mit 64 Bytes: [02, 0c, len, 00, cmd, handle, payload…], len = 3 + Nutzdaten.
//! Quelle: HeadsetControl, an Mos Hardware bestätigt (altes MoS Hub).
//! Nur Standardbibliothek, damit die Tests ohne Abhängigkeiten laufen.

pub const VID: u16 = 0x046D;
pub const PID: u16 = 0x0B1C;
pub const USAGE_PAGE: u16 = 0xFF32;

pub const EQ_FREQS: [u16; 10] = [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000];
pub const EQ_MIN_DB: f64 = -6.0;
pub const EQ_MAX_DB: f64 = 6.0;
pub const EQ_Q: f64 = 0.7;
pub const NOISE_GATE: [u8; 3] = [0, 1, 4];
pub const VOLUME_MAX: u8 = 21;

pub const BATTERY: (u8, u8) = (0x06, 0x0C);
pub const CHATMIX: (u8, u8) = (0x0A, 0x0C);
pub const VOLUME_GET: (u8, u8) = (0x08, 0x0C);
pub const VOLUME_SET: (u8, u8) = (0x08, 0x1B);
pub const SIDETONE: (u8, u8) = (0x09, 0x1C);
pub const LED: (u8, u8) = (0x0F, 0x1C);
pub const NOISE: (u8, u8) = (0x14, 0x2D);
pub const EQ: (u8, u8) = (0x0D, 0x2C);

pub fn frame((cmd, handle): (u8, u8), payload: &[u8]) -> [u8; 64] {
    assert!(payload.len() <= 58, "Nutzdaten zu lang");
    let mut f = [0u8; 64];
    f[0] = 0x02;
    f[1] = 0x0C;
    f[2] = 3 + payload.len() as u8;
    f[4] = cmd;
    f[5] = handle;
    f[6..6 + payload.len()].copy_from_slice(payload);
    f
}

/// Ist `b` die Antwort auf `cmd`?
pub fn is_reply(b: &[u8], cmd: u8) -> bool {
    b.len() >= 9 && b[0] == 0x02 && b[1] == 0x0C && b[4] == cmd && b[2] > 3
}

/// Akku in %, lädt?
pub fn battery(b: &[u8]) -> (u8, bool) {
    (b[6].min(100), b[8] != 0)
}

pub fn chatmix(b: &[u8]) -> u8 {
    b[6]
}

/// Lautstärke steht nur in längeren Antworten.
pub fn volume(b: &[u8]) -> Option<u8> {
    (b[2] >= 6).then_some(b[8])
}

pub fn sidetone(level: u8) -> [u8; 3] {
    [0x01, 0xFF, level.min(6)]
}

pub fn volume_set(n: u8) -> [u8; 2] {
    [0xFF, n.min(VOLUME_MAX)]
}

/// 10 Bänder: Frequenz (BE16), Q·32 (LE16), Gain = 120 + dB·20 (±6 dB).
pub fn eq_payload(gains_db: &[f64]) -> Vec<u8> {
    let mut p = vec![0x01, 0x03, 0x00];
    let q = (EQ_Q * 32.0).round().clamp(1.0, 255.0) as u16;
    for (i, f) in EQ_FREQS.iter().enumerate() {
        let db = gains_db.get(i).copied().unwrap_or(0.0).clamp(EQ_MIN_DB, EQ_MAX_DB);
        let g = (120.0 + db * 20.0).round() as u8;
        p.extend([(f >> 8) as u8, *f as u8, q as u8, (q >> 8) as u8, g]);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout() {
        let f = frame(SIDETONE, &sidetone(9));
        assert_eq!(&f[..9], &[0x02, 0x0C, 6, 0x00, 0x09, 0x1C, 0x01, 0xFF, 6]);
        assert_eq!(f.len(), 64);
    }

    #[test]
    fn eq_encoding() {
        let p = eq_payload(&[6.0, -6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0]);
        assert_eq!(p.len(), 3 + 10 * 5);
        assert_eq!(&p[3..8], &[0x00, 20, 22, 0, 240]); // 20 Hz, Q 0.7*32 = 22, +6 dB
        assert_eq!(p[12], 0); // -6 dB
        assert_eq!(&p[48..53], &[0x4E, 0x20, 22, 0, 240]); // 20000 Hz, +12 wird auf +6 begrenzt
        assert!(frame(EQ, &p)[2] == 56);
    }

    #[test]
    fn parse_replies() {
        let mut b = [0u8; 64];
        b[..9].copy_from_slice(&[0x02, 0x0C, 6, 0, 0x06, 0x0C, 87, 0, 1]);
        assert!(is_reply(&b, 0x06));
        assert!(!is_reply(&b, 0x08));
        assert_eq!(battery(&b), (87, true));
        assert_eq!(volume(&b), Some(1));
    }
}
