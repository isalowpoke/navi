//! Utilidades Win32 compartidas: cadenas anchas, íconos generados por código y parseo de atajos.

use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Copia `s` en un buffer fijo terminado en nul (truncando si hace falta).
pub fn fill<const N: usize>(dst: &mut [u16; N], s: &str) {
    let mut i = 0;
    for u in s.encode_utf16() {
        if i + 1 >= N {
            break;
        }
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

/// Color de cada estado (también se usa para el hada del overlay).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tint {
    Active,
    Alarm,
    Paused,
    Quiet,
    Break,
}

impl Tint {
    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Tint::Active => (110, 200, 255),
            Tint::Alarm => (255, 176, 70),
            Tint::Paused => (150, 156, 166),
            Tint::Quiet => (180, 150, 230),
            Tint::Break => (120, 210, 140),
        }
    }

    /// El color del hada si está activa; si no, el propio del estado.
    pub fn rgb_with(self, active: (u8, u8, u8)) -> (u8, u8, u8) {
        match self {
            Tint::Active => active,
            _ => self.rgb(),
        }
    }
}

/// Dibuja un hada (núcleo brillante + halo + alitas) en un ícono ARGB de `size` px.
pub fn make_icon(rgb: (u8, u8, u8), size: i32) -> HICON {
    let (cr, cg, cb) = rgb;
    unsafe {
        let mut bi: BITMAPINFO = core::mem::zeroed();
        bi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = size;
        bi.bmiHeader.biHeight = -size; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let hdc = GetDC(core::ptr::null_mut());
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let color = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, core::ptr::null_mut(), 0);
        ReleaseDC(core::ptr::null_mut(), hdc);
        if color.is_null() || bits.is_null() {
            return core::ptr::null_mut();
        }
        let px = core::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        let s = size as f32 / 32.0;
        let (cx, cy) = (16.0 * s, 17.0 * s);
        for y in 0..size {
            for x in 0..size {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() / s;
                // Alitas: dos elipses arriba a los lados.
                let wing = |wx: f32| {
                    let ex = (fx - wx * s) / (6.0 * s);
                    let ey = (fy - 10.0 * s) / (4.2 * s);
                    ex * ex + ey * ey <= 1.0
                };
                let (r, g, b, a) = if d <= 5.5 {
                    let k = (d / 5.5) * 0.65;
                    let l = |c: u8| (255.0 + (c as f32 - 255.0) * k) as u8;
                    (l(cr), l(cg), l(cb), 255u8)
                } else {
                    let glow = if d <= 15.0 { (1.0 - (d - 5.5) / 9.5).powi(2) * 235.0 } else { 0.0 };
                    let w = if wing(8.5) || wing(23.5) { 175.0 } else { 0.0 };
                    if w > glow {
                        (235, 245, 255, w as u8)
                    } else {
                        (cr, cg, cb, glow as u8)
                    }
                };
                px[(y * size + x) as usize] =
                    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
            }
        }
        let mask = CreateBitmap(size, size, 1, 1, core::ptr::null());
        let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

/// "Ctrl+Alt" → modificadores de RegisterHotKey (siempre con MOD_NOREPEAT).
pub fn parse_mods(s: &str) -> Option<u32> {
    let mut m = MOD_NOREPEAT;
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        m |= match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "win" => MOD_WIN,
            _ => return None,
        };
    }
    Some(m)
}

/// "N", "1", "Enter", "Esc", "F5"... → virtual key.
pub fn parse_key(s: &str) -> Option<u32> {
    let k = s.trim();
    let lower = k.to_ascii_lowercase();
    let vk = match lower.as_str() {
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "space" | "espacio" => 0x20,
        "tab" => 0x09,
        "backspace" => 0x08,
        "left" | "izquierda" => 0x25,
        "up" | "arriba" => 0x26,
        "right" | "derecha" => 0x27,
        "down" | "abajo" => 0x28,
        _ => {
            let b = k.as_bytes();
            if b.len() == 1 && b[0].is_ascii_alphanumeric() {
                b[0].to_ascii_uppercase() as u32
            } else if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                if (1..=24).contains(&n) {
                    0x70 + n - 1
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

/// "Ctrl+Alt+N" → (modificadores, vk).
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mods, key) = s.rsplit_once('+')?;
    Some((parse_mods(mods)?, parse_key(key)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Alt+N"), Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'N' as u32)));
        assert_eq!(parse_key("enter"), Some(0x0D));
        assert_eq!(parse_key("F12"), Some(0x7B));
        assert_eq!(parse_key("1"), Some(b'1' as u32));
        assert_eq!(parse_key("Left"), Some(0x25));
        assert_eq!(parse_key("down"), Some(0x28));        assert_eq!(parse_mods("Ctrl+Hyper"), None);
    }
}
