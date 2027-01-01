//! Ventana de configuración (se abre con ⋯ en el globo o desde el ícono de la bandeja).
//! Win32 puro con controles nativos pintados en el mismo azul oscuro del globo:
//! barra lateral con 6 páginas (General · Silencio · Mensajes · Botones · Sonido · Hada).
//! Al guardar escribe config.toml y avisa a la ventana principal con `WM_SETTINGS`.
//! Nunca toca el estado de la app directamente: trabaja sobre una copia de la config.

use crate::config::{self, Config, Position};
use crate::engine::Texts;
use crate::fairy::Fairy;
use crate::sound;
use crate::win::{make_icon, wide};
use core::ptr::null_mut;
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{SetWindowTheme, DRAWITEMSTRUCT, EM_LIMITTEXT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Mensaje a la ventana principal. wParam = `SET_*`.
pub const WM_SETTINGS: u32 = WM_APP + 3;
/// Se guardó config.toml: recargar.
pub const SET_SAVED: usize = 1;
/// Vista previa del globo. lParam = `Box<Config>` (la ventana principal lo libera).
pub const SET_PREVIEW: usize = 2;

const SS_CENTERIMAGE: u32 = 0x200;
/// STATIC alineado a la derecha (0x2). No viene en los `use` de GDI.
const SS_RIGHT: u32 = 0x2;

// ───────────── IDs ─────────────

const ID_SAVE: i32 = 1; // IDOK: Enter guarda
const ID_CANCEL: i32 = 2; // IDCANCEL: Esc cierra
const ID_RESET: i32 = 500;
const ID_STATUS: i32 = 501;
const ID_TAB0: i32 = 400;

const ID_POS: i32 = 100;
const ID_IDLE: i32 = 101;
const ID_REPEAT: i32 = 102;
const ID_REPEATS: i32 = 103;
const ID_CHECKINS: i32 = 104;
const ID_CK_EVERY: i32 = 105;
const ID_CK_JITTER: i32 = 106;
const ID_BREAK: i32 = 107;
const ID_TIMEOUT: i32 = 108;
const ID_NOTICE: i32 = 109;
const ID_PREVIEW: i32 = 110;
const ID_AUTOSTART: i32 = 111;
const ID_WELCOME: i32 = 112;

// Página Silencio.
const ID_SUPPRESS_AUDIO: i32 = 113;
const ID_SUPPRESS_FULL: i32 = 114;
const ID_GAMEPAD: i32 = 115;
const ID_ACTIVE_HOURS: i32 = 116;
const ID_QUIET_APPS: i32 = 117;
const ID_ADD_LAST_APP: i32 = 118;
const ID_MUSIC_APPS: i32 = 119;
const ID_LAST_APP: i32 = 120;

/// Cajas de texto de mensajes y botones: ID_TEXT0 + índice en `Texts::KEYS`.
const ID_TEXT0: i32 = 200;

const ID_SOUND: i32 = 300;
const ID_PRESET: i32 = 301;
const ID_PLAY: i32 = 302;
const ID_VOLUME: i32 = 303;
const ID_FILE: i32 = 304;
const ID_BROWSE: i32 = 305;
const ID_CLEAR: i32 = 306;

/// Tarjetas de hada: ID_FAIRY0 + índice en `Fairy::ALL`.
const ID_FAIRY0: i32 = 600;
const ID_PNG: i32 = 610;
const ID_PNG_BROWSE: i32 = 611;
const ID_PNG_CLEAR: i32 = 612;
const ID_FPS: i32 = 613;
const ID_PREVIEW_FAIRY: i32 = 614;

const PAGES: [&str; 6] = ["General", "Silencio", "Mensajes", "Botones", "Sonido", "Hada"];
const VOLUMES: [u8; 4] = [100, 75, 50, 25];

/// Filas de la página Mensajes: (situación, prefijo de clave).
const MESSAGES: [(&str, &str); 8] = [
    ("Bienvenida al entrar a Windows", "msg_welcome"),
    ("Alarma de inactividad", "msg_alarm"),
    ("Check-in", "msg_checkin"),
    ("Volviste (después de irte un rato)", "msg_back"),
    ("¡Ahí estás! (te moviste durante la alarma)", "msg_there"),
    ("Se acabó la pausa", "msg_breakover"),
    ("Empieza la pausa (aviso)", "msg_break"),
    ("Termina la pausa manual (aviso)", "msg_resume"),
];

const BUTTONS: [(&str, &str); 6] = [
    ("Enfocado (check-in)", "btn_focused"),
    ("Me distraje", "btn_distracted"),
    ("Cansado → empieza la pausa", "btn_tired"),
    ("Pensando (alarma)", "btn_thinking"),
    ("Volver al foco (fin de pausa)", "btn_back"),
    ("Alargar la pausa", "btn_more"),
];

// ───────────── Colores ─────────────

const fn cref(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
const C_BG: u32 = cref(20, 23, 34);
const C_SIDE: u32 = cref(14, 16, 25);
const C_FIELD: u32 = cref(34, 39, 56);
const C_FIELD_HI: u32 = cref(44, 51, 72);
const C_TEXT: u32 = cref(232, 236, 246);
const C_MUTED: u32 = cref(150, 158, 178);
const C_ACCENT: u32 = cref(124, 186, 230);
const C_ACCENT_TEXT: u32 = cref(12, 20, 32);
const C_ERR: u32 = cref(240, 128, 128);
const C_OK: u32 = cref(130, 210, 150);

// ───────────── Estado ─────────────

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Label,
    Muted,
    /// Texto de ayuda de varias líneas (sin `SS_CENTERIMAGE`, para que haga word-wrap).
    Help,
    Edit,
    ReadOnly,
    Combo,
    Toggle,
    Button,
    Primary,
    Tab,
    Card,
}

struct Ctl {
    id: i32,
    /// Página a la que pertenece; -1 = siempre visible.
    page: i8,
    kind: Kind,
    hwnd: HWND,
}

struct St {
    hwnd: HWND,
    main: HWND,
    sc: f32,
    page: usize,
    ctls: Vec<Ctl>,
    /// Config de partida: los campos que la ventana no edita se conservan tal cual.
    base: Config,
    /// Programa detectado antes de abrir la ventana (botón de la página Silencio).
    last_app: Option<String>,
    status_err: bool,
    font: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    font_small: HFONT,
    br_bg: HBRUSH,
    br_field: HBRUSH,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    ST.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// La ventana abierta (o null), para `IsDialogMessageW` en el bucle principal.
pub fn hwnd() -> HWND {
    with(|s| s.hwnd).unwrap_or(null_mut())
}

fn font(h: f32, weight: i32) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(-(h as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_SWISS) as u32, face.as_ptr())
    }
}

