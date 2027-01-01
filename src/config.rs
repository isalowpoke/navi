//! Configuración en %APPDATA%\navi\config.toml.
//! Formato: subconjunto simple de TOML (`clave = valor`, comentarios con `#`), parseado a mano
//! para no añadir dependencias. La ventana de configuración lo reescribe completo con `save`.

use crate::audio::{list, Rules};
use crate::engine::{Texts, Timing};
use crate::fairy::Fairy;
use crate::sound;
use std::fmt::Write as _;
use std::path::PathBuf;

const MUSIC_APPS: &str = "spotify.exe, applemusic.exe, itunes.exe, deezer.exe, tidal.exe, amazon music.exe, \
foobar2000.exe, aimp.exe, musicbee.exe, winamp.exe, youtube music.exe, ytmdesktop.exe";
const BROWSER_APPS: &str = "chrome.exe, msedge.exe, firefox.exe, brave.exe, opera.exe, vivaldi.exe, arc.exe, zen.exe";
const VIDEO_WORDS: &str = "YouTube, Netflix, Twitch, Prime Video, Disney+, HBO, Crunchyroll, Vimeo, Plex, Jellyfin, Kick, Apple TV, Paramount+, Star+, ViX";
const MUSIC_WORDS: &str = "YouTube Music, Spotify, SoundCloud, Deezer, Apple Music, Tidal, Amazon Music, Bandcamp";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub idle_threshold_min: f64,
    pub alarm_repeat_sec: f64,
    pub alarm_max_repeats: u32,
    pub checkins: bool,
    pub checkin_every_min: f64,
    pub checkin_jitter_min: f64,
    pub prompt_timeout_sec: f64,
    pub break_min: f64,
    /// Segundos que se ve un aviso (globo sin botones) antes de cerrarse solo.
    pub notice_sec: f64,
    pub answer_guard_ms: u64,

    pub suppress_on_audio: bool,
    pub audio_peak_threshold: f32,
    pub audio_hold_sec: f64,
    /// Qué apps de audio silencian a Navi (música no, video sí).
    pub audio_rules: Rules,
    pub suppress_on_fullscreen: bool,
    /// Programas que silencian a Navi mientras son la ventana en primer plano.
    pub quiet_apps: Vec<String>,
    pub gamepad_counts_as_activity: bool,
    /// "08:00-23:00" o vacío.
    pub active_hours: Option<(u32, u32)>,

    pub sound: bool,
    /// Usar el sonido de la hada elegida en vez de `sound_preset`.
    pub sound_by_fairy: bool,
    /// Sonido integrado (índice en `sound::PRESETS`).
    pub sound_preset: u8,
    /// Volumen en %, 0–100.
    pub sound_volume: u8,
    pub sound_file: String,
    /// Saludo del hada al iniciar sesión / desbloquear.
    pub welcome: bool,
    /// Minutos mínimos entre saludos.
    pub welcome_gap_min: f64,
    pub overlay_position: Position,

    /// Qué hada flota en pantalla.
    pub fairy: Fairy,
    /// PNG con fondo transparente y cuadros cuadrados, uno al lado del otro (vacío = hada dibujada).
    pub fairy_png: String,
    /// Cuadros por segundo de la animación propia (1–60).
    pub fairy_fps: f64,

    /// Modificadores que, junto con cualquier flecha, te meten al globo del hada.
    pub key_modifiers: String,
    pub hotkey_pause: String,

    /// Mensajes y textos de botones.
    pub texts: Texts,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    TopCenter,
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Position {
    /// En el orden en que aparecen en la ventana de configuración.
    pub const ALL: [Position; 6] = [
        Position::TopCenter,
        Position::Center,
        Position::TopLeft,
        Position::TopRight,
        Position::BottomLeft,
        Position::BottomRight,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Position::TopCenter => "top-center",
            Position::Center => "center",
            Position::TopLeft => "top-left",
            Position::TopRight => "top-right",
            Position::BottomLeft => "bottom-left",
            Position::BottomRight => "bottom-right",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Position::TopCenter => "Arriba al centro",
            Position::Center => "Centro de la pantalla",
            Position::TopLeft => "Arriba a la izquierda",
            Position::TopRight => "Arriba a la derecha",
            Position::BottomLeft => "Abajo a la izquierda",
            Position::BottomRight => "Abajo a la derecha",
        }
    }

    fn from_key(k: &str) -> Option<Position> {
        Position::ALL.into_iter().find(|p| p.key() == k)
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            idle_threshold_min: 5.0,
            alarm_repeat_sec: 60.0,
            alarm_max_repeats: 3,
            checkins: true,
            checkin_every_min: 35.0,
            checkin_jitter_min: 5.0,
            prompt_timeout_sec: 45.0,
            break_min: 5.0,
            notice_sec: 15.0,
            answer_guard_ms: 800,
            suppress_on_audio: true,
            audio_peak_threshold: 0.01,
            audio_hold_sec: 15.0,
            audio_rules: Rules {
                music_apps: list(MUSIC_APPS),
                browser_apps: list(BROWSER_APPS),
                video_words: list(VIDEO_WORDS),
                music_words: list(MUSIC_WORDS),
            },
            suppress_on_fullscreen: true,
            quiet_apps: Vec::new(),
            gamepad_counts_as_activity: true,
            active_hours: None,
            sound: true,
            sound_by_fairy: true,
            sound_preset: 0,
            sound_volume: 100,
            sound_file: String::new(),
            welcome: true,
            welcome_gap_min: 30.0,
            overlay_position: Position::TopCenter,
            fairy: Fairy::default(),
            fairy_png: String::new(),
            fairy_fps: 12.0,
            key_modifiers: "Ctrl+Shift".into(),
            hotkey_pause: "Ctrl+Alt+N".into(),
            texts: Texts::default(),
        }
    }
}

