//! Inicio con Windows mediante HKCU\Software\Microsoft\Windows\CurrentVersion\Run (sin admin).
//! Se ejecuta desde una copia fija en %LOCALAPPDATA%\Navi\navi.exe, para que recompilar,
//! limpiar el build o mover el proyecto no rompa el arranque. Ese valor de Run es lo que
//! Windows muestra en Configuración › Aplicaciones › Inicio.

use crate::win::wide;
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Navi";

pub fn installed_exe() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Navi").join("navi.exe")
}

/// Valor actual de Run\Navi (o None si no existe).
fn run_value() -> Option<String> {
    let (k, n) = (wide(RUN), wide(NAME));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, core::ptr::null_mut(), buf.as_mut_ptr() as _, &mut size)
    };
    if r != 0 {
        return None;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn quoted(p: &std::path::Path) -> String {
    format!("\"{}\"", p.display())
}

pub fn is_enabled() -> bool {
    run_value().is_some()
}

/// Copia el exe actual a la carpeta fija si es distinto del que ya está ahí.
fn copy_self() -> std::io::Result<()> {
    let me = std::env::current_exe()?;
    let dst = installed_exe();
    if same_file(&me, &dst) {
        return Ok(());
    }
    let mine = std::fs::read(&me)?;
    if std::fs::read(&dst).is_ok_and(|d| d == mine) {
        return Ok(());
    }
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Escribir aparte y renombrar: si algo falla, no queda un exe a medias.
    let tmp = dst.with_extension("exe.new");
    std::fs::write(&tmp, &mine)?;
    std::fs::rename(&tmp, &dst)
}

fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Activa o desactiva el arranque con Windows. Devuelve si quedó como se pidió.
pub fn set(enabled: bool) -> bool {
    let (k, n) = (wide(RUN), wide(NAME));
    unsafe {
        if enabled {
            if copy_self().is_err() {
                return false;
            }
            let v = wide(&quoted(&installed_exe()));
            RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) == 0
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) == 0 || !is_enabled()
        }
    }
}

/// Al arrancar: si el inicio con Windows está activo, mantiene la copia fija al día
/// (p. ej. tras recompilar) y migra entradas viejas que apuntaban a otra ruta.
pub fn refresh() {
    let Some(v) = run_value() else { return };
    let copy_ok = copy_self().is_ok();
    if copy_ok && v != quoted(&installed_exe()) {
        set(true);
    }
}
