//! Ícono de bandeja con Shell_NotifyIconW. Navi no usa notificaciones de Windows:
//! todo lo que tiene que decir lo dice el hada en su globo.

use crate::win::{fill, make_icon, wide, Tint};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, WM_APP};

pub const WM_TRAY: u32 = WM_APP + 1;
const ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icons: Vec<(Tint, HICON)>,
    tint: Tint,
    tip: String,
}

impl Tray {
    pub fn new(hwnd: HWND, active: (u8, u8, u8)) -> Self {
        let tints = [Tint::Active, Tint::Alarm, Tint::Paused, Tint::Quiet, Tint::Break];
        let size = icon_size();
        let icons = tints.iter().map(|&t| (t, make_icon(t.rgb_with(active), size))).collect();
        let t = Tray { hwnd, icons, tint: Tint::Active, tip: "Navi".into() };
        t.add();
        t
    }

    fn icon(&self, t: Tint) -> HICON {
        self.icons.iter().find(|(k, _)| *k == t).map(|(_, h)| *h).unwrap_or(core::ptr::null_mut())
    }

    fn base(&self) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
        d.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.hwnd;
        d.uID = ID;
        d
    }

    /// Agrega el ícono (también tras reiniciarse el Explorador: mensaje TaskbarCreated).
    pub fn add(&self) {
        let mut d = self.base();
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = self.icon(self.tint);
        fill(&mut d.szTip, &self.tip);
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &d);
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
    }

    /// Actualiza ícono y tooltip solo si cambiaron.
    pub fn update(&mut self, tint: Tint, tip: &str) {
        if tint == self.tint && tip == self.tip {
            return;
        }
        self.tint = tint;
        self.tip = tip.to_string();
        let mut d = self.base();
        d.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        d.hIcon = self.icon(tint);
        fill(&mut d.szTip, tip);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }

    /// Reemplaza el ícono activo con el color del hada elegida.
    pub fn set_color(&mut self, active: (u8, u8, u8)) {
        if let Some(i) = self.icons.iter().position(|(t, _)| *t == Tint::Active) {
            let old = core::mem::replace(&mut self.icons[i].1, make_icon(active, icon_size()));
            unsafe { DestroyIcon(old) };
        }
        // Si el ícono visible es el activo, hay que volver a entregarlo a la bandeja.
        if self.tint == Tint::Active {
            let mut d = self.base();
            d.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            d.hIcon = self.icon(Tint::Active);
            fill(&mut d.szTip, &self.tip);
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }
    }

}

impl Drop for Tray {
    fn drop(&mut self) {
        let d = self.base();
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &d);
            for (_, h) in &self.icons {
                DestroyIcon(*h);
            }
        }
    }
}

fn icon_size() -> i32 {
    // Ícono pequeño del sistema según DPI (16 px a 96 DPI).
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() } as i32;
    (16 * dpi / 96).max(16)
}

/// Abre un archivo/carpeta con la app asociada.
pub fn open(path: &std::path::Path) {
    let p = wide(&path.to_string_lossy());
    let verb = wide("open");
    unsafe {
        ShellExecuteW(core::ptr::null_mut(), verb.as_ptr(), p.as_ptr(), core::ptr::null(), core::ptr::null(), 1);
    }
}
