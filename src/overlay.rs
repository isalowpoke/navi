//! Overlay flotante: el hada con un globo de diálogo, con transparencia real por píxel
//! (UpdateLayeredWindow). No es una tarjeta: las zonas transparentes dejan pasar el mouse.
//! - Siempre encima y sin robar el foco (WS_EX_NOACTIVATE + MA_NOACTIVATE).
//! - Se dibuja con un rasterizador propio (formas con antialiasing) + texto GDI usado como máscara.
//! - Capa estática (globo, textos, botones) cacheada; por cuadro solo se redibuja el hada.
//! - Clics → PostMessage(`WM_OVERLAY`) a la ventana principal, para evitar reentradas.

use crate::config::Position;
use crate::fairy::{Fairy, Style};
use crate::signals::now_ms;
use crate::sprite::Sprite;
use crate::win::{wide, Tint};
use core::ptr::null_mut;
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_OVERLAY: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// wParam de WM_OVERLAY.
pub const OV_ANSWER: usize = 1;
pub const OV_DISMISS: usize = 2;
/// Clic en ⋯: abrir la configuración.
pub const OV_SETTINGS: usize = 3;

const ANIM_TIMER: usize = 1;
const FRAME_MS: u32 = 40;
const FADE_IN_MS: f32 = 260.0;
const FADE_OUT_MS: f32 = 180.0;

// Medidas lógicas (a 96 DPI).
const W: i32 = 540;
const H: i32 = 176;
const FAIRY_X: f32 = 62.0;
const FAIRY_Y: f32 = 78.0;
const BUBBLE: (f32, f32, f32, f32) = (132.0, 16.0, W as f32 - 14.0, H as f32 - 14.0);
/// Borde inferior del globo en modo aviso (sin botones): más bajo.
const NOTICE_BOTTOM: f32 = 124.0;

type Rgb = (u8, u8, u8);
const BUBBLE_BG: Rgb = (20, 23, 34);
const WHITE: Rgb = (240, 244, 252);
const MUTED: Rgb = (150, 158, 178);
const MUTED_LIGHT: Rgb = (200, 206, 220);

// ───────────── Lienzo con alfa premultiplicado ─────────────

struct Canvas<'a> {
    w: i32,
    h: i32,
    px: &'a mut [u32],
}

#[inline]
fn cov(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

impl Canvas<'_> {
    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let a = a.min(1.0);
        let i = (y * self.w + x) as usize;
        let d = self.px[i];
        let inv = 1.0 - a;
        let ch = |shift: u32, s: u8| -> u32 {
            let dv = ((d >> shift) & 0xFF) as f32;
            ((s as f32 * a + dv * inv).round() as u32).min(255) << shift
        };
        let da = ((d >> 24) & 0xFF) as f32;
        let na = ((255.0 * a + da * inv).round() as u32).min(255);
        self.px[i] = na << 24 | ch(16, c.0) | ch(8, c.1) | ch(0, c.2);
    }

    fn bbox(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> (i32, i32, i32, i32) {
        (
            (x0.floor() as i32 - 1).max(0),
            (y0.floor() as i32 - 1).max(0),
            (x1.ceil() as i32 + 1).min(self.w),
            (y1.ceil() as i32 + 1).min(self.h),
        )
    }

    fn round_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c: Rgb, a: f32) {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hw, hh) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        let (bx0, by0, bx1, by1) = self.bbox(x0, y0, x1, y1);
        for y in by0..by1 {
            for x in bx0..bx1 {
                let qx = ((x as f32 + 0.5 - cx).abs() - hw).max(0.0);
                let qy = ((y as f32 + 0.5 - cy).abs() - hh).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - r;
                self.blend(x, y, c, a * cov(d));
            }
        }
    }

    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgb, a: f32) {
        let (bx0, by0, bx1, by1) = self.bbox(cx - rx, cy - ry, cx + rx, cy + ry);
        let m = rx.min(ry);
        for y in by0..by1 {
            for x in bx0..bx1 {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                let d = ((dx * dx + dy * dy).sqrt() - 1.0) * m;
                self.blend(x, y, c, a * cov(d));
            }
        }
    }

    /// Halo radial suave.
    fn glow(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        let (bx0, by0, bx1, by1) = self.bbox(cx - r, cy - r, cx + r, cy + r);
        for y in by0..by1 {
            for x in bx0..bx1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                if d < 1.0 {
                    self.blend(x, y, c, a * (1.0 - d).powi(2));
                }
            }
        }
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    (l(a.0, b.0), l(a.1, b.1), l(a.2, b.2))
}

