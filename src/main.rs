//! Navi — compañera de foco. "¡Hey, escucha!"
//! Un solo hilo con bucle de mensajes Win32; un timer de 1 s alimenta la máquina de estados.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod audio;
mod autostart;
mod config;
mod engine;
mod fairy;
mod overlay;
mod settings;
mod signals;
mod sound;
mod sprite;
mod stats;
mod tray;
mod win;

use config::Config;
use core::ptr::null_mut;
use engine::{fill, options, Action, Engine, Mode, PromptKind};
use fairy::Fairy;
use signals::{now_ms, Sampler, Why};
use std::cell::RefCell;
use tray::{Tray, WM_TRAY};
use win::{parse_hotkey, parse_key, parse_mods, wide, Tint};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Shell::{NINF_KEY, NIN_SELECT};
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TICK_TIMER: usize = 1;
/// Otra copia de navi.exe pide abrir la configuración (abrir Navi de nuevo = abrir su configuración).
const WM_OPEN_SETTINGS: u32 = WM_APP + 4;

// Hotkeys.
const HK_PAUSE: i32 = 1;
const HK_LEFT: i32 = 10;
const HK_RIGHT: i32 = 11;
const HK_UP: i32 = 12;
const HK_DOWN: i32 = 13;

// Comandos del menú.
const CMD_PAUSE_15: usize = 110;
const CMD_PAUSE_30: usize = 111;
const CMD_PAUSE_60: usize = 112;
const CMD_PAUSE_120: usize = 113;
const CMD_PAUSE_TOMORROW: usize = 114;
const CMD_PAUSE_FOREVER: usize = 115;
const CMD_RESUME: usize = 120;
const CMD_CHECKIN: usize = 130;
const CMD_BREAK: usize = 131;
const CMD_OPEN_CONFIG: usize = 140;
const CMD_RELOAD: usize = 141;
const CMD_OPEN_STATS: usize = 142;
const CMD_SETTINGS: usize = 143;
const CMD_AUTOSTART: usize = 150;
const CMD_EXIT: usize = 199;

const HOTKEY_PAUSE_MIN: u64 = 30;

struct App {
    hwnd: HWND,
    cfg: Config,
    engine: Engine,
    sampler: Sampler,
    tray: Tray,
    prompt: Option<PromptKind>,
    /// Globo "local" (aviso o vista previa) visible hasta este instante: responderlo solo lo cierra.
    local_until: Option<u64>,
    answer_keys: bool,
    today: stats::Today,
    taskbar_created: u32,
    /// Sesión bloqueada (Win+L): el motor se congela; al desbloquear, saludo.
    locked: bool,
    last_welcome: Option<u64>,
    /// Saludar en el próximo tick (después de que el motor limpie lo que quedó del bloqueo).
    welcome_pending: bool,
    /// (hada, PNG) que el overlay tiene cargado ahora mismo; evita releer el PNG al cerrar avisos.
    fairy_loaded: (Fairy, String),
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Acceso corto al estado. Nunca llamar APIs que bombeen mensajes (menús, diálogos) dentro.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Una sola instancia.
        let mutex_name = wide("Local\\NaviFocusCompanion");
        let _mutex = CreateMutexW(core::ptr::null(), 0, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(wide("NaviMain").as_ptr(), core::ptr::null());
            if !other.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(other, WM_OPEN_SETTINGS, 0, 0);
            }
            return;
        }

        CoInitializeEx(core::ptr::null(), COINIT_APARTMENTTHREADED as u32);

        let hinst = GetModuleHandleW(core::ptr::null());
        let class = wide("NaviMain");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: class.as_ptr(), ..core::mem::zeroed() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("Navi").as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), hinst, core::ptr::null());

        let scale = GetDpiForSystem() as f32 / 96.0;
        overlay::create(hinst, hwnd, scale);

        let first_run = !config::path().exists();
        let (cfg, mut warnings) = config::load();
        let seed = now_ms() ^ (std::process::id() as u64) << 20;
        let tray = Tray::new(hwnd, cfg.fairy.style().color);
        if let Some(w) = load_fairy(&cfg) {
            warnings.push(w);
        }
        let fairy_loaded = (cfg.fairy, cfg.fairy_png.clone());
        let mut engine = Engine::new(cfg.timing(), seed);
        engine.texts = cfg.texts.clone();
        let state = App {
            hwnd,
            engine,
            cfg,
            sampler: Sampler::new(),
            tray,
            prompt: None,
            local_until: None,
            answer_keys: false,
            today: stats::Today::default(),
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            locked: false,
            last_welcome: None,
            welcome_pending: false,
            fairy_loaded,
        };
        APP.with(|a| *a.borrow_mut() = Some(state));

        // Arrancar con Windows: activado de entrada la primera vez; después, mantener la copia al día.
        if first_run {
            autostart::set(true);
        } else {
            autostart::refresh();
        }
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);

        warnings.extend(register_pause_hotkey());
        stats::log("inicio", "");
        if !warnings.is_empty() {
            notice("Revisa la configuración", &warnings.join(" · "));
        } else {
            // Arrancar con Windows = acabas de entrar al sistema.
            welcome();
        }

        SetTimer(hwnd, TICK_TIMER, 1000, None);

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            // Tab / Enter / Esc en la ventana de configuración.
            let sh = settings::hwnd();
            if !sh.is_null() && IsDialogMessageW(sh, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        WTSUnRegisterSessionNotification(hwnd);
        stats::log("salida", "");
        APP.with(|a| a.borrow_mut().take()); // quita el ícono de la bandeja (Drop)
    }
}