/// Texto entre comillas apto para el parser (sin escapes): las comillas internas se vuelven tipográficas.
fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "”").replace(['\r', '\n'], " "))
}

fn join(v: &[String]) -> String {
    q(&v.join(", "))
}

fn hours(h: Option<(u32, u32)>) -> String {
    match h {
        Some((a, b)) => format!("\"{:02}:{:02}-{:02}:{:02}\"", a / 60, a % 60, b / 60, b % 60),
        None => "\"\"".into(),
    }
}

/// Genera el archivo completo (comentado) con los valores de `c`.
pub fn render(c: &Config) -> String {
    let r = &c.audio_rules;
    let mut s = format!(
        r#"# ─────────────────────────────────────────────
#  Navi · configuración
#  Lo más cómodo: clic en ⋯ en el globo del hada (o "Configuración…" en el ícono).
#  Si editas a mano: clic derecho en el ícono → "Recargar configuración".
# ─────────────────────────────────────────────

# ── Alarma por inactividad ──
# Minutos sin teclado/mouse/gamepad para que Navi diga "¡Hey, escucha!"
idle_threshold_min = {idle}
# Cada cuánto repite la alarma (segundos) y cuántas veces en total
alarm_repeat_sec = {rep}
alarm_max_repeats = {reps}

# ── Check-ins periódicos ──
checkins = {ck}
# Cada cuántos minutos de uso activo pregunta "¿sigues enfocado?" (± jitter aleatorio)
checkin_every_min = {cke}
checkin_jitter_min = {ckj}
# Segundos que el globo espera respuesta antes de ocultarse
prompt_timeout_sec = {pto}
# Duración de la pausa corta cuando respondes "cansado"
break_min = {brk}
# Segundos que se ven los avisos (p. ej. "Pausa corta") antes de cerrarse solos
notice_sec = {ntc}

# ── Silencio automático ──
# Si estás VIENDO algo con sonido (video, juego, llamada) no cuenta como inactividad.
# La música NO silencia a Navi: puedes trabajar con música y te sigue cuidando.
suppress_on_audio = {soa}
audio_peak_threshold = {apt}
# Apps de música: su audio se ignora
music_apps = {music}
# Navegadores: su audio silencia solo si alguna ventana muestra un sitio de video (y no uno de música)
browser_apps = {browsers}
video_title_words = {vwords}
music_title_words = {mwords}
# Cualquier otra app con sonido (VLC, juegos, Discord...) sí silencia
# Segundos que se mantiene el silencio después de que el audio se detiene
audio_hold_sec = {ahs}
# Juegos en pantalla completa, presentaciones, modo "no molestar" de Windows
suppress_on_fullscreen = {sof}
# Programas que silencian a Navi mientras los usas (en primer plano), separados por coma
quiet_apps = {quiet}
# Mover el control/gamepad cuenta como actividad
gamepad_counts_as_activity = {gp}
# Horario en que Navi está activo (vacío = siempre). Ej: "08:00-23:00"
active_hours = {hours}

# ── Avisos ──
sound = {snd}
# Usar el sonido del hada elegida (Navi, Taya o Tael). Si es false, suena sound_preset.
sound_by_fairy = {sbf}
# Sonido integrado: 0 Campanita · 1 Destello · 2 Gota · 3 Arpa · 4 Taya · 5 Tael
sound_preset = {preset}
# Volumen de Navi en % (0-100)
sound_volume = {vol}
# WAV propio opcional (vacío = sonido integrado)
sound_file = {file}
# Saludo del hada al entrar a Windows o desbloquear, y minutos mínimos entre saludos
welcome = {welcome}
welcome_gap_min = {wgap}

# ── Hada ──
# navi (azul) | taya (amarilla) | tael (morado) | custom (tu PNG)
fairy = "{fairy}"
# PNG con fondo transparente y cuadros cuadrados uno al lado del otro (ancho = alto × cuadros)
fairy_png = {png}
# Cuadros por segundo de la animación propia
fairy_fps = {fps}
# Dónde flota el hada: top-center | center | top-left | top-right | bottom-left | bottom-right
overlay_position = "{pos}"

# ── Atajos de teclado ──
# Mientras el hada está visible, <key_modifiers> + cualquier flecha te mete a su globo.
# Ya dentro: ← → para moverte, Enter para confirmar, Esc para cerrar.
# Al responder, el foco vuelve a la ventana donde estabas.
key_modifiers = {mods}
# Milisegundos tras aparecer el overlay en los que se ignora cualquier respuesta (anti-impulso)
answer_guard_ms = {guard}
# Pausar / reanudar Navi desde cualquier lugar
hotkey_pause = {hk}

# ── Mensajes y botones ──
# Variables: {{min}} minutos · {{n}} número de alarma · {{max}} total de alarmas
"#,
        idle = c.idle_threshold_min,
        rep = c.alarm_repeat_sec,
        reps = c.alarm_max_repeats,
        ck = c.checkins,
        cke = c.checkin_every_min,
        ckj = c.checkin_jitter_min,
        pto = c.prompt_timeout_sec,
        brk = c.break_min,
        ntc = c.notice_sec,
        soa = c.suppress_on_audio,
        apt = c.audio_peak_threshold,
        music = join(&r.music_apps),
        browsers = join(&r.browser_apps),
        vwords = join(&r.video_words),
        mwords = join(&r.music_words),
        ahs = c.audio_hold_sec,
        sof = c.suppress_on_fullscreen,
        quiet = join(&c.quiet_apps),
        gp = c.gamepad_counts_as_activity,
        hours = hours(c.active_hours),
        snd = c.sound,
        sbf = c.sound_by_fairy,
        preset = c.sound_preset,
        vol = c.sound_volume,
        file = q(&c.sound_file),
        welcome = c.welcome,
        wgap = c.welcome_gap_min,
        fairy = c.fairy.key(),
        png = q(&c.fairy_png),
        fps = c.fairy_fps,
        pos = c.overlay_position.key(),
        mods = q(&c.key_modifiers),
        guard = c.answer_guard_ms,
        hk = q(&c.hotkey_pause),
    );
    for key in Texts::KEYS {
        let v = c.texts.get(key).map(String::as_str).unwrap_or("");
        let _ = writeln!(s, "{key} = {}", q(v));
    }
    s
}