// ───────────── Estado ─────────────

struct Ov {
    hwnd: HWND,
    main: HWND,
    sc: f32,
    w: i32,
    h: i32,
    // Superficie que se entrega a UpdateLayeredWindow.
    dc: HDC,
    bits: *mut u32,
    // Máscara para el texto GDI.
    mask_dc: HDC,
    mask_bits: *mut u32,
    base: Vec<u32>,
    dirty: bool,

    title: String,
    body: String,
    hint: String,
    options: Vec<String>,
    selected: Option<usize>,
    hover: Option<usize>,
    close_hover: bool,
    menu_hover: bool,
    tracking: bool,
    tint: Tint,
    style: Style,
    fairy: Fairy,
    sprite: Option<Sprite>,
    fps: f32,

    pos: POINT,
    shown_at: u64,
    guard_ms: u64,
    visible: bool,
    hiding_at: Option<u64>,
    phase: f32,
    /// El usuario "entró" al globo con mod+flecha: el hada tiene el foco del teclado.
    engaged: bool,
    /// Ventana que tenía el foco antes de entrar, para devolvérselo al salir.
    prev_fg: HWND,

    f_title: HFONT,
    f_body: HFONT,
    f_btn: HFONT,
    f_hint: HFONT,
}

thread_local! {
    static OV: RefCell<Option<Ov>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Ov) -> R) -> Option<R> {
    OV.with(|o| o.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn font(h: i32, weight: i32) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(-h, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, (DEFAULT_PITCH | FF_SWISS) as u32, face.as_ptr())
    }
}

unsafe fn dib(w: i32, h: i32) -> (HDC, *mut u32) {
    let mut bi: BITMAPINFO = core::mem::zeroed();
    bi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    ReleaseDC(null_mut(), screen);
    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    SelectObject(dc, bmp as HGDIOBJ);
    (dc, bits as *mut u32)
}

fn s(v: f32, sc: f32) -> f32 {
    v * sc
}

pub fn create(hinst: HINSTANCE, main: HWND, sc: f32) {
    let class = wide("NaviOverlay");
    let (w, h) = ((W as f32 * sc).round() as i32, (H as f32 * sc).round() as i32);
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: class.as_ptr(),
            ..core::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("Navi").as_ptr(),
            WS_POPUP,
            0, 0, w, h,
            null_mut(), null_mut(), hinst, core::ptr::null(),
        );
        let (dc, bits) = dib(w, h);
        let (mask_dc, mask_bits) = dib(w, h);
        SetBkMode(mask_dc, TRANSPARENT as i32);
        SetTextColor(mask_dc, 0x00FF_FFFF);
        let ov = Ov {
            hwnd, main, sc, w, h, dc, bits, mask_dc, mask_bits,
            base: vec![0; (w * h) as usize],
            dirty: true,
            title: String::new(), body: String::new(), hint: String::new(),
            options: Vec::new(), selected: None, hover: None, close_hover: false, menu_hover: false, tracking: false,
            tint: Tint::Active,
            style: Fairy::Navi.style(),
            fairy: Fairy::Navi,
            sprite: None,
            fps: 0.0,
            pos: POINT { x: 0, y: 0 },
            shown_at: 0, guard_ms: 800, visible: false, hiding_at: None, phase: 0.0,
            engaged: false, prev_fg: null_mut(),
            f_title: font((19.0 * sc) as i32, FW_SEMIBOLD as i32),
            f_body: font((15.0 * sc) as i32, FW_NORMAL as i32),
            f_btn: font((14.0 * sc) as i32, FW_SEMIBOLD as i32),
            f_hint: font((12.0 * sc) as i32, FW_NORMAL as i32),
        };
        OV.with(|o| *o.borrow_mut() = Some(ov));
    }
}