// ───────────── Acciones del motor → efectos ─────────────

fn apply(actions: Vec<Action>) {
    for a in actions {
        match a {
            Action::ShowPrompt { kind, title, body } => show_prompt(kind, &title, &body),
            Action::HidePrompt => {
                overlay::hide();
                app(|a| {
                    a.prompt = None;
                    a.local_until = None;
                });
                set_answer_keys(false);
            }
            Action::Sound => {
                if let Some(c) = app(|a| a.cfg.clone()) {
                    play_sound(&c);
                }
            }
            Action::Notice { title, body } => notice(&title, &body),
            Action::Log { event, detail } => {
                stats::log(event, &detail);
                app(|a| a.today.record(event, &detail));
            }
        }
    }
    refresh_tray();
}

fn play_sound(c: &Config) {
    if c.sound {
        // Que el medidor de audio no tome la campanita como "video sonando".
        app(|a| a.sampler.own_sound_played());
        sound::play(c.effective_preset(), c.sound_volume, &c.sound_file);
    }
}

fn labels_for(kind: PromptKind, c: &Config) -> Vec<String> {
    options(kind).iter().map(|a| c.texts.label(*a, c.break_minutes())).collect()
}

fn show_prompt(kind: PromptKind, title: &str, body: &str) {
    let Some((guard, position, hint, labels, fairy)) = app(|a| {
        a.prompt = Some(kind);
        a.local_until = None;
        let c = &a.cfg;
        let hint = format!("{} + flecha para responder con el teclado", c.key_modifiers);
        (c.answer_guard_ms, c.overlay_position, hint, labels_for(kind, c), c.fairy)
    }) else {
        return;
    };
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    // Todos los globos con el mismo estilo tranquilo del check-in (sin naranja de alarma).
    let tint = Tint::Active;
    overlay::show(overlay::Content { title, body, options: &labels, hint: &hint, tint, fairy, guard_ms: guard, position });
    set_answer_keys(true);
}

/// Aviso en el globo (sin botones). Se cierra solo, con un clic o con mod + flecha.
fn notice(title: &str, body: &str) {
    let now = now_ms();
    let Some((position, hint, fairy)) = app(|a| {
        a.prompt = None;
        a.local_until = Some(now + a.cfg.notice_ms());
        let hint = format!("Clic o {} + flecha para cerrar", a.cfg.key_modifiers);
        (a.cfg.overlay_position, hint, a.cfg.fairy)
    }) else {
        return;
    };
    overlay::show(overlay::Content { title, body, options: &[], hint: &hint, tint: Tint::Active, fairy, guard_ms: 0, position });
    set_answer_keys(true);
}

