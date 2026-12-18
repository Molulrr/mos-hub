//! DualSense-Protokoll (reine Funktionen). Quelle: Linux-Treiber hid-playstation.c.
//!
//! USB: Eingabe-Report 0x01 (64 Byte), Status-Byte an Stelle 53. Ausgabe-Report 0x02 (48 Byte).
//! Bluetooth: Erst nach dem Lesen von Feature-Report 0x05 schickt der Controller den vollen Report 0x31
//! (78 Byte, Status an Stelle 54). Ausgabe über Bluetooth: Report 0x31 mit CRC32 am Ende.

pub const VID: u16 = 0x054C;
pub const PIDS: [u16; 2] = [0x0CE6, 0x0DF2]; // DualSense, DualSense Edge

pub const IN_USB: u8 = 0x01;
pub const IN_BT: u8 = 0x31;
pub const FEATURE_CALIBRATION: u8 = 0x05;
pub const FEATURE_CALIBRATION_LEN: usize = 41;
pub const OUT_USB_LEN: usize = 48;
pub const OUT_BT_LEN: usize = 78;

/// Akku aus dem Status-Byte: (Prozent, lädt).
pub fn battery(status: u8) -> (u8, bool) {
    let level = status & 0x0F;
    let pct = (level as u16 * 10 + 5).min(100) as u8;
    match status >> 4 {
        0x0 => (pct, false),
        0x1 => (pct, true),
        0x2 => (100, true), // voll
        _ => (pct, false),  // Fehler (Spannung, Temperatur): Wert trotzdem anzeigen
    }
}

/// Status-Byte aus einem Eingabe-Report holen. Mit ID an Stelle 0, wie hidapi liefert.
pub fn status_of(report: &[u8]) -> Option<u8> {
    match report.first()? {
        &IN_USB if report.len() > 53 => Some(report[53]),
        &IN_BT if report.len() > 54 => Some(report[54]),
        _ => None,
    }
}

/// Der gemeinsame Teil des Ausgabe-Reports (47 Byte) mit Lichtleiste.
fn common(rgb: [u8; 3], first: bool) -> [u8; 47] {
    let mut c = [0u8; 47];
    c[1] = 0x04; // valid_flag1: Lichtleiste
    if first {
        c[38] = 0x02; // valid_flag2: Lichtleisten-Setup freigeben
        c[41] = 0x02; // lightbar_setup: Standard-Blau ausblenden, eigene Farbe zeigen
    }
    c[44] = rgb[0];
    c[45] = rgb[1];
    c[46] = rgb[2];
    c
}

pub fn lightbar_usb(rgb: [u8; 3], first: bool) -> [u8; OUT_USB_LEN] {
    let mut r = [0u8; OUT_USB_LEN];
    r[0] = 0x02;
    r[1..48].copy_from_slice(&common(rgb, first));
    r
}

pub fn lightbar_bt(rgb: [u8; 3], first: bool, seq: u8) -> [u8; OUT_BT_LEN] {
    let mut r = [0u8; OUT_BT_LEN];
    r[0] = 0x31;
    r[1] = (seq & 0x0F) << 4;
    r[2] = 0x10; // Tag
    r[3..50].copy_from_slice(&common(rgb, first));
    let crc = crc32(&[&[0xA2], &r[..74]]);
    r[74..78].copy_from_slice(&crc.to_le_bytes());
    r
}

/// Standard-CRC32 (wie zlib) über mehrere Stücke.
pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for &b in *part {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_levels() {
        assert_eq!(battery(0x08), (85, false));
        assert_eq!(battery(0x13), (35, true));
        assert_eq!(battery(0x2A), (100, true));
        assert_eq!(battery(0x0A), (100, false));
    }

    #[test]
    fn status_offsets() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x15;
        assert_eq!(status_of(&usb), Some(0x15));
        let mut bt = [0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x07;
        assert_eq!(status_of(&bt), Some(0x07));
        assert_eq!(status_of(&[0x01, 2, 3]), None);
    }

    #[test]
    fn crc_known_value() {
        // CRC32 von "123456789" ist 0xCBF43926.
        assert_eq!(crc32(&[b"1234", b"56789"]), 0xCBF4_3926);
    }

    #[test]
    fn lightbar_layout() {
        let u = lightbar_usb([1, 2, 3], true);
        assert_eq!((u[0], u[2], u[39], u[42]), (0x02, 0x04, 0x02, 0x02));
        assert_eq!(&u[45..48], &[1, 2, 3]);
        let b = lightbar_bt([9, 8, 7], false, 3);
        assert_eq!((b[0], b[1], b[2], b[4]), (0x31, 0x30, 0x10, 0x04));
        assert_eq!(&b[47..50], &[9, 8, 7]);
        let crc = crc32(&[&[0xA2], &b[..74]]);
        assert_eq!(&b[74..], &crc.to_le_bytes());
    }
}
