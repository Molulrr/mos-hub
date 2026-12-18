//! Windows-Audio: Geräte auflisten, Standardgerät setzen, Mikrofon stumm schalten und Pegel setzen.
//!
//! Läuft über die Core-Audio-Schnittstellen (MMDevice, IAudioEndpointVolume). Das Standardgerät setzt
//! Windows nur über die nicht dokumentierte Schnittstelle IPolicyConfig; die nutzen auch EarTrumpet
//! und SoundSwitch seit Windows 7 unverändert.

/// Ein Audiogerät, wie Windows es in den Sound-Einstellungen zeigt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Render,
    Capture,
}

/// Modellname aus dem Windows-Namen: "Mikrofon (FIFINE K669)" -> "FIFINE K669".
/// Windows setzt bei doppelten Namen "2- " davor, das fällt weg.
pub fn model_name(friendly: &str) -> &str {
    let inner = match (friendly.find('('), friendly.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => friendly[a + 1..b].trim(),
        _ => friendly.trim(),
    };
    match inner.split_once("- ") {
        Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => inner,
    }
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
mod stub {
    use super::*;
    pub fn list(_flow: Flow) -> Result<Vec<Endpoint>, String> {
        Ok(Vec::new())
    }
    pub fn set_default(_id: &str) -> Result<(), String> {
        Err("nur unter Windows".into())
    }
    pub fn mute(_id: &str) -> Result<bool, String> {
        Err("nur unter Windows".into())
    }
    pub fn set_mute(_id: &str, _on: bool) -> Result<(), String> {
        Err("nur unter Windows".into())
    }
    pub fn volume(_id: &str) -> Result<f32, String> {
        Err("nur unter Windows".into())
    }
    pub fn set_volume(_id: &str, _v: f32) -> Result<(), String> {
        Err("nur unter Windows".into())
    }
}
#[cfg(not(windows))]
pub use stub::*;

#[cfg(windows)]
mod imp {
    use super::{Endpoint, Flow};
    use crate::com::{check, from_wide, guid, wide, Com, CoTaskMemFree, PropVariant, PropVariantClear, CLSCTX_ALL, GUID, HRESULT};
    use std::ffi::c_void;

    const CLSID_ENUMERATOR: GUID = guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    const IID_ENUMERATOR: GUID = guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
    const IID_ENDPOINT_VOLUME: GUID = guid(0x5CDF2C82, 0x841E, 0x4546, [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A]);
    const CLSID_POLICY_CONFIG: GUID = guid(0x870AF99C, 0x171D, 0x4F9E, [0xAF, 0x0D, 0xE6, 0x3D, 0xF4, 0x0C, 0x2B, 0xC9]);
    const IID_POLICY_CONFIG: GUID = guid(0xF8679F50, 0x850A, 0x41CF, [0x9C, 0x72, 0x43, 0x0F, 0x29, 0x02, 0x90, 0xC8]);

    #[repr(C)]
    struct PropertyKey {
        fmtid: GUID,
        pid: u32,
    }
    const PKEY_FRIENDLY_NAME: PropertyKey =
        PropertyKey { fmtid: guid(0xA45C254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]), pid: 14 };

    const DEVICE_STATE_ACTIVE: u32 = 1;
    const VT_LPWSTR: u16 = 31;

    type FnEnumEndpoints = unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> HRESULT;
    type FnGetDefault = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT;
    type FnGetDevice = unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT;
    type FnGetCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
    type FnItem = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
    type FnActivate = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT;
    type FnOpenStore = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
    type FnGetId = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT;
    type FnGetValue = unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> HRESULT;
    type FnSetScalar = unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT;
    type FnGetScalar = unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT;
    type FnSetMute = unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> HRESULT;
    type FnGetMute = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
    type FnSetDefaultEndpoint = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT;

    fn flow_code(f: Flow) -> i32 {
        match f {
            Flow::Render => 0,
            Flow::Capture => 1,
        }
    }

    fn enumerator() -> Result<Com, String> {
        Com::create(&CLSID_ENUMERATOR, &IID_ENUMERATOR)
    }

    fn device_id(dev: &Com) -> Result<String, String> {
        unsafe {
            let get_id: FnGetId = dev.method(5);
            let mut p: *mut u16 = std::ptr::null_mut();
            check(get_id(dev.0, &mut p), "GetId")?;
            let s = from_wide(p);
            CoTaskMemFree(p as *mut c_void);
            Ok(s)
        }
    }

    fn friendly_name(dev: &Com) -> String {
        unsafe {
            let open: FnOpenStore = dev.method(4);
            let mut store: *mut c_void = std::ptr::null_mut();
            if open(dev.0, 0, &mut store) < 0 {
                return String::new();
            }
            let store = Com(store);
            let get: FnGetValue = store.method(5);
            let mut pv = PropVariant::empty();
            let mut name = String::new();
            if get(store.0, &PKEY_FRIENDLY_NAME, &mut pv) >= 0 && pv.vt == VT_LPWSTR {
                name = from_wide(pv.data[0] as *const u16);
            }
            PropVariantClear(&mut pv);
            name
        }
    }

    fn default_id(en: &Com, flow: Flow) -> Option<String> {
        unsafe {
            let get: FnGetDefault = en.method(4);
            let mut p: *mut c_void = std::ptr::null_mut();
            if get(en.0, flow_code(flow), 0, &mut p) < 0 {
                return None;
            }
            device_id(&Com(p)).ok()
        }
    }

    /// Alle aktiven Geräte einer Richtung.
    pub fn list(flow: Flow) -> Result<Vec<Endpoint>, String> {
        let en = enumerator()?;
        let def = default_id(&en, flow);
        let mut out = Vec::new();
        unsafe {
            let enum_fn: FnEnumEndpoints = en.method(3);
            let mut coll: *mut c_void = std::ptr::null_mut();
            check(enum_fn(en.0, flow_code(flow), DEVICE_STATE_ACTIVE, &mut coll), "EnumAudioEndpoints")?;
            let coll = Com(coll);
            let count_fn: FnGetCount = coll.method(3);
            let item_fn: FnItem = coll.method(4);
            let mut n = 0u32;
            check(count_fn(coll.0, &mut n), "GetCount")?;
            for i in 0..n {
                let mut d: *mut c_void = std::ptr::null_mut();
                if item_fn(coll.0, i, &mut d) < 0 {
                    continue;
                }
                let dev = Com(d);
                let Ok(id) = device_id(&dev) else { continue };
                let name = friendly_name(&dev);
                out.push(Endpoint { is_default: def.as_deref() == Some(id.as_str()), id, name });
            }
        }
        Ok(out)
    }

    fn endpoint_volume(id: &str) -> Result<Com, String> {
        let en = enumerator()?;
        unsafe {
            let get_dev: FnGetDevice = en.method(5);
            let w = wide(id);
            let mut d: *mut c_void = std::ptr::null_mut();
            check(get_dev(en.0, w.as_ptr(), &mut d), "GetDevice")?;
            let dev = Com(d);
            let activate: FnActivate = dev.method(3);
            let mut v: *mut c_void = std::ptr::null_mut();
            check(activate(dev.0, &IID_ENDPOINT_VOLUME, CLSCTX_ALL, std::ptr::null_mut(), &mut v), "Activate")?;
            Ok(Com(v))
        }
    }

    pub fn mute(id: &str) -> Result<bool, String> {
        let v = endpoint_volume(id)?;
        unsafe {
            let get: FnGetMute = v.method(15);
            let mut m = 0i32;
            check(get(v.0, &mut m), "GetMute")?;
            Ok(m != 0)
        }
    }

    pub fn set_mute(id: &str, on: bool) -> Result<(), String> {
        let v = endpoint_volume(id)?;
        unsafe {
            let set: FnSetMute = v.method(14);
            check(set(v.0, on as i32, std::ptr::null()), "SetMute")
        }
    }

    /// Pegel 0.0 bis 1.0.
    pub fn volume(id: &str) -> Result<f32, String> {
        let v = endpoint_volume(id)?;
        unsafe {
            let get: FnGetScalar = v.method(9);
            let mut x = 0f32;
            check(get(v.0, &mut x), "GetMasterVolumeLevelScalar")?;
            Ok(x)
        }
    }

    pub fn set_volume(id: &str, x: f32) -> Result<(), String> {
        let v = endpoint_volume(id)?;
        unsafe {
            let set: FnSetScalar = v.method(7);
            check(set(v.0, x.clamp(0.0, 1.0), std::ptr::null()), "SetMasterVolumeLevelScalar")
        }
    }

    /// Gerät als Standard für alle drei Rollen setzen (Konsole, Multimedia, Kommunikation).
    pub fn set_default(id: &str) -> Result<(), String> {
        let pc = Com::create(&CLSID_POLICY_CONFIG, &IID_POLICY_CONFIG)?;
        let w = wide(id);
        unsafe {
            let set: FnSetDefaultEndpoint = pc.method(13);
            for role in 0..3 {
                check(set(pc.0, w.as_ptr(), role), "SetDefaultEndpoint")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model() {
        assert_eq!(model_name("Mikrofon (FIFINE K669)"), "FIFINE K669");
        assert_eq!(model_name("Lautsprecher (2- ASTRO A50 Game)"), "ASTRO A50 Game");
        assert_eq!(model_name("Headset"), "Headset");
    }
}