/// Vista previa desde la configuración: un check-in de ejemplo con los valores aún sin guardar.
fn preview(c: &Config) {
    let vars = [("min", 25), ("n", 1), ("max", c.alarm_max_repeats as u64)];
    let title = fill(&c.texts.checkin_title, &vars);
    let body = fill(&c.texts.checkin_body, &vars);
    let labels = labels_for(PromptKind::CheckIn, c);
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let hint = format!("Vista previa · {} + flecha para probar el teclado", c.key_modifiers);
    // Ocultar primero para que aparezca en la posición nueva.
    overlay::hide();
    set_answer_keys(false);
    let now = now_ms();
    app(|a| {
        a.prompt = None;
        a.local_until = Some(now + c.notice_ms().max(10_000));
    });
    overlay::show(overlay::Content {
        title: &title,
        body: &body,
        options: &labels,
        hint: &hint,
        tint: Tint::Active,
        fairy: c.fairy,
        guard_ms: 0,
        position: c.overlay_position,
    });
    set_answer_keys(true);
    play_sound(c);
}

/// Carga el PNG del hada propia. Devuelve un aviso si no se pudo (se usa Navi mientras).
fn load_fairy(c: &Config) -> Option<String> {
    if c.fairy != Fairy::Custom {
        overlay::set_sprite(None, c.fairy_fps());
        return None;
    }
    if c.fairy_png.is_empty() {
        overlay::set_sprite(None, c.fairy_fps());
        return Some("Elige tu PNG en Configuración › Hada. Mientras, se usa Navi.".into());
    }
    match sprite::load(&c.fairy_png, overlay::fairy_px()) {
        Ok(s) => {
            overlay::set_sprite(Some(s), c.fairy_fps());
            None
        }
        Err(e) => {
            overlay::set_sprite(None, c.fairy_fps());
            Some(format!("No se pudo cargar tu hada ({e}). Se usa Navi."))
        }
    }
}

/// Cierra un aviso o una vista previa (sin pasar por el motor).
fn close_local() {
    overlay::hide();
    app(|a| a.local_until = None);
    set_answer_keys(false);
    // Si la vista previa cargó otra hada, volver a la guardada (sin releer si no cambió).
    let saved = app(|a| {
        let saved = (a.cfg.fairy, a.cfg.fairy_png.clone());
        if a.fairy_loaded != saved {
            a.fairy_loaded = saved.clone();
            Some(a.cfg.clone())
        } else {
            None
        }
    })
    .flatten();
    if let Some(cfg) = saved {
        let _ = load_fairy(&cfg);
    }
}

fn open_settings() {
    let Some((hwnd, cfg, last_app)) = app(|a| (a.hwnd, a.cfg.clone(), a.sampler.last_app())) else {
        return;
    };
    let scale = unsafe { GetDpiForSystem() } as f32 / 96.0;
    let hinst = unsafe { GetModuleHandleW(core::ptr::null()) };
    settings::open(hinst, hwnd, cfg, scale, last_app);
}

/// Aviso que no debe tapar una pregunta del motor: si hay un globo con botones, se omite.
fn info(title: &str, body: &str) {
    if !overlay::has_options() {
        notice(title, body);
    }
}

/// Saludo del hada al entrar al sistema (respeta el mínimo entre saludos).
fn welcome() {
    let now = now_ms();
    let Some(Some(c)) = app(|a| {
        let gap_ok = a.last_welcome.is_none_or(|t| now.saturating_sub(t) >= a.cfg.welcome_gap_ms());
        if !a.cfg.welcome || !gap_ok || a.engine.is_paused() {
            return None;
        }
        a.last_welcome = Some(now);
        Some(a.cfg.clone())
    }) else {
        return;
    };
    if overlay::has_options() {
        return;
    }
    stats::log("bienvenida", "");
    notice(&c.texts.welcome_title, &c.texts.welcome_body);
    play_sound(&c);
}

fn refresh_tray() {
    app(|a| {
        let now = now_ms();
        let tint = match a.engine.mode {
            Mode::Paused { .. } => Tint::Paused,
            Mode::Break { .. } => Tint::Break,
            Mode::Alarm { .. } | Mode::Asking { kind: PromptKind::Idle, .. } => Tint::Alarm,
            _ if a.engine.suppressed => Tint::Quiet,
            _ => Tint::Active,
        };
        let mut tip = a.engine.status(now);
        if a.engine.suppressed && matches!(a.engine.mode, Mode::Active) {
            tip = match a.sampler.why {
                Why::Media => "Navi · en silencio (estás viendo algo)".into(),
                Why::Fullscreen => "Navi · en silencio (pantalla completa)".into(),
                Why::OutOfHours => "Navi · fuera de horario".into(),
                Why::App => "Navi · en silencio (usando un programa de la lista)".into(),
                Why::None => tip,
            };
        }
        a.tray.update(tint, &tip);
    });
}