pub fn default_file() -> String {
    render(&Config::default())
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("navi")
}

pub fn path() -> PathBuf {
    dir().join("config.toml")
}

/// Carga la config, creando el archivo por defecto si no existe. Devuelve también los avisos de parseo.
pub fn load() -> (Config, Vec<String>) {
    let p = path();
    if !p.exists() {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(&p, default_file());
    }
    match std::fs::read_to_string(&p) {
        Ok(s) => parse(&s),
        Err(e) => (Config::default(), vec![format!("no se pudo leer {}: {e}", p.display())]),
    }
}

/// Guarda la config completa (escribe a un temporal y lo renombra, para no dejar el archivo a medias).
pub fn save(c: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let tmp = dir().join("config.toml.tmp");
    std::fs::write(&tmp, render(c))?;
    std::fs::rename(&tmp, path())
}

pub fn parse(src: &str) -> (Config, Vec<String>) {
    let mut c = Config::default();
    let mut warn = Vec::new();
    for (i, raw) in src.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            warn.push(format!("línea {}: falta '='", i + 1));
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        let v = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(v);
        let ok = match k {
            "idle_threshold_min" => num(v, &mut c.idle_threshold_min),
            "alarm_repeat_sec" => num(v, &mut c.alarm_repeat_sec),
            "alarm_max_repeats" => num(v, &mut c.alarm_max_repeats),
            "checkins" => boolean(v, &mut c.checkins),
            "checkin_every_min" => num(v, &mut c.checkin_every_min),
            "checkin_jitter_min" => num(v, &mut c.checkin_jitter_min),
            "prompt_timeout_sec" => num(v, &mut c.prompt_timeout_sec),
            "break_min" => num(v, &mut c.break_min),
            "notice_sec" => num(v, &mut c.notice_sec),
            "answer_guard_ms" => num(v, &mut c.answer_guard_ms),
            "suppress_on_audio" => boolean(v, &mut c.suppress_on_audio),
            "audio_peak_threshold" => num(v, &mut c.audio_peak_threshold),
            "audio_hold_sec" => num(v, &mut c.audio_hold_sec),
            "music_apps" => set(&mut c.audio_rules.music_apps, list(v)),
            "browser_apps" => set(&mut c.audio_rules.browser_apps, list(v)),
            "video_title_words" => set(&mut c.audio_rules.video_words, list(v)),
            "music_title_words" => set(&mut c.audio_rules.music_words, list(v)),
            "suppress_on_fullscreen" => boolean(v, &mut c.suppress_on_fullscreen),
            "quiet_apps" => set(&mut c.quiet_apps, list(v)),
            "gamepad_counts_as_activity" => boolean(v, &mut c.gamepad_counts_as_activity),
            "active_hours" => {
                if v.is_empty() {
                    c.active_hours = None;
                    true
                } else if let Some(h) = parse_hours(v) {
                    c.active_hours = Some(h);
                    true
                } else {
                    false
                }
            }
            "sound" => boolean(v, &mut c.sound),
            "sound_by_fairy" => boolean(v, &mut c.sound_by_fairy),
            "sound_preset" => {
                let mut p = c.sound_preset;
                if num(v, &mut p) && (p as usize) < sound::PRESETS.len() {
                    c.sound_preset = p;
                    true
                } else {
                    false
                }
            }
            "sound_volume" => num(v, &mut c.sound_volume) && c.sound_volume <= 100,
            "sound_file" => set(&mut c.sound_file, v.to_string()),
            "welcome" => boolean(v, &mut c.welcome),
            "welcome_gap_min" => num(v, &mut c.welcome_gap_min),
            "fairy" => match Fairy::from_key(v) {
                Some(f) => set(&mut c.fairy, f),
                None => false,
            },
            "fairy_png" => set(&mut c.fairy_png, v.to_string()),
            "fairy_fps" => num(v, &mut c.fairy_fps) && c.fairy_fps > 0.0 && c.fairy_fps <= 60.0,
            // Ya no hay notificaciones de Windows: la clave vieja se ignora.
            "toast" => true,
            // `overlay_corner` era el nombre anterior; se acepta por compatibilidad.
            "overlay_position" | "overlay_corner" => match Position::from_key(v) {
                Some(p) => set(&mut c.overlay_position, p),
                None => false,
            },
            "key_modifiers" => set(&mut c.key_modifiers, v.to_string()),
            // Claves de versiones anteriores: se ignoran sin avisar.
            "key_prev" | "key_next" | "key_confirm" | "key_dismiss" => true,
            "hotkey_pause" => set(&mut c.hotkey_pause, v.to_string()),
            _ => match c.texts.get_mut(k) {
                Some(t) => set(t, v.to_string()),
                None => {
                    warn.push(format!("línea {}: clave desconocida '{k}'", i + 1));
                    continue;
                }
            },
        };
        if !ok {
            warn.push(format!("línea {}: valor inválido para '{k}': {v}", i + 1));
        }
    }
    c.sound_volume = c.sound_volume.min(100);
    (c, warn)
}