pub struct Content<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub options: &'a [&'a str],
    pub hint: &'a str,
    pub tint: Tint,
    pub fairy: Fairy,
    pub guard_ms: u64,
    pub position: Position,
}

pub fn show(c: Content) {
    let start = with(|o| {
        o.title = c.title.to_string();
        o.body = c.body.to_string();
        o.hint = c.hint.to_string();
        o.options = c.options.iter().map(|t| t.to_string()).collect();
        o.tint = c.tint;
        o.fairy = c.fairy;
        let style = c.fairy.style();
        o.dirty |= o.style != style;
        o.style = style;
        o.guard_ms = c.guard_ms;
        o.dirty = true;
        o.hiding_at = None;
        // Si ya estaba visible (repetición de alarma, "¡ahí estás!") se conservan la guardia
        // y la selección hecha con el teclado.
        let fresh = !o.visible;
        if fresh {
            o.shown_at = now_ms();
            o.selected = None;
            o.hover = None;
            o.pos = position(c.position, o.w, o.h, o.sc);
        }
        if o.selected.is_some_and(|i| i >= o.options.len()) {
            o.selected = None;
        }
        o.visible = true;
        render_frame(o);
        (o.hwnd, fresh)
    });
    if let Some((hwnd, fresh)) = start {
        unsafe {
            if fresh {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetTimer(hwnd, ANIM_TIMER, FRAME_MS, None);
        }
    }
}

/// PNG de la hada propia (None = dibujo procedural) y sus cuadros por segundo.
pub fn set_sprite(sprite: Option<Sprite>, fps: f32) {
    with(|o| {
        o.sprite = sprite;
        o.fps = fps;
    });
}

/// Lado en píxeles del PNG de la hada, según el DPI de la ventana.
pub fn fairy_px() -> i32 {
    with(|o| (84.0 * o.sc).round() as i32).unwrap_or(84)
}

/// Oculta con un fundido corto (y devuelve el foco si estabas dentro del globo).
pub fn hide() {
    with(|o| {
        if o.visible && o.hiding_at.is_none() {
            o.hiding_at = Some(now_ms());
        }
        o.visible = false;
        o.selected = None;
    });
    disengage(true);
}

/// mod+flecha. Si aún no estás dentro: toma el foco del teclado y selecciona
/// (← la última opción, → o ↑↓ la primera). Si ya estás dentro: ← → mueven.
pub fn engage(dir: i32) -> bool {
    if !armed() {
        return false;
    }
    let Some((hwnd, newly)) = with(|o| {
        let n = o.options.len();
        if n == 0 {
            return None;
        }
        let newly = !o.engaged;
        if newly {
            o.engaged = true;
            if o.selected.is_none() {
                o.selected = Some(if dir < 0 { n - 1 } else { 0 });
            }
        } else {
            step(o, dir);
        }
        o.dirty = true;
        Some((o.hwnd, newly))
    })
    .flatten() else {
        return false;
    };
    if newly {
        unsafe {
            let prev = GetForegroundWindow();
            with(|o| o.prev_fg = prev);
            // Permitir que la ventana se active solo mientras estás dentro.
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE as isize));
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
    }
    true
}

fn step(o: &mut Ov, dir: i32) {
    let n = o.options.len() as i32;
    if n == 0 || dir == 0 {
        return;
    }
    let cur = o.selected.map(|i| i as i32).unwrap_or(if dir > 0 { -1 } else { n });
    o.selected = Some((cur + dir).clamp(0, n - 1) as usize);
    o.dirty = true;
}