// ───────────── Hotkeys ─────────────

/// Devuelve un aviso si el atajo no se pudo registrar.
fn register_pause_hotkey() -> Option<String> {
    let (hwnd, spec) = app(|a| (a.hwnd, a.cfg.hotkey_pause.clone()))?;
    unsafe { UnregisterHotKey(hwnd, HK_PAUSE) };
    match parse_hotkey(&spec) {
        Some((m, vk)) if unsafe { RegisterHotKey(hwnd, HK_PAUSE, m, vk) } != 0 => None,
        _ => {
            stats::log("hotkey_error", &spec);
            Some(format!("el atajo {spec} no está disponible"))
        }
    }
}

/// Los atajos de respuesta solo existen mientras el overlay está visible.
fn set_answer_keys(on: bool) {
    let Some((hwnd, active, mods)) = app(|a| (a.hwnd, a.answer_keys, a.cfg.key_modifiers.clone())) else {
        return;
    };
    let keys = [(HK_LEFT, "Left"), (HK_RIGHT, "Right"), (HK_UP, "Up"), (HK_DOWN, "Down")];
    // Ya registrados y se piden de nuevo (p. ej. repetición de alarma): nada que hacer.
    if on && active {
        return;
    }
    unsafe {
        if active {
            for (id, _) in &keys {
                UnregisterHotKey(hwnd, *id);
            }
        }
        if on {
            let Some(m) = parse_mods(&mods) else { return };
            let mut failed = Vec::new();
            for (id, k) in &keys {
                match parse_key(k) {
                    Some(vk) if RegisterHotKey(hwnd, *id, m, vk) != 0 => {}
                    _ => failed.push(format!("{mods}+{k}")),
                }
            }
            if !failed.is_empty() {
                stats::log("hotkey_error", &failed.join(" "));
            }
        }
    }
    app(|a| a.answer_keys = on);
}

fn on_hotkey(id: i32) {
    let now = now_ms();
    match id {
        HK_PAUSE => {
            let acts = app(|a| {
                if a.engine.is_paused() {
                    a.engine.resume(now)
                } else {
                    a.engine.pause(now, Some(HOTKEY_PAUSE_MIN * 60_000))
                }
            });
            if let Some(acts) = acts {
                apply(acts);
                let paused = app(|a| (a.engine.is_paused(), a.cfg.hotkey_pause.clone()));
                if let Some((p, hk)) = paused {
                    if p {
                        notice("Navi en pausa", &format!("{HOTKEY_PAUSE_MIN} min. {hk} para reanudar."));
                    } else {
                        notice("Navi reanudada", "¡A enfocarse!");
                    }
                }
            }
        }
        // En un aviso (sin botones), mod + cualquier flecha lo cierra directo.
        HK_LEFT | HK_RIGHT | HK_UP | HK_DOWN if overlay::is_visible() && !overlay::has_options() => {
            close_local();
        }
        // Mod + flecha: entra al globo del hada (o, si ya estás dentro, mueve la selección).
        HK_LEFT => {
            overlay::engage(-1);
        }
        HK_RIGHT => {
            overlay::engage(1);
        }
        HK_UP | HK_DOWN => {
            overlay::engage(0);
        }
        _ => {}
    }
}

fn answer(idx: usize) {
    let now = now_ms();
    let acts = app(|a| {
        let kind = a.prompt?;
        let ans = *options(kind).get(idx)?;
        Some(a.engine.answer(now, ans))
    })
    .flatten();
    if let Some(acts) = acts {
        apply(acts);
    }
}

// ───────────── Menú de bandeja ─────────────

fn ms_until_tomorrow_6am() -> u64 {
    let t = signals::local_time();
    let now_s = t.wHour as u64 * 3600 + t.wMinute as u64 * 60 + t.wSecond as u64;
    let target = 6 * 3600;
    let diff = if now_s < target { target - now_s } else { 24 * 3600 - now_s + target };
    diff * 1000
}

