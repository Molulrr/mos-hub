//! Xbox-Controller über XInput: angeschlossene Plätze und Akkustand.
//! XInput kennt nur vier Akkustufen (leer, niedrig, mittel, voll).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    /// Per Kabel, kein Akku zu melden.
    Wired,
    /// Stufe 0 bis 3.
    Level(u8),
    Unknown,
}

/// Grobe Prozentzahl für eine XInput-Stufe.
pub fn level_percent(level: u8) -> u8 {
    match level {
        0 => 5,
        1 => 25,
        2 => 60,
        _ => 100,
    }
}

#[cfg(windows)]
mod imp {
    use super::Battery;

    #[repr(C)]
    struct State {
        packet: u32,
        buttons: u16,
        lt: u8,
        rt: u8,
        lx: i16,
        ly: i16,
        rx: i16,
        ry: i16,
    }

    #[repr(C)]
    struct BatteryInfo {
        kind: u8,
        level: u8,
    }

    #[link(name = "xinput")]
    extern "system" {
        fn XInputGetState(index: u32, state: *mut State) -> u32;
        fn XInputGetBatteryInformation(index: u32, devtype: u8, info: *mut BatteryInfo) -> u32;
    }

    /// Plätze 0 bis 3, an denen ein Controller hängt.
    pub fn connected() -> Vec<u32> {
        (0..4u32)
            .filter(|&i| {
                let mut s = State { packet: 0, buttons: 0, lt: 0, rt: 0, lx: 0, ly: 0, rx: 0, ry: 0 };
                unsafe { XInputGetState(i, &mut s) == 0 }
            })
            .collect()
    }

    pub fn battery(index: u32) -> Option<Battery> {
        let mut b = BatteryInfo { kind: 0, level: 0 };
        if unsafe { XInputGetBatteryInformation(index, 0, &mut b) } != 0 {
            return None;
        }
        Some(match b.kind {
            0 => return None, // getrennt
            1 => Battery::Wired,
            0xFF => Battery::Unknown,
            _ => Battery::Level(b.level.min(3)),
        })
    }
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
pub fn connected() -> Vec<u32> {
    Vec::new()
}
#[cfg(not(windows))]
pub fn battery(_index: u32) -> Option<Battery> {
    None
}
