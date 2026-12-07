//! Audio que silencia a Navi, decidido según QUÉ app suena:
//! - Apps de música (lista configurable) → NO silencian: puedes trabajar con música y Navi te sigue cuidando.
//! - Navegadores → silencian solo si alguna ventana del navegador muestra un sitio de video
//!   (YouTube, Netflix...) y no uno de música (YouTube Music, Spotify web...).
//! - Cualquier otra app (VLC, juegos, llamadas...) → silencia.
//! - Los sonidos del sistema y la propia campanita de Navi se ignoran.
//!
//! COM a mano (vtables) para no depender del crate `windows`.

use core::ffi::c_void;
use core::ptr::null_mut;
use std::collections::HashMap;
use windows_sys::core::{GUID, HRESULT, BOOL};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

// ───────────── Clasificación (lógica pura) ─────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No silencia (música, sistema, Navi).
    Ignore,
    /// Navegador: depende de los títulos de sus ventanas.
    Browser,
    /// Silencia (reproductores de video, juegos, llamadas...).
    Quiet,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub music_apps: Vec<String>,
    pub browser_apps: Vec<String>,
    pub video_words: Vec<String>,
    pub music_words: Vec<String>,
}

/// "a.exe, B.exe" → ["a.exe", "b.exe"]
pub fn list(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect()
}

impl Rules {
    pub fn kind_of(&self, exe: &str) -> Kind {
        let exe = exe.to_lowercase();
        if self.music_apps.contains(&exe) {
            Kind::Ignore
        } else if self.browser_apps.contains(&exe) {
            Kind::Browser
        } else {
            Kind::Quiet
        }
    }

    /// ¿Este título de ventana del navegador es un video (y no música)?
    pub fn title_is_video(&self, title: &str) -> bool {
        let t = title.to_lowercase();
        if self.music_words.iter().any(|w| t.contains(w.as_str())) {
            return false;
        }
        self.video_words.iter().any(|w| t.contains(w.as_str()))
    }
}

// ───────────── Sesiones de audio ─────────────

const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IID_IAUDIO_METER_INFORMATION: GUID = GUID::from_u128(0xC02216F6_8C67_4B5B_9D00_D008E73E0064);
const IID_IAUDIO_SESSION_MANAGER2: GUID = GUID::from_u128(0x77AA99A0_1BD6_484F_8BC7_2C654C9A9B6F);
const IID_IAUDIO_SESSION_CONTROL2: GUID = GUID::from_u128(0xBFB7FF88_7239_4FC9_8FA2_07C950BE9C6D);
const E_RENDER: i32 = 0;
const E_MULTIMEDIA: i32 = 1;

type Fn0 = unsafe extern "system" fn(*mut c_void) -> HRESULT;

/// Llama al método `idx` de la vtable de `obj`.
pub(crate) unsafe fn method<F: Copy>(obj: *mut c_void, idx: usize) -> F {
    let vtbl = *(obj as *const *const usize);
    core::mem::transmute_copy(&*vtbl.add(idx))
}

pub(crate) unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = method(obj, 2);
        f(obj);
    }
}

unsafe fn query(obj: *mut c_void, iid: &GUID) -> *mut c_void {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT = method(obj, 0);
    let mut out = null_mut();
    if f(obj, iid, &mut out) < 0 {
        null_mut()
    } else {
        out
    }
}

unsafe fn peak_of(meter: *mut c_void) -> Option<f32> {
    let f: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT = method(meter, 3);
    let mut v = 0.0;
    (f(meter, &mut v) >= 0).then_some(v)
}

/// Medidor del dispositivo de salida por defecto + administrador de sesiones.
pub struct Endpoint {
    meter: *mut c_void,
    sessions: *mut c_void,
}