fn show_menu() {
    let Some((hwnd, status, summary, paused)) =
        app(|a| (a.hwnd, a.tray_status(), a.today.summary(), a.engine.is_paused()))
    else {
        return;
    };
    let autostart = autostart::is_enabled();
    unsafe {
        let menu = CreatePopupMenu();
        let pause = CreatePopupMenu();
        let add = |m: HMENU, flags: u32, id: usize, text: &str| {
            let w = wide(text);
            AppendMenuW(m, flags, id, w.as_ptr());
        };
        add(menu, MF_STRING | MF_GRAYED, 0, &status);
        add(menu, MF_STRING | MF_GRAYED, 0, &summary);
        add(menu, MF_SEPARATOR, 0, "");
        add(pause, MF_STRING, CMD_PAUSE_15, "15 minutos");
        add(pause, MF_STRING, CMD_PAUSE_30, "30 minutos");
        add(pause, MF_STRING, CMD_PAUSE_60, "1 hora");
        add(pause, MF_STRING, CMD_PAUSE_120, "2 horas");
        add(pause, MF_STRING, CMD_PAUSE_TOMORROW, "Hasta mañana (6:00)");
        add(pause, MF_STRING, CMD_PAUSE_FOREVER, "Hasta que la reanude");
        add(menu, MF_POPUP, pause as usize, "Pausar Navi");
        if paused {
            add(menu, MF_STRING, CMD_RESUME, "Reanudar");
        }
        add(menu, MF_STRING, CMD_CHECKIN, "Check-in ahora");
        add(menu, MF_STRING, CMD_BREAK, "Tomar pausa corta");
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, MF_STRING, CMD_SETTINGS, "Configuración…");
        add(menu, MF_STRING, CMD_OPEN_CONFIG, "Abrir archivo de configuración");
        add(menu, MF_STRING, CMD_RELOAD, "Recargar configuración");
        add(menu, MF_STRING, CMD_OPEN_STATS, "Abrir registro (events.csv)");
        add(menu, MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED }, CMD_AUTOSTART, "Iniciar con Windows");
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, MF_STRING, CMD_EXIT, "Salir");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        // TPM_RETURNCMD: el bucle modal termina antes de procesar el comando (sin reentradas).
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, core::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu); // destruye también el submenú
        if cmd != 0 {
            on_command(cmd as usize, autostart);
        }
    }
}

impl App {
    fn tray_status(&self) -> String {
        let s = self.engine.status(now_ms());
        if self.engine.suppressed && matches!(self.engine.mode, Mode::Active) {
            let why = match self.sampler.why {
                Why::Media => "estás viendo algo",
                Why::Fullscreen => "pantalla completa",
                Why::OutOfHours => "fuera de horario",
                Why::App => "usando un programa de la lista",
                Why::None => "",
            };
            return format!("Navi · en silencio ({why})");
        }
        s
    }
}

fn on_command(cmd: usize, autostart_on: bool) {
    let now = now_ms();
    let pause_for = |min: Option<u64>| app(|a| a.engine.pause(now, min.map(|m| m * 60_000)));
    let acts = match cmd {
        CMD_PAUSE_15 => pause_for(Some(15)),
        CMD_PAUSE_30 => pause_for(Some(30)),
        CMD_PAUSE_60 => pause_for(Some(60)),
        CMD_PAUSE_120 => pause_for(Some(120)),
        CMD_PAUSE_TOMORROW => app(|a| a.engine.pause(now, Some(ms_until_tomorrow_6am()))),
        CMD_PAUSE_FOREVER => pause_for(None),
        CMD_RESUME => app(|a| a.engine.resume(now)),
        CMD_CHECKIN => app(|a| a.engine.checkin_now(now)),
        CMD_BREAK => app(|a| a.engine.start_break(now)),
        CMD_OPEN_CONFIG => {
            config::load(); // asegura que exista
            tray::open(&config::path());
            None
        }
        CMD_SETTINGS => {
            open_settings();
            None
        }
        CMD_RELOAD => {
            reload_config(false);
            None
        }
        CMD_OPEN_STATS => {
            if !stats::path().exists() {
                stats::log("inicio", "");
            }
            tray::open(&stats::path());
            None
        }
        CMD_AUTOSTART => {
            autostart::set(!autostart_on);
            None
        }
        CMD_EXIT => {
            unsafe { PostQuitMessage(0) };
            None
        }
        _ => None,
    };
    if let Some(a) = acts {
        apply(a);
    }
    refresh_tray();
}