/// Sale del globo. `restore`: devolver el foco a la ventana anterior.
fn disengage(restore: bool) {
    let Some((hwnd, prev, was)) = with(|o| {
        let was = o.engaged;
        o.engaged = false;
        o.dirty |= was;
        let prev = core::mem::replace(&mut o.prev_fg, null_mut());
        (o.hwnd, prev, was)
    }) else {
        return;
    };
    if !was {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE as isize);
        if restore && !prev.is_null() && IsWindow(prev) != 0 && GetForegroundWindow() == hwnd {
            SetForegroundWindow(prev);
        }
    }
}

pub fn is_visible() -> bool {
    with(|o| o.visible).unwrap_or(false)
}

/// ¿El globo visible tiene botones? (false = aviso)
pub fn has_options() -> bool {
    with(|o| o.visible && !o.options.is_empty()).unwrap_or(false)
}

/// ¿Ya pasó la guardia anti-impulso?
pub fn armed() -> bool {
    with(|o| o.visible && now_ms().saturating_sub(o.shown_at) >= o.guard_ms).unwrap_or(false)
}

fn position(p: Position, w: i32, h: i32, sc: f32) -> POINT {
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = core::mem::zeroed();
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as u32;
        let wa = if GetMonitorInfoW(mon, &mut mi) != 0 {
            mi.rcWork
        } else {
            let mut r: RECT = core::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as _, 0);
            r
        };
        let m = (10.0 * sc) as i32;
        let cx = wa.left + (wa.right - wa.left - w) / 2;
        let (x, y) = match p {
            Position::TopCenter => (cx, wa.top + m),
            Position::Center => (cx, wa.top + (wa.bottom - wa.top - h) / 2),
            Position::TopLeft => (wa.left + m, wa.top + m),
            Position::TopRight => (wa.right - w - m, wa.top + m),
            Position::BottomLeft => (wa.left + m, wa.bottom - h - m),
            Position::BottomRight => (wa.right - w - m, wa.bottom - h - m),
        };
        POINT { x, y }
    }
}

// ───────────── Layout ─────────────

fn button_rects(n: usize, sc: f32) -> Vec<(f32, f32, f32, f32)> {
    if n == 0 {
        return Vec::new();
    }
    let (x0, x1) = (BUBBLE.0 + 20.0, BUBBLE.2 - 20.0);
    let gap = 10.0;
    let bw = (x1 - x0 - gap * (n as f32 - 1.0)) / n as f32;
    (0..n)
        .map(|i| {
            let x = x0 + i as f32 * (bw + gap);
            (s(x, sc), s(96.0, sc), s(x + bw, sc), s(128.0, sc))
        })
        .collect()
}

fn close_rect(sc: f32) -> (f32, f32, f32, f32) {
    (s(BUBBLE.2 - 34.0, sc), s(BUBBLE.1 + 8.0, sc), s(BUBBLE.2 - 10.0, sc), s(BUBBLE.1 + 32.0, sc))
}

/// Botón ⋯ (configuración), a la izquierda de ✕.
fn menu_rect(sc: f32) -> (f32, f32, f32, f32) {
    (s(BUBBLE.2 - 62.0, sc), s(BUBBLE.1 + 8.0, sc), s(BUBBLE.2 - 38.0, sc), s(BUBBLE.1 + 32.0, sc))
}

/// Globo completo (en píxeles); más bajo si es un aviso sin botones.
fn bubble_rect(n_options: usize, sc: f32) -> (f32, f32, f32, f32) {
    let bottom = if n_options == 0 { NOTICE_BOTTOM } else { BUBBLE.3 };
    (s(BUBBLE.0, sc), s(BUBBLE.1, sc), s(BUBBLE.2, sc), s(bottom, sc))
}

fn inside(r: (f32, f32, f32, f32), x: i32, y: i32) -> bool {
    let (x, y) = (x as f32, y as f32);
    x >= r.0 && x < r.2 && y >= r.1 && y < r.3
}