// Medidas lógicas (96 DPI) del área cliente.
const WIN_W: f32 = 700.0;
const WIN_H: f32 = 560.0;
const SIDE_W: f32 = 168.0;
const X0: f32 = 192.0;
const X1: f32 = WIN_W - 24.0;
const ROW: f32 = 32.0;
const FOOT_Y: f32 = WIN_H - 56.0;

/// Abre la ventana (o la trae al frente si ya estaba abierta).
pub fn open(hinst: HINSTANCE, main: HWND, cfg: Config, sc: f32, last_app: Option<String>) {
    let existing = hwnd();
    if !existing.is_null() {
        // Reabrir actualiza el último programa detectado sin perder lo editado.
        with(|s| s.last_app = last_app);
        let label = last_app_text();
        set_text(ID_LAST_APP, &label);
        unsafe {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
        }
        return;
    }
    unsafe {
        let class = wide("NaviSettings");
        let color = cfg.fairy.style().color;
        let icon = make_icon(color, 32);
        let br_bg = CreateSolidBrush(C_BG);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..core::mem::zeroed()
        };
        RegisterClassW(&wc); // falla sin problema si ya estaba registrada

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rc = RECT { left: 0, top: 0, right: (WIN_W * sc) as i32, bottom: (WIN_H * sc) as i32 };
        AdjustWindowRectEx(&mut rc, style, 0, WS_EX_CONTROLPARENT);
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let mut wa: RECT = core::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as _, 0);
        let x = wa.left + ((wa.right - wa.left) - w).max(0) / 2;
        let y = wa.top + ((wa.bottom - wa.top) - h).max(0) / 2;

        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide("Navi · Configuración").as_ptr(),
            style,
            x, y, w, h,
            null_mut(), null_mut(), hinst, core::ptr::null(),
        );
        if hwnd.is_null() {
            crate::stats::log("config_ventana_error", &windows_sys::Win32::Foundation::GetLastError().to_string());
            return;
        }
        let dark: i32 = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as _, 4);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, make_icon(color, 16) as LPARAM);

        let st = St {
            hwnd,
            main,
            sc,
            page: 0,
            ctls: Vec::new(),
            base: cfg.clone(),
            last_app,
            status_err: false,
            font: font(15.0 * sc, FW_NORMAL as i32),
            font_bold: font(15.0 * sc, FW_SEMIBOLD as i32),
            font_title: font(21.0 * sc, FW_SEMIBOLD as i32),
            font_small: font(13.0 * sc, FW_NORMAL as i32),
            br_bg,
            br_field: CreateSolidBrush(C_FIELD),
        };
        ST.with(|s| *s.borrow_mut() = Some(st));
        build();
        load(&cfg, None);
        show_page(0);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        if let Some(first) = with(|s| GetDlgItem(s.hwnd, ID_POS)) {
            SetFocus(first);
        }
    }
}

// ───────────── Construcción ─────────────

#[allow(clippy::too_many_arguments)]
fn add(class: &str, text: &str, id: i32, page: i8, kind: Kind, x: f32, y: f32, w: f32, h: f32) {
    // Se copian los datos y se suelta el estado antes de crear el control
    // (CreateWindowEx/SendMessage pueden mandar mensajes de vuelta a esta ventana).
    let Some((parent, sc, cur, f)) = with(|s| {
        let f = match kind {
            Kind::Muted | Kind::Help => s.font_small,
            Kind::Tab | Kind::Primary => s.font_bold,
            _ => s.font,
        };
        (s.hwnd, s.sc, s.page, f)
    }) else {
        return;
    };
    let visible = if page < 0 || page as usize == cur { WS_VISIBLE } else { 0 };
    let style = WS_CHILD
        | visible
        | match kind {
            // El status del pie va pegado a los botones (alineado a la derecha).
            Kind::Label if id == ID_STATUS => SS_RIGHT | SS_CENTERIMAGE,
            Kind::Label | Kind::Muted => SS_CENTERIMAGE,
            // STATIC normal: SS_LEFT por defecto, con salto de línea automático.
            Kind::Help => 0,
            Kind::Edit => WS_TABSTOP | ES_AUTOHSCROLL as u32,
            Kind::ReadOnly => ES_AUTOHSCROLL as u32 | ES_READONLY as u32,
            Kind::Combo => WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            Kind::Tab => BS_OWNERDRAW as u32,
            Kind::Toggle | Kind::Button | Kind::Primary | Kind::Card => WS_TABSTOP | BS_OWNERDRAW as u32,
        };
    let (x, y, w, h) = (x * sc, y * sc, w * sc, h * sc);
    let hwnd = unsafe {
        let hwnd = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            style,
            x as i32, y as i32, w as i32, h as i32,
            parent,
            id as isize as HMENU,
            null_mut(),
            core::ptr::null(),
        );
        SendMessageW(hwnd, WM_SETFONT, f as WPARAM, 0);
        match kind {
            Kind::Edit => {
                // Las listas de programas pueden ser largas.
                let limit = if id == ID_QUIET_APPS || id == ID_MUSIC_APPS { 1000 } else { 200 };
                SendMessageW(hwnd, EM_LIMITTEXT, limit, 0);
            }
            Kind::Combo => {
                SetWindowTheme(hwnd, wide("DarkMode_CFD").as_ptr(), core::ptr::null());
            }
            _ => {}
        }
        hwnd
    };
    with(|s| s.ctls.push(Ctl { id, page, kind, hwnd }));
}

fn label(text: &str, page: i8, y: f32) {
    add("STATIC", text, -1, page, Kind::Label, X0, y, 250.0, ROW);
}

/// Caja de texto: el control va sin borde y el recuadro redondeado se pinta detrás (WM_PAINT).
fn edit(id: i32, page: i8, x: f32, y: f32, w: f32) {
    add("EDIT", "", id, page, Kind::Edit, x + 8.0, y + 6.0, w - 16.0, 20.0);
}

