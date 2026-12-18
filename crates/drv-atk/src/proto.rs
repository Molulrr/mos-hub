//! ATK/VXE-Protokoll (VXE R1 Pro Max). Quelle: madr / libatk-rs, ATK HUB und das alte MoS Hub (Akku bestätigt).
//! Paket mit 17 Bytes: [08, cmd, 00, 00, addr, len, data×10, chk], chk = 0x55 − Summe der ersten 16 Bytes.
//! Werte im EEPROM stehen als Paar [v, 0x55 − v], Gruppen aus 3 Werten als [a, b, c, 0x55 − a − b − c].
//! Nur Standardbibliothek, damit die Tests ohne Abhängigkeiten laufen.

pub const VIDS: [u16; 2] = [0x3554, 0x373B];
/// Bekannte IDs der R1 Pro Max laut ATK HUB.
pub const KNOWN: [(u16, u16); 2] = [(0x3554, 0xF58C), (0x373B, 0x1273)];
pub const VENDOR_PAGES: [u16; 2] = [0xFF04, 0xFF05];

pub const REPORT: u8 = 0x08;
pub const CMD_BATTERY: u8 = 0x04;
pub const CMD_WRITE: u8 = 0x07;
pub const CMD_READ: u8 = 0x08;

pub const ADDR_MAIN: u8 = 0x00; // Polling, Anzahl Stufen, aktive Stufe
pub const ADDR_DPI: u8 = 0x0C; // + 4 × Stufe (gelesen paarweise: + 8 × Paar)
pub const ADDR_COLOR: u8 = 0x2C; // + 4 × Stufe
pub const ADDR_PERF: u8 = 0xA9; // Debounce, Motion Sync, Schlaf, Angle Snap, Ripple
pub const ADDR_SENSOR: u8 = 0xB5; // [?, Schlaf, Sensor-Modus]
pub const ADDR_KEYS: u8 = 0x60; // + 4 × Taste
pub const MAX_STAGES: usize = 8;
pub const BUTTONS: usize = 5;

pub const RATES: [(u32, u8); 6] = [(125, 0x08), (250, 0x04), (500, 0x02), (1000, 0x01), (2000, 0x10), (4000, 0x20)];

pub fn packet(cmd: u8, addr: u8, len: u8, data: &[u8]) -> [u8; 17] {
    assert!(data.len() <= 10, "höchstens 10 Datenbytes");
    let mut f = [0u8; 17];
    f[0] = REPORT;
    f[1] = cmd;
    f[4] = addr;
    f[5] = len;
    f[6..6 + data.len()].copy_from_slice(data);
    f[16] = 0x55u8.wrapping_sub(f[..16].iter().fold(0u8, |s, b| s.wrapping_add(*b)));
    f
}

pub fn read_req(addr: u8, len: u8) -> [u8; 17] {
    packet(CMD_READ, addr, len, &[])
}

pub fn write_req(addr: u8, data: &[u8]) -> [u8; 17] {
    packet(CMD_WRITE, addr, data.len() as u8, data)
}

/// Passt die Antwort `b` zur Anfrage?
pub fn is_reply(b: &[u8], cmd: u8, addr: u8, len: u8) -> bool {
    b.len() >= 16 && b[0] == REPORT && b[1] == cmd && (len == 0 || b[4] == addr)
}

pub fn pairs(v: &[u8]) -> Vec<u8> {
    v.iter().flat_map(|&x| [x, 0x55u8.wrapping_sub(x)]).collect()
}

pub fn group(a: u8, b: u8, c: u8) -> [u8; 4] {
    [a, b, c, 0x55u8.wrapping_sub(a).wrapping_sub(b).wrapping_sub(c)]
}

pub fn rate_code(hz: u32) -> Option<u8> {
    RATES.iter().find(|r| r.0 == hz).map(|r| r.1)
}

pub fn rate_hz(code: u8) -> Option<u32> {
    RATES.iter().find(|r| r.1 == code).map(|r| r.0)
}

/// DPI-Gruppe: Wert dpi/50 − 1, High-Byte (y>>8)<<6 | (x>>8)<<2.
pub fn dpi_enc(x: u32, y: u32) -> [u8; 4] {
    let x = x.clamp(50, 26000) / 50 - 1;
    let y = y.clamp(50, 26000) / 50 - 1;
    group(x as u8, y as u8, (((y >> 8) as u8) << 6) | (((x >> 8) as u8) << 2))
}

pub fn dpi_dec(xl: u8, yl: u8, hi: u8) -> (u32, u32) {
    let x = ((((hi >> 2) & 0x0F) as u32) << 8) | xl as u32;
    let y = ((((hi >> 6) & 0x03) as u32) << 8) | yl as u32;
    ((x + 1) * 50, (y + 1) * 50)
}

/// Adresse und Versatz (0 oder 4) einer Stufe im Paar-Block.
pub fn stage_slot(base: u8, stage: usize) -> (u8, usize) {
    (base + 8 * (stage / 2) as u8, (stage % 2) * 4)
}

/// Akku-Antwort: (Prozent, lädt, Millivolt)
pub fn battery(b: &[u8]) -> (u8, bool, u16) {
    (b[6].min(100), b[7] == 1, u16::from_be_bytes([b[8], b[9]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum() {
        let p = packet(CMD_BATTERY, 0, 0, &[]);
        assert_eq!(p[16], 0x55 - 0x08 - 0x04);
        let p = write_req(ADDR_MAIN, &pairs(&[0x01, 4, 1]));
        assert_eq!(&p[..12], &[0x08, 0x07, 0, 0, 0x00, 6, 0x01, 0x54, 4, 0x51, 1, 0x54]);
        let sum = p[..16].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        assert_eq!(sum.wrapping_add(p[16]), 0x55);
    }

    #[test]
    fn dpi_roundtrip() {
        for dpi in [50, 400, 800, 1600, 3200, 12800, 26000] {
            let g = dpi_enc(dpi, dpi);
            assert_eq!(dpi_dec(g[0], g[1], g[2]), (dpi, dpi));
            assert_eq!(g[0].wrapping_add(g[1]).wrapping_add(g[2]).wrapping_add(g[3]), 0x55);
        }
        // 26000 DPI: 519 = 0x207 -> High-Bits 2
        assert_eq!(dpi_enc(26000, 26000)[2], (2 << 6) | (2 << 2));
    }

    #[test]
    fn rates_and_slots() {
        assert_eq!(rate_code(4000), Some(0x20));
        assert_eq!(rate_hz(0x01), Some(1000));
        assert_eq!(rate_code(333), None);
        assert_eq!(stage_slot(ADDR_DPI, 0), (0x0C, 0));
        assert_eq!(stage_slot(ADDR_DPI, 3), (0x14, 4));
        assert_eq!(stage_slot(ADDR_COLOR, 7), (0x44, 4));
    }

    #[test]
    fn battery_reply() {
        let mut b = [0u8; 17];
        b[..10].copy_from_slice(&[0x08, 0x04, 0, 0, 0, 0, 77, 1, 0x0F, 0xA0]);
        assert!(is_reply(&b, CMD_BATTERY, 0, 0));
        assert_eq!(battery(&b), (77, true, 4000));
    }
}