// ───────────── Render ─────────────

/// Dibuja `text` con GDI en la máscara y lo mezcla en `px` con el color dado.
unsafe fn text(o: &Ov, px: &mut [u32], t: &str, r: (f32, f32, f32, f32), font: HFONT, c: Rgb, fmt: DRAW_TEXT_FORMAT) {
    let mut rc = RECT { left: r.0 as i32, top: r.1 as i32, right: r.2 as i32, bottom: r.3 as i32 };
    let (x0, y0) = (rc.left.max(0), rc.top.max(0));
    let (x1, y1) = (rc.right.min(o.w), rc.bottom.min(o.h));
    let mask = core::slice::from_raw_parts_mut(o.mask_bits, (o.w * o.h) as usize);
    for y in y0..y1 {
        mask[(y * o.w + x0) as usize..(y * o.w + x1) as usize].fill(0);
    }
    GdiFlush();
    let of = SelectObject(o.mask_dc, font as HGDIOBJ);
    let w = wide(t);
    DrawTextW(o.mask_dc, w.as_ptr(), -1, &mut rc, fmt | DT_NOPREFIX);
    SelectObject(o.mask_dc, of);
    GdiFlush();
    let mut cv = Canvas { w: o.w, h: o.h, px };
    for y in y0..y1 {
        for x in x0..x1 {
            let m = mask[(y * o.w + x) as usize];
            let g = ((m >> 8) & 0xFF) as f32 / 255.0;
            if g > 0.0 {
                cv.blend(x, y, c, g);
            }
        }
    }
}