fn strip_comment(s: &str) -> &str {
    // Un '#' fuera de comillas inicia comentario.
    let mut in_q = false;
    for (i, ch) in s.char_indices() {
        match ch {
            '"' => in_q = !in_q,
            '#' if !in_q => return &s[..i],
            _ => {}
        }
    }
    s
}

fn set<T>(dst: &mut T, v: T) -> bool {
    *dst = v;
    true
}

fn num<T: std::str::FromStr>(v: &str, dst: &mut T) -> bool {
    match v.parse() {
        Ok(x) => {
            *dst = x;
            true
        }
        Err(_) => false,
    }
}

fn boolean(v: &str, dst: &mut bool) -> bool {
    match v {
        "true" | "si" | "sí" | "1" => set(dst, true),
        "false" | "no" | "0" => set(dst, false),
        _ => false,
    }
}

/// "08:00-23:00" → minutos desde medianoche (inicio, fin).
pub fn parse_hours(v: &str) -> Option<(u32, u32)> {
    let (a, b) = v.split_once('-')?;
    Some((hm(a.trim())?, hm(b.trim())?))
}

fn hm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':').unwrap_or((s, "0"));
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// ¿El minuto del día `now_min` cae dentro del horario activo? Soporta rangos que cruzan medianoche.
pub fn in_hours(range: (u32, u32), now_min: u32) -> bool {
    let (a, b) = range;
    if a <= b {
        now_min >= a && now_min < b
    } else {
        now_min >= a || now_min < b
    }
}

