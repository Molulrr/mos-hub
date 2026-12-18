//! Minimale COM-Hilfen: Schnittstellen als rohe Zeiger, Methoden über den Index in der vtable.

use std::ffi::c_void;

pub type HRESULT = i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

pub const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> GUID {
    GUID { d1, d2, d3, d4 }
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HRESULT;
    fn CoCreateInstance(clsid: *const GUID, outer: *mut c_void, ctx: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    pub fn CoTaskMemFree(pv: *mut c_void);
    pub fn PropVariantClear(pv: *mut PropVariant) -> HRESULT;
}

pub const CLSCTX_ALL: u32 = 0x17;

/// PROPVARIANT (24 Byte unter x64). Für Text (VT_LPWSTR = 31) steht der Zeiger bei Offset 8.
#[repr(C)]
pub struct PropVariant {
    pub vt: u16,
    pub r1: u16,
    pub r2: u16,
    pub r3: u16,
    pub data: [usize; 2],
}

impl PropVariant {
    pub fn empty() -> Self {
        PropVariant { vt: 0, r1: 0, r2: 0, r3: 0, data: [0; 2] }
    }
}

/// COM in diesem Thread starten. Mehrfach aufrufen ist erlaubt.
pub fn init() {
    unsafe {
        let _ = CoInitializeEx(std::ptr::null_mut(), 0x0); // COINIT_MULTITHREADED
    }
}

/// Besitz eines COM-Zeigers; gibt ihn beim Fallenlassen frei.
pub struct Com(pub *mut c_void);

impl Com {
    pub fn create(clsid: &GUID, iid: &GUID) -> Result<Com, String> {
        init();
        let mut p: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { CoCreateInstance(clsid, std::ptr::null_mut(), CLSCTX_ALL, iid, &mut p) };
        check(hr, "CoCreateInstance")?;
        Ok(Com(p))
    }

    /// Funktionszeiger an Stelle `idx` der vtable.
    ///
    /// # Safety
    /// `F` muss genau die Signatur dieser Methode haben.
    pub unsafe fn method<F: Copy>(&self, idx: usize) -> F {
        let vtbl = *(self.0 as *const *const usize);
        let f = *vtbl.add(idx);
        std::mem::transmute_copy::<usize, F>(&f)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
                release(self.0);
            }
        }
    }
}

pub fn check(hr: HRESULT, what: &str) -> Result<(), String> {
    if hr < 0 {
        Err(format!("{what} fehlgeschlagen (0x{:08X})", hr as u32))
    } else {
        Ok(())
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Nullterminierten UTF-16-Text lesen.
///
/// # Safety
/// `p` muss null oder ein gültiger, nullterminierter Text sein.
pub unsafe fn from_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}