/// Capa estática: globo, textos y botones.
unsafe fn render_base(o: &mut Ov) {
    let sc = o.sc;
    let mut base = core::mem::take(&mut o.base);
    base.fill(0);
    // Color del estado, desaturado para que el globo se vea tranquilo.
    let tint = mix(o.tint.rgb_with(o.style.color), (150, 160, 185), 0.35);
    {
        let mut cv = Canvas { w: o.w, h: o.h, px: &mut base };
        let (bx0, by0, bx1, by1) = bubble_rect(o.options.len(), sc);
        // Sombra suave + borde con el color del estado + fondo.
        cv.round_rect(bx0 - 2.0, by0, bx1 + 2.0, by1 + s(5.0, sc), s(22.0, sc), (0, 0, 0), 0.25);
        let (bw, ba) = if o.engaged { (2.0, 0.7) } else { (1.2, 0.35) };
        cv.round_rect(bx0 - bw, by0 - bw, bx1 + bw, by1 + bw, s(20.0, sc) + bw, tint, ba);
        cv.round_rect(bx0, by0, bx1, by1, s(20.0, sc), BUBBLE_BG, 0.94);
        // Burbujitas de "pensamiento" entre el hada y el globo.
        cv.ellipse(s(BUBBLE.0 - 14.0, sc), s(FAIRY_Y - 6.0, sc), s(5.0, sc), s(5.0, sc), BUBBLE_BG, 0.9);
        cv.ellipse(s(BUBBLE.0 - 26.0, sc), s(FAIRY_Y - 2.0, sc), s(3.0, sc), s(3.0, sc), BUBBLE_BG, 0.85);

        let cr = close_rect(sc);
        if o.close_hover {
            cv.round_rect(cr.0, cr.1, cr.2, cr.3, s(8.0, sc), WHITE, 0.12);
        }
        // ⋯ dibujado como tres puntitos (más nítido que un glifo).
        let mr = menu_rect(sc);
        if o.menu_hover {
            cv.round_rect(mr.0, mr.1, mr.2, mr.3, s(8.0, sc), WHITE, 0.12);
        }
        let (mx, my) = ((mr.0 + mr.2) / 2.0, (mr.1 + mr.3) / 2.0 + s(1.0, sc));
        let dot = if o.menu_hover { WHITE } else { MUTED };
        for k in [-1.0f32, 0.0, 1.0] {
            cv.ellipse(mx + k * s(5.5, sc), my, s(1.9, sc), s(1.9, sc), dot, 0.95);
        }
        for (i, r) in button_rects(o.options.len(), sc).iter().enumerate() {
            if o.selected == Some(i) {
                // Selección suave: contorno fino del color del estado + relleno translúcido.
                cv.round_rect(r.0 - 1.5, r.1 - 1.5, r.2 + 1.5, r.3 + 1.5, s(17.0, sc), tint, 0.75);
                cv.round_rect(r.0, r.1, r.2, r.3, s(16.0, sc), BUBBLE_BG, 1.0);
                cv.round_rect(r.0, r.1, r.2, r.3, s(16.0, sc), tint, 0.22);
            } else {
                let a = if o.hover == Some(i) { 0.16 } else { 0.08 };
                cv.round_rect(r.0, r.1, r.2, r.3, s(16.0, sc), WHITE, a);
            }
        }
    }
    let (tx, tr) = (BUBBLE.0 + 22.0, BUBBLE.2 - 68.0);
    text(o, &mut base, &o.title, (s(tx, sc), s(26.0, sc), s(tr, sc), s(52.0, sc)), o.f_title, WHITE, DT_SINGLELINE | DT_END_ELLIPSIS);
    text(o, &mut base, &o.body, (s(tx, sc), s(54.0, sc), s(BUBBLE.2 - 20.0, sc), s(92.0, sc)), o.f_body, MUTED, DT_WORDBREAK | DT_END_ELLIPSIS);
    text(o, &mut base, "✕", close_rect(sc), o.f_btn, MUTED, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    for (i, r) in button_rects(o.options.len(), sc).iter().enumerate() {
        let c = if o.selected == Some(i) { WHITE } else { MUTED_LIGHT };
        text(o, &mut base, &o.options[i], *r, o.f_btn, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    let (hint, hint_c) = if o.engaged {
        ("←  →  elegir     ·     Enter  confirmar     ·     Esc  cerrar", WHITE)
    } else {
        (o.hint.as_str(), MUTED)
    };
    let notice = o.options.is_empty();
    let (hint, hint_c) = if notice { (o.hint.as_str(), MUTED) } else { (hint, hint_c) };
    let hy = if notice { NOTICE_BOTTOM - 28.0 } else { 134.0 };
    text(o, &mut base, hint, (s(tx, sc), s(hy, sc), s(BUBBLE.2 - 20.0, sc), s(hy + 20.0, sc)), o.f_hint, hint_c, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    o.base = base;
    o.dirty = false;
}

fn draw_fairy(cv: &mut Canvas, o: &Ov) {
    // Hada propia con PNG: se pinta el cuadro en vez del hada procedural.
    if o.fairy == Fairy::Custom {
        if let Some(sp) = &o.sprite {
            draw_sprite(cv, o, sp);
            return;
        }
    }
    let sc = o.sc;
    let p = o.phase;
    let st = o.style;
    // Activa se ve más viva; los demás estados quedan más apagados.
    let k = if o.tint == Tint::Active { 0.10 } else { 0.25 };
    let tint = mix(o.tint.rgb_with(st.color), (150, 160, 185), k);
    let cx = s(FAIRY_X + (p * 0.45).sin() * 4.0 * st.bob + st.jitter * ((p * 5.3).sin() * 1.6 + (p * 8.9).sin() * 0.9), sc);
    let cy = s(FAIRY_Y + p.sin() * 5.0 * st.bob + st.jitter * (p * 6.1).cos() * 1.4, sc);
    let pulse = 1.0 + 0.07 * (p * 1.7).sin();
    cv.glow(cx, cy, s(48.0, sc) * st.halo * pulse, tint, st.halo_alpha);
    cv.glow(cx, cy, s(22.0, sc), mix(tint, WHITE, 0.4), 0.45);
    // Alas que aletean (el ancho oscila).
    let flap = 0.55 + 0.45 * (p * 7.0 * st.flap).sin().abs();
    let wing = (205, 215, 232);
    cv.ellipse(cx - s(15.0, sc), cy - s(11.0, sc), s(14.0, sc) * flap, s(9.0, sc), wing, 0.4);
    cv.ellipse(cx + s(15.0, sc), cy - s(11.0, sc), s(14.0, sc) * flap, s(9.0, sc), wing, 0.4);
    cv.ellipse(cx - s(11.0, sc), cy + s(6.0, sc), s(9.0, sc) * flap, s(6.0, sc), wing, 0.32);
    cv.ellipse(cx + s(11.0, sc), cy + s(6.0, sc), s(9.0, sc) * flap, s(6.0, sc), wing, 0.32);
    // Cuerpo de luz.
    cv.ellipse(cx, cy, s(10.0, sc), s(10.0, sc), mix(tint, WHITE, 0.3), 0.95);
    cv.ellipse(cx, cy, s(5.0, sc), s(5.0, sc), mix(tint, WHITE, 0.75), 1.0);
    // Destellos orbitando.
    for k in 0..st.sparks {
        let ang = p * (0.9 + k as f32 * 0.35) + k as f32 * 2.1;
        let r = s(30.0 + k as f32 * 6.0, sc);
        let tw = 0.5 + 0.5 * (p * 3.0 + k as f32).sin();
        cv.ellipse(cx + ang.cos() * r, cy + ang.sin() * r * 0.6, s(1.8, sc), s(1.8, sc), WHITE, 0.4 + 0.5 * tw);
    }
}

/// Pinta el cuadro actual del PNG centrado en el hada, con su flotación.
fn draw_sprite(cv: &mut Canvas, o: &Ov, sp: &Sprite) {
    let n = sp.frames.len();
    if n == 0 {
        return;
    }
    let sc = o.sc;
    let p = o.phase;
    let st = o.style;
    let cx = s(FAIRY_X + (p * 0.45).sin() * 4.0 * st.bob + st.jitter * ((p * 5.3).sin() * 1.6 + (p * 8.9).sin() * 0.9), sc);
    let cy = s(FAIRY_Y + p.sin() * 5.0 * st.bob + st.jitter * (p * 6.1).cos() * 1.4, sc);
    let idx = ((now_ms() as f64 / 1000.0 * o.fps as f64) as usize) % n;
    let frame = &sp.frames[idx];
    let half = sp.size as f32 / 2.0;
    let (x0, y0) = ((cx - half).round() as i32, (cy - half).round() as i32);
    for y in 0..sp.size {
        for x in 0..sp.size {
            let px = frame[(y * sp.size + x) as usize];
            let a = px >> 24;
            if a == 0 {
                continue;
            }
            // Premultiplicado → color normal; el alfa va aparte.
            let r = (((px >> 16) & 0xFF) * 255 / a) as u8;
            let g = (((px >> 8) & 0xFF) * 255 / a) as u8;
            let b = ((px & 0xFF) * 255 / a) as u8;
            cv.blend(x0 + x, y0 + y, (r, g, b), a as f32 / 255.0);
        }
    }
}

/// Compone base + hada en la superficie y la entrega a la ventana. Devuelve false al terminar el fundido de salida.
fn render_frame(o: &mut Ov) -> bool {
    let now = now_ms();
    let alpha = match o.hiding_at {
        Some(t) => 1.0 - now.saturating_sub(t) as f32 / FADE_OUT_MS,
        None => (now.saturating_sub(o.shown_at) as f32 / FADE_IN_MS).min(1.0),
    };
    if alpha <= 0.0 {
        return false;
    }
    unsafe {
        if o.dirty {
            render_base(o);
        }
        let px = core::slice::from_raw_parts_mut(o.bits, (o.w * o.h) as usize);
        px.copy_from_slice(&o.base);
        let mut cv = Canvas { w: o.w, h: o.h, px };
        draw_fairy(&mut cv, o);

        // Pequeño deslizamiento hacia abajo al aparecer.
        let ease = 1.0 - (1.0 - alpha).powi(3);
        let dy = ((1.0 - ease) * -10.0 * o.sc) as i32;
        let dst = POINT { x: o.pos.x, y: o.pos.y + dy };
        let size = SIZE { cx: o.w, cy: o.h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let screen = GetDC(null_mut());
        UpdateLayeredWindow(o.hwnd, screen, &dst, &size, o.dc, &src, 0, &blend, ULW_ALPHA);
        ReleaseDC(null_mut(), screen);
    }
    true
}

fn lparam_xy(l: LPARAM) -> (i32, i32) {
    ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // Dentro del globo: flechas sueltas, Enter y Esc.
        WM_KEYDOWN => {
            const VK_LEFT: usize = 0x25;
            const VK_RIGHT: usize = 0x27;
            const VK_RETURN: usize = 0x0D;
            const VK_SPACE: usize = 0x20;
            const VK_ESCAPE: usize = 0x1B;
            let post = with(|o| {
                if !o.engaged || !o.visible {
                    return None;
                }
                match wp {
                    VK_LEFT => step(o, -1),
                    VK_RIGHT => step(o, 1),
                    VK_RETURN | VK_SPACE => return o.selected.map(|i| (OV_ANSWER, i, o.main)),
                    VK_ESCAPE => return Some((OV_DISMISS, 0, o.main)),
                    _ => {}
                }
                None
            })
            .flatten();
            if let Some((code, idx, main)) = post {
                PostMessageW(main, WM_OVERLAY, code, idx as LPARAM);
            }
            0
        }
        // Si haces clic en otra ventana, sales del globo sin responder.
        WM_ACTIVATE => {
            if (wp & 0xFFFF) as u32 == WA_INACTIVE {
                disengage(false);
            }
            0
        }
        WM_TIMER if wp == ANIM_TIMER => {
            let alive = with(|o| {
                o.phase = (o.phase + 0.09) % 10_000.0;
                if !o.visible && o.hiding_at.is_none() {
                    return false;
                }
                let alive = render_frame(o);
                if !alive {
                    o.hiding_at = None;
                }
                alive
            })
            .unwrap_or(false);
            if !alive {
                KillTimer(hwnd, ANIM_TIMER);
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            with(|o| {
                let hv = button_rects(o.options.len(), o.sc).iter().position(|r| inside(*r, x, y));
                let ch = inside(close_rect(o.sc), x, y);
                let mh = inside(menu_rect(o.sc), x, y);
                if !o.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut t);
                    o.tracking = true;
                }
                if hv != o.hover || ch != o.close_hover || mh != o.menu_hover {
                    o.hover = hv;
                    o.close_hover = ch;
                    o.menu_hover = mh;
                    o.dirty = true;
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            with(|o| {
                o.hover = None;
                o.close_hover = false;
                o.menu_hover = false;
                o.tracking = false;
                o.dirty = true;
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            let armed_now = armed();
            let hit = with(|o| {
                if !o.visible {
                    None
                } else if inside(close_rect(o.sc), x, y) {
                    Some((OV_DISMISS, 0usize, o.main))
                } else if inside(menu_rect(o.sc), x, y) {
                    Some((OV_SETTINGS, 0usize, o.main))
                } else if o.options.is_empty() {
                    // Aviso sin botones: un clic en cualquier parte del globo lo cierra.
                    inside(bubble_rect(0, o.sc), x, y).then_some((OV_DISMISS, 0usize, o.main))
                } else {
                    button_rects(o.options.len(), o.sc)
                        .iter()
                        .position(|r| inside(*r, x, y))
                        .map(|i| (OV_ANSWER, i, o.main))
                }
            })
            .flatten();
            // ✕ y ⋯ siempre funcionan; las respuestas respetan la guardia anti-impulso.
            if let Some((code, idx, main)) = hit {
                if code != OV_ANSWER || armed_now {
                    PostMessageW(main, WM_OVERLAY, code, idx as LPARAM);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
