//! Inicio con Windows mediante HKCU\Software\Microsoft\Windows\CurrentVersion\Run (sin admin).

use crate::win::wide;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Navi";

pub fn is_enabled() -> bool {
    let (k, n) = (wide(RUN), wide(NAME));
    let mut size = 0u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, core::ptr::null_mut(), core::ptr::null_mut(), &mut size) == 0
    }
}

pub fn set(enabled: bool) -> bool {
    let (k, n) = (wide(RUN), wide(NAME));
    unsafe {
        if enabled {
            let Ok(exe) = std::env::current_exe() else { return false };
            let v = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) == 0
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) == 0
        }
    }
}
