//! Geräte, die MoS Hub über Windows selbst steuert statt über HID:
//! Mikrofon und Audio-Ausgabe, Monitore (DDC/CI) und Xbox-Controller (XInput).

pub mod mic;
pub mod monitor;
pub mod xbox;

use mos_core::{DevError, Discover};

pub fn discovers() -> Vec<Box<dyn Discover>> {
    vec![Box::new(mic::MicDiscover::default()), Box::new(monitor::MonitorDiscover::default()), Box::new(xbox::XboxDiscover)]
}

fn err(e: String) -> DevError {
    DevError::Protocol(e)
}

/// Kurzer, stabiler Fingerabdruck (FNV-1a), damit sich ein Schlüssel ändert, wenn sich die Geräteliste ändert.
fn fingerprint<'a>(parts: impl Iterator<Item = &'a str>) -> String {
    let mut h: u32 = 0x811C_9DC5;
    for p in parts {
        for b in p.bytes().chain(std::iter::once(0)) {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    format!("{h:08x}")
}