fn combo(id: i32, page: i8, x: f32, y: f32, w: f32, items: &[&str]) {
    add("COMBOBOX", "", id, page, Kind::Combo, x, y + 2.0, w, 300.0);
    let h = with(|s| unsafe { GetDlgItem(s.hwnd, id) }).unwrap_or(null_mut());
    for it in items {
        let w = wide(it);
        unsafe { SendMessageW(h, CB_ADDSTRING, 0, w.as_ptr() as LPARAM) };
    }
}

fn build() {
    for (i, p) in PAGES.iter().enumerate() {
        add("BUTTON", p, ID_TAB0 + i as i32, -1, Kind::Tab, 12.0, 72.0 + i as f32 * 44.0, SIDE_W - 24.0, 38.0);
    }

    // ── General ──
    let g = 0i8;
    let cx = X0 + 260.0;
    let step = 37.0;
    let mut y = 20.0;
    let positions: Vec<&str> = Position::ALL.iter().map(|p| p.label()).collect();
    label("Lugar en la pantalla", g, y);
    combo(ID_POS, g, cx, y, 220.0, &positions);
    y += step;
    label("Minutos sin actividad para la alarma", g, y);
    edit(ID_IDLE, g, cx, y, 90.0);
    y += step;
    label("Repetir la alarma cada (segundos)", g, y);
    edit(ID_REPEAT, g, cx, y, 90.0);
    y += step;
    label("Veces que suena la alarma", g, y);
    edit(ID_REPEATS, g, cx, y, 90.0);
    y += step;
    add("BUTTON", "Preguntar de vez en cuando si sigues enfocado (check-in)", ID_CHECKINS, g, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += step;
    label("Check-in cada (minutos)", g, y);
    edit(ID_CK_EVERY, g, cx, y, 90.0);
    add("STATIC", "±", -1, g, Kind::Label, cx + 100.0, y, 20.0, ROW);
    edit(ID_CK_JITTER, g, cx + 122.0, y, 70.0);
    y += step;
    label("Duración de la pausa (minutos)", g, y);
    edit(ID_BREAK, g, cx, y, 90.0);
    y += step;
    label("El globo espera respuesta (segundos)", g, y);
    edit(ID_TIMEOUT, g, cx, y, 90.0);
    y += step;
    label("Los avisos se cierran solos tras (seg)", g, y);
    edit(ID_NOTICE, g, cx, y, 90.0);
    y += step;
    add("BUTTON", "Iniciar Navi con Windows", ID_AUTOSTART, g, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += step;
    add("BUTTON", "Saludarme al entrar a Windows o desbloquear", ID_WELCOME, g, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += step + 4.0;
    add("BUTTON", "Vista previa del globo", ID_PREVIEW, g, Kind::Button, X0, y, 210.0, 34.0);

    // ── Silencio ──
    let q = 1i8;
    let mut y = 20.0;
    add("BUTTON", "Callar si hay video o audio (la música no cuenta)", ID_SUPPRESS_AUDIO, q, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += 40.0;
    add("BUTTON", "Callar en pantalla completa, juegos o presentaciones", ID_SUPPRESS_FULL, q, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += 40.0;
    add("BUTTON", "Contar el control (gamepad) como actividad", ID_GAMEPAD, q, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += 44.0;
    label("Horario activo (vacío = siempre)", q, y);
    edit(ID_ACTIVE_HOURS, q, cx, y, 140.0);
    y += 42.0;
    add("STATIC", "Callar mientras uso estos programas", -1, q, Kind::Label, X0, y, X1 - X0, 22.0);
    y += 24.0;
    add("STATIC", "Nombres .exe separados por coma. Navi se calla mientras uno de ellos es la ventana que estás usando.",
        -1, q, Kind::Help, X0, y, X1 - X0, 36.0);
    y += 40.0;
    edit(ID_QUIET_APPS, q, X0, y, X1 - X0);
    y += 38.0;
    add("BUTTON", "+ Agregar el último programa que usé", ID_ADD_LAST_APP, q, Kind::Button, X0, y, 280.0, 34.0);
    y += 40.0;
    add("STATIC", &last_app_text(), ID_LAST_APP, q, Kind::Muted, X0, y, X1 - X0, 22.0);
    y += 30.0;
    add("STATIC", "Apps de música (no callan a Navi)", -1, q, Kind::Label, X0, y, X1 - X0, 22.0);
    y += 26.0;
    edit(ID_MUSIC_APPS, q, X0, y, X1 - X0);

    // ── Mensajes ──
    let m = 2i8;
    add("STATIC", "Título y mensaje.   {min} minutos · {n} alarma actual · {max} total de alarmas",
        -1, m, Kind::Muted, X0, 14.0, X1 - X0, 24.0);
    let tw = 170.0;
    for (i, (name, prefix)) in MESSAGES.iter().enumerate() {
        let y = 40.0 + i as f32 * 57.0;
        add("STATIC", name, -1, m, Kind::Label, X0, y, X1 - X0, 22.0);
        edit(text_id(&format!("{prefix}_title")), m, X0, y + 24.0, tw);
        edit(text_id(&format!("{prefix}_body")), m, X0 + tw + 10.0, y + 24.0, X1 - X0 - tw - 10.0);
    }

    // ── Botones ──
    let b = 3i8;
    add("STATIC", "Lo que dice cada botón.   {min} = duración de la pausa",
        -1, b, Kind::Muted, X0, 14.0, X1 - X0, 24.0);
    for (i, (name, key)) in BUTTONS.iter().enumerate() {
        let y = 52.0 + i as f32 * 48.0;
        label(name, b, y);
        edit(text_id(key), b, cx, y, X1 - cx);
    }

    // ── Sonido ──
    let s = 4i8;
    let mut y = 24.0;
    add("BUTTON", "Sonar cuando aparece Navi", ID_SOUND, s, Kind::Toggle, X0, y, X1 - X0, ROW);
    y += 48.0;
    label("Sonido de apertura", s, y);
    let mut items = vec!["Sonido del hada"];
    items.extend(sound::PRESETS);
    combo(ID_PRESET, s, cx - 60.0, y, 200.0, &items);
    add("BUTTON", "▶  Probar", ID_PLAY, s, Kind::Button, cx + 150.0, y, X1 - cx - 150.0, 34.0);
    y += 38.0;
    add("STATIC", "«Sonido del hada»: Navi, Taya y Tael tienen el suyo.",
        -1, s, Kind::Muted, X0, y, X1 - X0, 20.0);
    y += 34.0;
    label("Volumen", s, y);
    let vols: Vec<String> = VOLUMES.iter().map(|v| format!("{v} %")).collect();
    let vols: Vec<&str> = vols.iter().map(String::as_str).collect();
    combo(ID_VOLUME, s, cx - 60.0, y, 120.0, &vols);
    y += 56.0;
    add("STATIC", "Archivo propio (.wav)", -1, s, Kind::Label, X0, y, X1 - X0, 22.0);
    y += 26.0;
    add("EDIT", "", ID_FILE, s, Kind::ReadOnly, X0 + 8.0, y + 6.0, X1 - X0 - 216.0, 20.0);
    add("BUTTON", "Elegir…", ID_BROWSE, s, Kind::Button, X1 - 196.0, y - 1.0, 96.0, 34.0);
    add("BUTTON", "Quitar", ID_CLEAR, s, Kind::Button, X1 - 92.0, y - 1.0, 92.0, 34.0);
    y += 38.0;
    add("STATIC", "Si eliges un archivo, suena en lugar del integrado. El volumen aplica a los dos.",
        -1, s, Kind::Muted, X0, y, X1 - X0, 22.0);

    // ── Hada ──
    let h = 5i8;
    let cw = (X1 - X0 - 3.0 * 12.0) / 4.0;
    for (i, fairy) in Fairy::ALL.iter().enumerate() {
        let x = X0 + i as f32 * (cw + 12.0);
        add("BUTTON", fairy.label(), ID_FAIRY0 + i as i32, h, Kind::Card, x, 20.0, cw, 104.0);
    }
    let mut y = 140.0;
    add("STATIC", "Mi animación (PNG)", -1, h, Kind::Label, X0, y, X1 - X0, 22.0);
    y += 26.0;
    add("EDIT", "", ID_PNG, h, Kind::ReadOnly, X0 + 8.0, y + 6.0, X1 - X0 - 216.0, 20.0);
    add("BUTTON", "Elegir…", ID_PNG_BROWSE, h, Kind::Button, X1 - 196.0, y - 1.0, 96.0, 34.0);
    add("BUTTON", "Quitar", ID_PNG_CLEAR, h, Kind::Button, X1 - 92.0, y - 1.0, 92.0, 34.0);
    y += 38.0;
    label("Cuadros por segundo", h, y);
    edit(ID_FPS, h, cx, y, 90.0);
    // 12 px debajo de la caja de FPS; varias líneas con word-wrap.
    y += 38.0;
    add(
        "STATIC",
        "Para usar tu propia hada: haz un PNG con fondo transparente y pon los cuadros de la animación \
         uno al lado del otro, todos cuadrados (por ejemplo, 8 cuadros de 128×128 → imagen de 1024×128). \
         Elígelo aquí y ajusta los cuadros por segundo. Un PNG de un solo cuadro sirve como imagen fija.",
        -1, h, Kind::Help, X0, y, X1 - X0, 72.0,
    );
    y += 80.0;
    add("BUTTON", "Vista previa del hada", ID_PREVIEW_FAIRY, h, Kind::Button, X0, y, 210.0, 34.0);

    // ── Pie ──
    // Fila propia encima de los botones, a todo el ancho y alineada a la derecha.
    add("STATIC", "", ID_STATUS, -1, Kind::Label, X0, FOOT_Y - 34.0, X1 - X0, 26.0);
    add("BUTTON", "Restablecer", ID_RESET, -1, Kind::Button, X1 - 336.0, FOOT_Y, 116.0, 36.0);
    add("BUTTON", "Cancelar", ID_CANCEL, -1, Kind::Button, X1 - 212.0, FOOT_Y, 100.0, 36.0);
    add("BUTTON", "Guardar", ID_SAVE, -1, Kind::Primary, X1 - 104.0, FOOT_Y, 104.0, 36.0);
}

fn text_id(key: &str) -> i32 {
    ID_TEXT0 + Texts::KEYS.iter().position(|k| *k == key).unwrap_or(0) as i32
}

fn page_of_key(key: &str) -> i8 {
    if key.starts_with("msg_") {
        2
    } else {
        3
    }
}

// ───────────── Valores ↔ controles ─────────────

fn item(id: i32) -> HWND {
    with(|s| unsafe { GetDlgItem(s.hwnd, id) }).unwrap_or(null_mut())
}

fn set_text(id: i32, t: &str) {
    let w = wide(t);
    unsafe { SetWindowTextW(item(id), w.as_ptr()) };
}

fn get_text(id: i32) -> String {
    let h = item(id);
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

fn set_toggle(id: i32, on: bool) {
    let h = item(id);
    unsafe {
        SetWindowLongPtrW(h, GWLP_USERDATA, on as isize);
        InvalidateRect(h, core::ptr::null(), 0);
    }
}

fn get_toggle(id: i32) -> bool {
    unsafe { GetWindowLongPtrW(item(id), GWLP_USERDATA) != 0 }
}

/// Marca una tarjeta de hada y desmarca las demás.
fn select_fairy(f: Fairy) {
    for (i, fairy) in Fairy::ALL.iter().enumerate() {
        set_toggle(ID_FAIRY0 + i as i32, *fairy == f);
    }
}

/// Hada marcada en las tarjetas (Navi si no hay ninguna).
fn fairy_sel() -> Fairy {
    Fairy::ALL
        .iter()
        .enumerate()
        .find(|(i, _)| get_toggle(ID_FAIRY0 + *i as i32))
        .map(|(_, f)| *f)
        .unwrap_or(Fairy::Navi)
}

fn set_combo(id: i32, idx: usize) {
    unsafe { SendMessageW(item(id), CB_SETCURSEL, idx, 0) };
}

fn get_combo(id: i32) -> usize {
    unsafe { SendMessageW(item(id), CB_GETCURSEL, 0, 0).max(0) as usize }
}

fn num(v: f64) -> String {
    format!("{v}")
}

fn hours_text(h: Option<(u32, u32)>) -> String {
    match h {
        Some((a, b)) => format!("{:02}:{:02}-{:02}:{:02}", a / 60, a % 60, b / 60, b % 60),
        None => String::new(),
    }
}

fn last_app_text() -> String {
    match with(|s| s.last_app.clone()).flatten() {
        Some(exe) => format!("Último programa: {exe}"),
        None => "Último programa: —".into(),
    }
}

/// Carga los valores en los controles (todas las páginas o solo una).
fn load(c: &Config, page: Option<usize>) {
    let on = |p: usize| page.is_none_or(|x| x == p);
    if on(0) {
        let pos = Position::ALL.iter().position(|p| *p == c.overlay_position).unwrap_or(0);
        set_combo(ID_POS, pos);
        set_text(ID_IDLE, &num(c.idle_threshold_min));
        set_text(ID_REPEAT, &num(c.alarm_repeat_sec));
        set_text(ID_REPEATS, &c.alarm_max_repeats.to_string());
        set_toggle(ID_CHECKINS, c.checkins);
        set_text(ID_CK_EVERY, &num(c.checkin_every_min));
        set_text(ID_CK_JITTER, &num(c.checkin_jitter_min));
        set_text(ID_BREAK, &num(c.break_min));
        set_text(ID_TIMEOUT, &num(c.prompt_timeout_sec));
        set_text(ID_NOTICE, &num(c.notice_sec));
        // El arranque vive en el registro, no en config.toml. Al restablecer: activado.
        set_toggle(ID_AUTOSTART, if page.is_some() { true } else { crate::autostart::is_enabled() });
        set_toggle(ID_WELCOME, c.welcome);
    }
    if on(1) {
        set_toggle(ID_SUPPRESS_AUDIO, c.suppress_on_audio);
        set_toggle(ID_SUPPRESS_FULL, c.suppress_on_fullscreen);
        set_toggle(ID_GAMEPAD, c.gamepad_counts_as_activity);
        set_text(ID_ACTIVE_HOURS, &hours_text(c.active_hours));
        set_text(ID_QUIET_APPS, &c.quiet_apps.join(", "));
        set_text(ID_MUSIC_APPS, &c.audio_rules.music_apps.join(", "));
        set_text(ID_LAST_APP, &last_app_text());
    }
    for key in Texts::KEYS {
        if on(page_of_key(key) as usize) {
            set_text(text_id(key), c.texts.get(key).map(String::as_str).unwrap_or(""));
        }
    }
    if on(4) {
        set_toggle(ID_SOUND, c.sound);
        // Índice 0 = sonido del hada; 1.. = presets integrados.
        let sel = if c.sound_by_fairy {
            0
        } else {
            (c.sound_preset as usize + 1).min(sound::PRESETS.len())
        };
        set_combo(ID_PRESET, sel);
        // El volumen más cercano de la lista.
        let vi = VOLUMES
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| (**v as i32 - c.sound_volume as i32).abs())
            .map(|(i, _)| i)
            .unwrap_or(0);
        set_combo(ID_VOLUME, vi);
        set_text(ID_FILE, &c.sound_file);
    }
    if on(5) {
        select_fairy(c.fairy);
        set_text(ID_PNG, &c.fairy_png);
        set_text(ID_FPS, &num(c.fairy_fps));
    }
}

/// Error de validación: (control, mensaje).
type Invalid = (i32, String);

fn read_num(id: i32, what: &str, min: f64, max: f64) -> Result<f64, Invalid> {
    let t = get_text(id).trim().replace(',', ".");
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= min && v <= max => Ok(v),
        _ => Err((id, format!("{what}: escribe un número entre {min} y {max}."))),
    }
}

/// Construye la config a partir de los controles, validando los números.
fn read() -> Result<Config, Invalid> {
    let mut c = with(|s| s.base.clone()).unwrap_or_default();
    c.overlay_position = Position::ALL[get_combo(ID_POS).min(Position::ALL.len() - 1)];
    c.idle_threshold_min = read_num(ID_IDLE, "Minutos sin actividad", 0.1, 600.0)?;
    c.alarm_repeat_sec = read_num(ID_REPEAT, "Repetir la alarma", 5.0, 3600.0)?;
    c.alarm_max_repeats = read_num(ID_REPEATS, "Veces que suena", 1.0, 20.0)?.round() as u32;
    c.checkins = get_toggle(ID_CHECKINS);
    c.checkin_every_min = read_num(ID_CK_EVERY, "Check-in cada", 1.0, 600.0)?;
    c.checkin_jitter_min = read_num(ID_CK_JITTER, "Variación del check-in", 0.0, 120.0)?;
    c.break_min = read_num(ID_BREAK, "Duración de la pausa", 1.0, 240.0)?;
    c.prompt_timeout_sec = read_num(ID_TIMEOUT, "Espera del globo", 5.0, 3600.0)?;
    c.notice_sec = read_num(ID_NOTICE, "Duración de los avisos", 2.0, 600.0)?;
    c.welcome = get_toggle(ID_WELCOME);
    c.suppress_on_audio = get_toggle(ID_SUPPRESS_AUDIO);
    c.suppress_on_fullscreen = get_toggle(ID_SUPPRESS_FULL);
    c.gamepad_counts_as_activity = get_toggle(ID_GAMEPAD);
    let hours = get_text(ID_ACTIVE_HOURS).trim().to_string();
    c.active_hours = if hours.is_empty() {
        None
    } else {
        match config::parse_hours(&hours) {
            Some(h) => Some(h),
            None => return Err((ID_ACTIVE_HOURS, "Horario activo: usa el formato 08:00-23:00.".into())),
        }
    };
    c.quiet_apps = crate::audio::list(&get_text(ID_QUIET_APPS));
    c.audio_rules.music_apps = crate::audio::list(&get_text(ID_MUSIC_APPS));
    for key in Texts::KEYS {
        let id = text_id(key);
        let v = get_text(id).trim().to_string();
        if key.starts_with("btn_") && v.is_empty() {
            return Err((id, "El texto de un botón no puede quedar vacío.".into()));
        }
        if let Some(t) = c.texts.get_mut(key) {
            *t = v;
        }
    }
    c.sound = get_toggle(ID_SOUND);
    let sel = get_combo(ID_PRESET);
    c.sound_by_fairy = sel == 0;
    // Con el sonido del hada se conserva el preset manual guardado para más tarde.
    if sel > 0 {
        c.sound_preset = (sel - 1).min(sound::PRESETS.len() - 1) as u8;
    }
    c.sound_volume = VOLUMES[get_combo(ID_VOLUME).min(VOLUMES.len() - 1)];
    c.sound_file = get_text(ID_FILE).trim().to_string();
    c.fairy = fairy_sel();
    c.fairy_png = get_text(ID_PNG).trim().to_string();
    c.fairy_fps = read_num(ID_FPS, "Cuadros por segundo", 1.0, 60.0)?;
    if c.fairy == Fairy::Custom && c.fairy_png.is_empty() {
        return Err((ID_PNG, "Elige tu PNG u otra hada.".into()));
    }
    Ok(c)
}

fn status(msg: &str, err: bool) {
    with(|s| s.status_err = err);
    set_text(ID_STATUS, msg);
    unsafe { InvalidateRect(item(ID_STATUS), core::ptr::null(), 1) };
}

/// Valida; si algo está mal, muestra la página del campo, lo enfoca y lo explica.
fn read_or_complain() -> Option<Config> {
    match read() {
        Ok(c) => Some(c),
        Err((id, msg)) => {
            let page = with(|s| s.ctls.iter().find(|c| c.id == id).map(|c| c.page)).flatten();
            if let Some(p) = page.filter(|p| *p >= 0) {
                show_page(p as usize);
            }
            let h = item(id);
            unsafe {
                SetFocus(h);
                SendMessageW(h, EM_SETSEL, 0, -1);
            }
            status(&msg, true);
            None
        }
    }
}

fn show_page(p: usize) {
    let Some(list) = with(|s| {
        s.page = p;
        s.ctls.iter().map(|c| (c.hwnd, c.page, c.kind)).collect::<Vec<_>>()
    }) else {
        return;
    };
    unsafe {
        for (h, page, kind) in list {
            if page >= 0 {
                ShowWindow(h, if page as usize == p { SW_SHOW } else { SW_HIDE });
            } else if kind == Kind::Tab {
                InvalidateRect(h, core::ptr::null(), 0);
            }
        }
        InvalidateRect(hwnd(), core::ptr::null(), 1);
    }
}

fn close() {
    let h = hwnd();
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
    }
}

fn browse(target_id: i32, filter: &str, title: &str, ok: &str) {
    let owner = hwnd();
    let mut buf = [0u16; 520];
    let current = wide(&get_text(target_id));
    let n = current.len().min(buf.len() - 1);
    buf[..n].copy_from_slice(&current[..n]);
    buf[buf.len() - 1] = 0;
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let title = wide(title);
    let mut ofn: OPENFILENAMEW = unsafe { core::mem::zeroed() };
    ofn.lStructSize = core::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    // Diálogo modal: bombea mensajes, así que no se tiene prestado el estado aquí.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let path = String::from_utf16_lossy(&buf[..end]);
    if target_id == ID_PNG {
        match crate::sprite::load(&path, 84) {
            Ok(sp) => {
                set_text(ID_PNG, &path);
                select_fairy(Fairy::Custom);
                status(&format!("PNG listo: {} cuadros.", sp.frames.len()), false);
            }
            // Si falla, se conserva la ruta anterior.
            Err(e) => status(&format!("No se pudo cargar el PNG: {e}"), true),
        }
    } else {
        set_text(target_id, &path);
        status(ok, false);
    }
}

fn on_command(id: i32, code: u32) {
    if (ID_TAB0..ID_TAB0 + PAGES.len() as i32).contains(&id) {
        show_page((id - ID_TAB0) as usize);
        return;
    }
    if code != BN_CLICKED {
        return;
    }
    match id {
        ID_FAIRY0..=603 => {
            if let Some(f) = Fairy::ALL.get((id - ID_FAIRY0) as usize) {
                select_fairy(*f);
                // Escuchar el hada recién elegida, si el sonido está activo y en modo automático.
                if *f != Fairy::Custom && get_toggle(ID_SOUND) && get_combo(ID_PRESET) == 0 {
                    let vol = VOLUMES[get_combo(ID_VOLUME).min(VOLUMES.len() - 1)];
                    sound::play(f.sound_preset(), vol, "");
                }
            }
        }
        ID_CHECKINS | ID_SOUND | ID_AUTOSTART | ID_WELCOME | ID_SUPPRESS_AUDIO | ID_SUPPRESS_FULL
        | ID_GAMEPAD => set_toggle(id, !get_toggle(id)),
        ID_ADD_LAST_APP => {
            let Some(exe) = with(|s| s.last_app.clone()).flatten() else {
                status("Aún no sé qué programa usaste: cámbiate a él y vuelve a abrir Configuración.", false);
                return;
            };
            let cur = get_text(ID_QUIET_APPS);
            if crate::audio::list(&cur).contains(&exe.to_lowercase()) {
                status(&format!("{exe} ya está en la lista"), false);
            } else {
                let cur = cur.trim().trim_end_matches(',').trim_end();
                let next = if cur.is_empty() { exe.clone() } else { format!("{cur}, {exe}") };
                set_text(ID_QUIET_APPS, &next);
                status(&format!("Agregado: {exe} (falta Guardar)"), false);
            }
        }
        ID_PLAY => {
            let vol = VOLUMES[get_combo(ID_VOLUME).min(VOLUMES.len() - 1)];
            let sel = get_combo(ID_PRESET);
            if sel == 0 {
                // Igual que Navi: un .wav propio tiene prioridad sobre el sonido del hada.
                sound::play(fairy_sel().sound_preset(), vol, get_text(ID_FILE).trim());
            } else {
                let preset = (sel - 1).min(sound::PRESETS.len() - 1) as u8;
                sound::play(preset, vol, get_text(ID_FILE).trim());
            }
        }
        ID_BROWSE => browse(ID_FILE, "Sonido WAV (*.wav)\0*.wav\0\0", "Elige un sonido para Navi", "Archivo elegido. Pruébalo con ▶."),
        ID_PNG_BROWSE => browse(ID_PNG, "Imagen PNG (*.png)\0*.png\0\0", "Elige la animación de tu hada", ""),
        ID_CLEAR => {
            set_text(ID_FILE, "");
            status("Se usará el sonido integrado.", false);
        }
        ID_PNG_CLEAR => {
            set_text(ID_PNG, "");
            if fairy_sel() == Fairy::Custom {
                select_fairy(Fairy::Navi);
            }
            status("Se usará el hada elegida.", false);
        }
        ID_PREVIEW | ID_PREVIEW_FAIRY => {
            if let Some(c) = read_or_complain() {
                let main = with(|s| s.main).unwrap_or(null_mut());
                let p = Box::into_raw(Box::new(c));
                if unsafe { PostMessageW(main, WM_SETTINGS, SET_PREVIEW, p as LPARAM) } == 0 {
                    drop(unsafe { Box::from_raw(p) });
                }
                status("", false);
            }
        }
        ID_RESET => {
            let page = with(|s| s.page).unwrap_or(0);
            load(&Config::default(), Some(page));
            status("Valores por defecto de esta página (falta Guardar).", false);
        }
        ID_CANCEL => close(),
        ID_SAVE => {
            let Some(c) = read_or_complain() else { return };
            let want = get_toggle(ID_AUTOSTART);
            if want != crate::autostart::is_enabled() && !crate::autostart::set(want) {
                show_page(0);
                status("No se pudo cambiar el inicio con Windows.", true);
                return;
            }
            match config::save(&c) {
                Ok(()) => {
                    let main = with(|s| s.main).unwrap_or(null_mut());
                    unsafe { PostMessageW(main, WM_SETTINGS, SET_SAVED, 0) };
                    close();
                }
                Err(e) => status(&format!("No se pudo guardar: {e}"), true),
            }
        }
        _ => {}
    }
}

// ───────────── Pintado ─────────────

unsafe fn rrect(dc: HDC, r: RECT, radius: i32, fill: u32, border: Option<u32>) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, 1, border.unwrap_or(fill));
    let ob = SelectObject(dc, br as HGDIOBJ);
    let op = SelectObject(dc, pen as HGDIOBJ);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn draw_text(dc: HDC, t: &str, mut r: RECT, font: HFONT, color: u32, fmt: DRAW_TEXT_FORMAT) {
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    let of = SelectObject(dc, font as HGDIOBJ);
    let w = wide(t);
    DrawTextW(dc, w.as_ptr(), -1, &mut r, fmt | DT_NOPREFIX);
    SelectObject(dc, of);
}

/// Mezcla dos COLORREF (BGR) al estilo del overlay.
fn mixc(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32 & 0xFF) << s
    };
    ch(0) | ch(8) | ch(16)
}

unsafe fn ellipse_fill(dc: HDC, cx: i32, cy: i32, rx: i32, ry: i32, color: u32) {
    let br = CreateSolidBrush(color);
    let pen = CreatePen(PS_SOLID, 1, color);
    let ob = SelectObject(dc, br as HGDIOBJ);
    let op = SelectObject(dc, pen as HGDIOBJ);
    Ellipse(dc, cx - rx, cy - ry, cx + rx, cy + ry);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = core::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let info = with(|s| {
        let boxes: Vec<HWND> = s
            .ctls
            .iter()
            .filter(|c| matches!(c.kind, Kind::Edit | Kind::ReadOnly) && (c.page < 0 || c.page as usize == s.page))
            .map(|c| c.hwnd)
            .collect();
        (s.sc, s.font_title, s.font_small, boxes)
    });
    if let Some((sc, f_title, f_small, boxes)) = info {
        let mut client: RECT = core::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        // Barra lateral.
        let side = RECT { left: 0, top: 0, right: (SIDE_W * sc) as i32, bottom: client.bottom };
        let br = CreateSolidBrush(C_SIDE);
        FillRect(dc, &side, br);
        DeleteObject(br as HGDIOBJ);
        let s = |v: f32| (v * sc) as i32;
        draw_text(dc, "Navi", RECT { left: s(24.0), top: s(18.0), right: side.right, bottom: s(46.0) }, f_title, C_TEXT, DT_SINGLELINE);
        draw_text(dc, "Configuración", RECT { left: s(24.0), top: s(44.0), right: side.right, bottom: s(62.0) }, f_small, C_MUTED, DT_SINGLELINE);
        draw_text(dc, "Los cambios se aplican\nal guardar.", RECT { left: s(24.0), top: client.bottom - s(64.0), right: side.right - s(8.0), bottom: client.bottom - s(16.0) }, f_small, C_MUTED, 0);
        // Recuadros redondeados detrás de las cajas de texto.
        for h in boxes {
            let mut r: RECT = core::mem::zeroed();
            GetWindowRect(h, &mut r);
            let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
            MapWindowPoints(null_mut(), hwnd, pts.as_mut_ptr(), 2);
            let r = RECT { left: pts[0].x - s(8.0), top: pts[0].y - s(6.0), right: pts[1].x + s(8.0), bottom: pts[1].y + s(6.0) };
            rrect(dc, r, s(10.0), C_FIELD, Some(C_FIELD_HI));
        }
    }
    EndPaint(hwnd, &ps);
}

unsafe fn draw_item(d: &DRAWITEMSTRUCT) {
    let Some((kind, f, f_bold, page, sc)) = with(|s| {
        let kind = s.ctls.iter().find(|c| c.hwnd == d.hwndItem).map(|c| c.kind).unwrap_or(Kind::Button);
        (kind, s.font, s.font_bold, s.page, s.sc)
    }) else {
        return;
    };
    let dc = d.hDC;
    let r = d.rcItem;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let focus = d.itemState & ODS_FOCUS != 0;
    let n = GetWindowTextLengthW(d.hwndItem);
    let mut buf = vec![0u16; n as usize + 1];
    GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), buf.len() as i32);
    let text = String::from_utf16_lossy(&buf[..n as usize]);
    let h = r.bottom - r.top;

    match kind {
        Kind::Tab => {
            let br = CreateSolidBrush(C_SIDE);
            FillRect(dc, &r, br);
            DeleteObject(br as HGDIOBJ);
            let selected = d.CtlID as i32 - ID_TAB0 == page as i32;
            if selected {
                rrect(dc, r, h / 3, C_FIELD, None);
                let bar = RECT { left: r.left + 2, top: r.top + h / 4, right: r.left + 6, bottom: r.bottom - h / 4 };
                rrect(dc, bar, 4, C_ACCENT, None);
            }
            let tr = RECT { left: r.left + h / 2, ..r };
            draw_text(dc, &text, tr, f_bold, if selected { C_TEXT } else { C_MUTED }, DT_SINGLELINE | DT_VCENTER);
        }
        Kind::Toggle => {
            let br = CreateSolidBrush(C_BG);
            FillRect(dc, &r, br);
            DeleteObject(br as HGDIOBJ);
            let on = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) != 0;
            let (pw, ph) = (h * 13 / 10, h * 7 / 10);
            let py = r.top + (h - ph) / 2;
            let pill = RECT { left: r.left, top: py, right: r.left + pw, bottom: py + ph };
            rrect(dc, pill, ph, if on { C_ACCENT } else { C_FIELD_HI }, focus.then_some(C_TEXT));
            let k = ph - 6;
            let kx = if on { pill.right - 3 - k } else { pill.left + 3 };
            rrect(dc, RECT { left: kx, top: py + 3, right: kx + k, bottom: py + 3 + k }, k, if on { C_ACCENT_TEXT } else { C_MUTED }, None);
            let tr = RECT { left: pill.right + h / 2, ..r };
            draw_text(dc, &text, tr, f, C_TEXT, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
        Kind::Card => {
            let selected = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) != 0;
            // Esquinas: se pinta todo el rectángulo con el fondo antes del borde redondeado.
            let br = CreateSolidBrush(C_BG);
            FillRect(dc, &r, br);
            DeleteObject(br as HGDIOBJ);
            // Borde grueso: se pinta el color del borde y encima el fondo interior.
            let bw = if selected { (2.0 * sc).round() as i32 } else { 1 };
            let radius = (12.0 * sc) as i32;
            rrect(dc, r, radius, if selected { C_ACCENT } else { C_FIELD_HI }, None);
            let inner = RECT { left: r.left + bw, top: r.top + bw, right: r.right - bw, bottom: r.bottom - bw };
            rrect(dc, inner, (radius - bw).max(2), C_FIELD, None);
            let fairy = Fairy::ALL.get((d.CtlID as i32 - ID_FAIRY0) as usize).copied().unwrap_or(Fairy::Navi);
            let (cx, cy) = ((r.left + r.right) / 2, r.top + (40.0 * sc) as i32);
            if fairy == Fairy::Custom {
                let box_r = RECT {
                    left: cx - (28.0 * sc) as i32,
                    top: cy - (14.0 * sc) as i32,
                    right: cx + (28.0 * sc) as i32,
                    bottom: cy + (14.0 * sc) as i32,
                };
                rrect(dc, box_r, (8.0 * sc) as i32, C_FIELD_HI, None);
                draw_text(dc, "PNG", box_r, f_bold, C_MUTED, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            } else {
                let (cr, cg, cb) = fairy.style().color;
                let base = cref(cr, cg, cb);
                let wing = mixc(cref(205, 215, 232), C_FIELD, 0.5);
                // Orden: halo, alas arriba a los lados y núcleo encima.
                ellipse_fill(dc, cx, cy, (22.0 * sc) as i32, (22.0 * sc) as i32, mixc(base, C_FIELD, 0.6));
                ellipse_fill(dc, cx - (11.0 * sc) as i32, cy - (9.0 * sc) as i32, (9.0 * sc) as i32, (6.0 * sc) as i32, wing);
                ellipse_fill(dc, cx + (11.0 * sc) as i32, cy - (9.0 * sc) as i32, (9.0 * sc) as i32, (6.0 * sc) as i32, wing);
                ellipse_fill(dc, cx, cy, (9.0 * sc) as i32, (9.0 * sc) as i32, mixc(base, cref(255, 255, 255), 0.5));
            }
            let name_r = RECT { left: r.left, top: r.bottom - (30.0 * sc) as i32, right: r.right, bottom: r.bottom - (8.0 * sc) as i32 };
            draw_text(dc, &text, name_r, f_bold, C_TEXT, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
        _ => {
            let br = CreateSolidBrush(C_BG);
            FillRect(dc, &r, br);
            DeleteObject(br as HGDIOBJ);
            let primary = kind == Kind::Primary;
            let fill = match (primary, pressed) {
                (true, false) => C_ACCENT,
                (true, true) => cref(100, 160, 205),
                (false, false) => C_FIELD,
                (false, true) => C_FIELD_HI,
            };
            let border = if focus { Some(C_ACCENT) } else if primary { None } else { Some(C_FIELD_HI) };
            rrect(dc, r, h / 2, fill, border);
            let color = if primary { C_ACCENT_TEXT } else { C_TEXT };
            draw_text(dc, &text, r, if primary { f_bold } else { f }, color, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let mut r: RECT = core::mem::zeroed();
            GetClientRect(hwnd, &mut r);
            match with(|s| s.br_bg) {
                Some(br) => FillRect(wp as HDC, &r, br),
                None => 0,
            };
            1
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_DRAWITEM => {
            draw_item(&*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = wp as HDC;
            SetTextColor(dc, C_TEXT);
            SetBkColor(dc, C_FIELD);
            with(|s| s.br_field as LRESULT).unwrap_or(0)
        }
        WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            let ctl = lp as HWND;
            let r = with(|s| {
                let kind = s.ctls.iter().find(|c| c.hwnd == ctl).map(|c| (c.kind, c.id));
                match kind {
                    Some((Kind::ReadOnly, _)) | Some((Kind::Combo, _)) => (C_TEXT, C_FIELD, s.br_field),
                    Some((Kind::Muted, _)) | Some((Kind::Help, _)) => (C_MUTED, C_BG, s.br_bg),
                    Some((_, ID_STATUS)) => (if s.status_err { C_ERR } else { C_OK }, C_BG, s.br_bg),
                    _ => (C_TEXT, C_BG, s.br_bg),
                }
            });
            match r {
                Some((fg, bg, br)) => {
                    SetTextColor(dc, fg);
                    SetBkColor(dc, bg);
                    br as LRESULT
                }
                None => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            on_command(id, code);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            // Liberar GDI. (No PostQuitMessage: la app sigue corriendo.)
            if let Some(s) = ST.with(|s| s.borrow_mut().take()) {
                for o in [s.font, s.font_bold, s.font_title, s.font_small] {
                    DeleteObject(o as HGDIOBJ);
                }
                DeleteObject(s.br_field as HGDIOBJ);
                DeleteObject(s.br_bg as HGDIOBJ);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