impl Endpoint {
    /// Requiere COM inicializado en el hilo (lo hace main).
    pub fn new() -> Option<Self> {
        unsafe {
            let mut en = null_mut();
            if CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut en) < 0 {
                return None;
            }
            let get_default: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT = method(en, 4);
            let mut dev = null_mut();
            let hr = get_default(en, E_RENDER, E_MULTIMEDIA, &mut dev);
            release(en);
            if hr < 0 || dev.is_null() {
                return None;
            }
            let activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> HRESULT = method(dev, 3);
            let mut meter = null_mut();
            let mut sessions = null_mut();
            activate(dev, &IID_IAUDIO_METER_INFORMATION, CLSCTX_ALL, core::ptr::null(), &mut meter);
            activate(dev, &IID_IAUDIO_SESSION_MANAGER2, CLSCTX_ALL, core::ptr::null(), &mut sessions);
            release(dev);
            if meter.is_null() {
                release(sessions);
                return None;
            }
            Some(Endpoint { meter, sessions })
        }
    }

    pub fn peak(&self) -> Option<f32> {
        unsafe { peak_of(self.meter) }
    }

    /// (pid, pico) de cada sesión que está sonando por encima de `thr`, sin sonidos del sistema.
    pub fn audible_sessions(&self, thr: f32) -> Option<Vec<u32>> {
        if self.sessions.is_null() {
            return None;
        }
        let mut out = Vec::new();
        unsafe {
            let get_enum: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT = method(self.sessions, 5);
            let mut en = null_mut();
            if get_enum(self.sessions, &mut en) < 0 || en.is_null() {
                return None;
            }
            let count_fn: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT = method(en, 3);
            let get_fn: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT = method(en, 4);
            let mut n = 0;
            count_fn(en, &mut n);
            for i in 0..n {
                let mut ctl = null_mut();
                if get_fn(en, i, &mut ctl) < 0 || ctl.is_null() {
                    continue;
                }
                let meter = query(ctl, &IID_IAUDIO_METER_INFORMATION);
                let loud = !meter.is_null() && peak_of(meter).unwrap_or(0.0) > thr;
                release(meter);
                if loud {
                    let ctl2 = query(ctl, &IID_IAUDIO_SESSION_CONTROL2);
                    if !ctl2.is_null() {
                        let is_system: Fn0 = method(ctl2, 15); // S_OK (0) = sonidos del sistema
                        let get_pid: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT = method(ctl2, 14);
                        let mut pid = 0;
                        if is_system(ctl2) != 0 && get_pid(ctl2, &mut pid) >= 0 && pid != 0 {
                            out.push(pid);
                        }
                        release(ctl2);
                    }
                }
                release(ctl);
            }
            release(en);
        }
        Some(out)
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        unsafe {
            release(self.meter);
            release(self.sessions);
        }
    }
}

// ───────────── Procesos y ventanas ─────────────

/// Nombre del ejecutable de un proceso, en minúsculas ("chrome.exe").
pub fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(|s| s.to_lowercase())
    }
}

/// Caché pid → exe (los pids casi no cambian; se purga cada tanto).
#[derive(Default)]
pub struct ExeCache {
    map: HashMap<u32, Option<String>>,
    purge_at: u64,
}

impl ExeCache {
    pub fn get(&mut self, pid: u32, now: u64) -> Option<String> {
        if now >= self.purge_at {
            self.map.clear();
            self.purge_at = now + 60_000;
        }
        self.map.entry(pid).or_insert_with(|| exe_name(pid)).clone()
    }
}

/// Títulos de las ventanas visibles cuyo proceso es uno de `exes`.
pub fn window_titles_of(exes: &[String], cache: &mut ExeCache, now: u64) -> Vec<String> {
    struct Ctx<'a> {
        exes: &'a [String],
        cache: &'a mut ExeCache,
        now: u64,
        out: Vec<String>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp as *mut Ctx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if let Some(exe) = ctx.cache.get(pid, ctx.now) {
            if ctx.exes.contains(&exe) {
                ctx.out.push(String::from_utf16_lossy(&buf[..n as usize]));
            }
        }
        1
    }
    let mut ctx = Ctx { exes, cache, now, out: Vec::new() };
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx as LPARAM) };
    ctx.out
}

pub fn own_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules {
            music_apps: list("spotify.exe, foobar2000.exe"),
            browser_apps: list("chrome.exe, msedge.exe"),
            video_words: list("YouTube, Netflix, Twitch"),
            music_words: list("YouTube Music, Spotify, SoundCloud"),
        }
    }

    #[test]
    fn classifies_apps() {
        let r = rules();
        assert_eq!(r.kind_of("Spotify.exe"), Kind::Ignore);
        assert_eq!(r.kind_of("chrome.exe"), Kind::Browser);
        assert_eq!(r.kind_of("vlc.exe"), Kind::Quiet);
    }

    #[test]
    fn browser_titles() {
        let r = rules();
        assert!(r.title_is_video("Cómo hacer pan - YouTube - Google Chrome"));
        assert!(!r.title_is_video("Lofi beats - YouTube Music - Google Chrome"));
        assert!(!r.title_is_video("Spotify – Web Player"));
        assert!(!r.title_is_video("Documentación de Rust - Google Chrome"));
        assert!(r.title_is_video("Netflix"));
    }
}