/// `quiet`: sin la notificación de "recargada" (al guardar desde la ventana de configuración).
fn reload_config(quiet: bool) {
    let (cfg, mut warnings) = config::load();
    let color = cfg.fairy.style().color;
    let fairy_warning = load_fairy(&cfg);
    let fairy_key = (cfg.fairy, cfg.fairy_png.clone());
    app(|a| {
        a.engine.set_timing(cfg.timing());
        a.engine.texts = cfg.texts.clone();
        a.cfg = cfg;
        a.tray.set_color(color);
        a.fairy_loaded = fairy_key;
    });
    if let Some(w) = fairy_warning {
        warnings.push(w);
    }
    warnings.extend(register_pause_hotkey());
    if overlay::is_visible() {
        set_answer_keys(false);
        set_answer_keys(true);
    }
    if !warnings.is_empty() {
        info("Revisa la configuración", &warnings.join(" · "));
    } else if quiet {
        info("Configuración guardada", "Navi ya usa tus cambios.");
    } else {
        info("Configuración recargada", "Listo.");
    }
    refresh_tray();
}

// ───────────── Ventana principal (oculta) ─────────────

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TICK_TIMER => {
            // Avisos y vistas previas se cierran solos.
            let now = now_ms();
            if app(|a| a.local_until.is_some_and(|t| now >= t)).unwrap_or(false) {
                close_local();
            }
            // Con la sesión bloqueada el motor no corre (nadie para avisarle). Al volver,
            // el hueco se trata como una suspensión: sin "¡Volviste!", solo el saludo.
            let acts = app(|a| {
                if a.locked {
                    return Vec::new();
                }
                let sig = a.sampler.sample(&a.cfg);
                a.engine.tick(now_ms(), sig)
            });
            if let Some(acts) = acts {
                apply(acts);
            }
            if app(|a| core::mem::take(&mut a.welcome_pending)).unwrap_or(false) {
                welcome();
            }
            0
        }
        WM_WTSSESSION_CHANGE => {
            match wp as u32 {
                WTS_SESSION_LOCK => {
                    app(|a| a.locked = true);
                }
                WTS_SESSION_UNLOCK | WTS_SESSION_LOGON => {
                    app(|a| {
                        a.locked = false;
                        a.welcome_pending = true;
                    });
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            on_hotkey(wp as i32);
            0
        }
        overlay::WM_OVERLAY => {
            let local = app(|a| a.local_until.is_some()).unwrap_or(false);
            match wp {
                overlay::OV_SETTINGS => open_settings(),
                overlay::OV_ANSWER | overlay::OV_DISMISS if local => close_local(),
                overlay::OV_ANSWER => answer(lp as usize),
                overlay::OV_DISMISS => {
                    if let Some(acts) = app(|a| a.engine.dismiss(now_ms())) {
                        apply(acts);
                    }
                }
                _ => {}
            }
            0
        }
        WM_OPEN_SETTINGS => {
            open_settings();
            0
        }
        settings::WM_SETTINGS => {
            match wp {
                settings::SET_SAVED => reload_config(true),
                settings::SET_PREVIEW if lp != 0 => {
                    let c = *Box::from_raw(lp as *mut Config);
                    let warning = load_fairy(&c);
                    // Recordar lo cargado (aunque falle) para poder volver a la hada guardada al cerrar.
                    app(|a| a.fairy_loaded = (c.fairy, c.fairy_png.clone()));
                    match warning {
                        Some(w) => notice("Revisa tu hada", &w),
                        None => preview(&c),
                    }
                }
                _ => {}
            }
            0
        }
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_CONTEXTMENU || ev == NIN_SELECT || ev == NIN_KEYSELECT {
                show_menu();
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            if app(|a| a.taskbar_created).is_some_and(|m| m != 0 && m == msg) {
                // El Explorador se reinició: volver a poner el ícono.
                app(|a| a.tray.add());
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}