fn ms(x: f64) -> u64 {
    if x.is_finite() && x > 0.0 {
        x as u64
    } else {
        0
    }
}

impl Config {
    pub fn timing(&self) -> Timing {
        Timing {
            idle_threshold_ms: ms(self.idle_threshold_min * 60_000.0).max(5_000),
            alarm_repeat_ms: ms(self.alarm_repeat_sec * 1_000.0).max(5_000),
            alarm_max_repeats: self.alarm_max_repeats.max(1),
            checkins: self.checkins,
            checkin_every_ms: ms(self.checkin_every_min * 60_000.0).max(60_000),
            checkin_jitter_ms: ms(self.checkin_jitter_min * 60_000.0),
            prompt_timeout_ms: ms(self.prompt_timeout_sec * 1_000.0).max(5_000),
            break_ms: ms(self.break_min * 60_000.0).max(60_000),
        }
    }

    /// Minutos de la pausa tal como los usa el motor (para el texto de los botones).
    pub fn break_minutes(&self) -> u64 {
        self.timing().break_ms / 60_000
    }

    pub fn welcome_gap_ms(&self) -> u64 {
        ms(self.welcome_gap_min * 60_000.0)
    }

    pub fn notice_ms(&self) -> u64 {
        ms(self.notice_sec * 1_000.0).max(2_000)
    }

    /// Sonido que debe sonar: el del hada elegida o el integrado de la config.
    pub fn effective_preset(&self) -> u8 {
        if self.sound_by_fairy {
            self.fairy.sound_preset()
        } else {
            self.sound_preset
        }
    }

    /// Cuadros por segundo de la animación propia, acotado a 1..=60.
    pub fn fairy_fps(&self) -> f32 {
        self.fairy_fps.clamp(1.0, 60.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_cleanly() {
        let (c, w) = parse(&default_file());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c, Config::default());
    }

    #[test]
    fn render_round_trips() {
        let mut c = Config::default();
        c.idle_threshold_min = 0.33;
        c.overlay_position = Position::BottomRight;
        c.sound_preset = 2;
        c.sound_by_fairy = false;
        c.sound_volume = 40;
        c.sound_file = r"C:\Users\yo\sonidos\hada #1.wav".into();
        c.fairy = Fairy::Taya;
        c.fairy_png = r"C:\x\mi hada #2.png".into();
        c.fairy_fps = 8.0;
        c.active_hours = Some((8 * 60, 23 * 60 + 30));
        c.quiet_apps = list("Juego.EXE, obs64.exe");
        c.texts.alarm_body = "¡Oye! {min} min # sin moverte".into();
        c.texts.btn_tired = "Uf, pausa".into();
        let (back, w) = parse(&render(&c));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back, c);
    }

    #[test]
    fn effective_preset_follows_fairy_or_manual() {
        let mut c = Config::default();
        c.fairy = Fairy::Tael;
        c.sound_by_fairy = true;
        assert_eq!(c.effective_preset(), 5);
        c.sound_by_fairy = false;
        c.sound_preset = 2;
        assert_eq!(c.effective_preset(), 2);
    }

    #[test]
    fn quotes_in_texts_survive() {
        let mut c = Config::default();
        c.texts.checkin_title = r#"Di "hola""#.into();
        let (back, w) = parse(&render(&c));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back.texts.checkin_title, "Di ”hola”");
    }

    #[test]
    fn parses_values_and_warns() {
        let (c, w) = parse("idle_threshold_min = 0.5 # rápido\nactive_hours = \"08:00-23:30\"\nfoo = 1\nsound = quizá\n");
        assert_eq!(c.idle_threshold_min, 0.5);
        assert_eq!(c.active_hours, Some((480, 1410)));
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn invalid_fairy_warns_and_keeps_navi() {
        let (c, w) = parse("fairy = dragon\n");
        assert_eq!(c.fairy, Fairy::Navi);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn hours_across_midnight() {
        assert!(in_hours((22 * 60, 2 * 60), 23 * 60));
        assert!(in_hours((22 * 60, 2 * 60), 60));
        assert!(!in_hours((22 * 60, 2 * 60), 12 * 60));
        assert!(in_hours((8 * 60, 23 * 60), 12 * 60));
    }
}
