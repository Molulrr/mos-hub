//! Monitor-Einstellungen über DDC/CI (Helligkeit 0x10, Kontrast 0x12).
//! Windows stellt dafür dxva2.dll bereit. Nicht jeder Monitor hat DDC/CI an; im Monitor-Menü heißt es oft "DDC/CI".

pub const VCP_BRIGHTNESS: u8 = 0x10;
pub const VCP_CONTRAST: u8 = 0x12;

/// "Generic PnP Monitor" und Ähnliches sagt nichts: dann "Monitor N".
pub fn display_name(desc: &str, index: usize) -> String {
    let d = desc.trim();
    let lower = d.to_ascii_lowercase();
    if d.is_empty() || lower.contains("generic") || lower.contains("pnp") || lower.contains("standard") {
        format!("Monitor {}", index + 1)
    } else {
        d.to_string()
    }
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
mod stub {
    pub struct PhysicalMonitor;
    impl PhysicalMonitor {
        pub fn description(&self) -> String {
            String::new()
        }
        pub fn get(&self, _code: u8) -> Result<(u32, u32), String> {
            Err("nur unter Windows".into())
        }
        pub fn set(&self, _code: u8, _v: u32) -> Result<(), String> {
            Err("nur unter Windows".into())
        }
    }
    pub fn monitors() -> Vec<PhysicalMonitor> {
        Vec::new()
    }
}
#[cfg(not(windows))]
pub use stub::*;

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    type MonitorEnumProc = unsafe extern "system" fn(Handle, Handle, *mut c_void, isize) -> i32;

    #[repr(C, packed)]
    struct RawPhysicalMonitor {
        handle: Handle,
        desc: [u16; 128],
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplayMonitors(hdc: Handle, clip: *const c_void, cb: MonitorEnumProc, data: isize) -> i32;
    }

    #[link(name = "dxva2")]
    extern "system" {
        fn GetNumberOfPhysicalMonitorsFromHMONITOR(hmon: Handle, count: *mut u32) -> i32;
        fn GetPhysicalMonitorsFromHMONITOR(hmon: Handle, size: u32, out: *mut RawPhysicalMonitor) -> i32;
        fn DestroyPhysicalMonitor(h: Handle) -> i32;
        fn GetVCPFeatureAndVCPFeatureReply(h: Handle, code: u8, kind: *mut u32, cur: *mut u32, max: *mut u32) -> i32;
        fn SetVCPFeature(h: Handle, code: u8, value: u32) -> i32;
    }

    /// Ein physischer Monitor. Der Griff wird beim Fallenlassen freigegeben.
    pub struct PhysicalMonitor {
        handle: Handle,
        desc: String,
    }

    // Der Griff ist ein einfacher Kernel-Handle und darf zwischen Threads wandern.
    unsafe impl Send for PhysicalMonitor {}

    impl PhysicalMonitor {
        pub fn description(&self) -> String {
            self.desc.clone()
        }
        /// (aktueller Wert, Maximum)
        pub fn get(&self, code: u8) -> Result<(u32, u32), String> {
            let (mut cur, mut max) = (0u32, 0u32);
            let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(self.handle, code, std::ptr::null_mut(), &mut cur, &mut max) };
            if ok == 0 {
                return Err(format!("DDC/CI: Wert {code:02X} nicht lesbar"));
            }
            Ok((cur, max))
        }
        pub fn set(&self, code: u8, v: u32) -> Result<(), String> {
            if unsafe { SetVCPFeature(self.handle, code, v) } == 0 {
                return Err(format!("DDC/CI: Wert {code:02X} nicht gesetzt"));
            }
            Ok(())
        }
    }

    impl Drop for PhysicalMonitor {
        fn drop(&mut self) {
            unsafe {
                DestroyPhysicalMonitor(self.handle);
            }
        }
    }

    unsafe extern "system" fn collect(hmon: Handle, _hdc: Handle, _rect: *mut c_void, data: isize) -> i32 {
        let list = &mut *(data as *mut Vec<Handle>);
        list.push(hmon);
        1
    }

    /// Alle physischen Monitore, in Windows-Reihenfolge.
    pub fn monitors() -> Vec<PhysicalMonitor> {
        let mut hmons: Vec<Handle> = Vec::new();
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), collect, &mut hmons as *mut Vec<Handle> as isize);
        }
        let mut out = Vec::new();
        for hmon in hmons {
            let mut n = 0u32;
            if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut n) } == 0 || n == 0 {
                continue;
            }
            let mut raw: Vec<RawPhysicalMonitor> = (0..n).map(|_| RawPhysicalMonitor { handle: std::ptr::null_mut(), desc: [0; 128] }).collect();
            if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, n, raw.as_mut_ptr()) } == 0 {
                continue;
            }
            for r in raw {
                // Gepackte Felder nur kopieren, nie per Referenz lesen.
                let handle = r.handle;
                let desc = r.desc;
                let len = desc.iter().position(|&c| c == 0).unwrap_or(desc.len());
                out.push(PhysicalMonitor { handle, desc: String::from_utf16_lossy(&desc[..len]) });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(display_name("Generic PnP Monitor", 0), "Monitor 1");
        assert_eq!(display_name("LG ULTRAGEAR", 1), "LG ULTRAGEAR");
        assert_eq!(display_name("", 2), "Monitor 3");
    }
}
