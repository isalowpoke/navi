//! Configuración en %APPDATA%\navi\config.toml.
//! Formato: subconjunto simple de TOML (`clave = valor`, comentarios con `#`), parseado a mano
//! para no añadir dependencias.

use crate::audio::{list, Rules};
use crate::engine::Timing;

const MUSIC_APPS: &str = "spotify.exe, applemusic.exe, itunes.exe, deezer.exe, tidal.exe, amazon music.exe, \
foobar2000.exe, aimp.exe, musicbee.exe, winamp.exe, youtube music.exe, ytmdesktop.exe";
const BROWSER_APPS: &str = "chrome.exe, msedge.exe, firefox.exe, brave.exe, opera.exe, vivaldi.exe, arc.exe, zen.exe";
const VIDEO_WORDS: &str = "YouTube, Netflix, Twitch, Prime Video, Disney+, HBO, Crunchyroll, Vimeo, Plex, Jellyfin, Kick, Apple TV, Paramount+, Star+, ViX";
const MUSIC_WORDS: &str = "YouTube Music, Spotify, SoundCloud, Deezer, Apple Music, Tidal, Amazon Music, Bandcamp";
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub idle_threshold_min: f64,
    pub alarm_repeat_sec: f64,
    pub alarm_max_repeats: u32,
    pub checkins: bool,
    pub checkin_every_min: f64,
    pub checkin_jitter_min: f64,
    pub prompt_timeout_sec: f64,
    pub break_min: f64,
    pub answer_guard_ms: u64,

    pub suppress_on_audio: bool,
    pub audio_peak_threshold: f32,
    pub audio_hold_sec: f64,
    /// Qué apps de audio silencian a Navi (música no, video sí).
    pub audio_rules: Rules,
    pub suppress_on_fullscreen: bool,
    pub gamepad_counts_as_activity: bool,
    /// "08:00-23:00" o vacío.
    pub active_hours: Option<(u32, u32)>,

    pub sound: bool,
    pub sound_file: String,
    pub toast: bool,
    pub overlay_position: Position,

    /// Modificadores que, junto con cualquier flecha, te meten al globo del hada.
    pub key_modifiers: String,
    pub hotkey_pause: String,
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
            gamepad_counts_as_activity: true,
            active_hours: None,
            sound: true,
            sound_file: String::new(),
            toast: true,
            overlay_position: Position::TopCenter,
            key_modifiers: "Ctrl+Shift".into(),
            hotkey_pause: "Ctrl+Alt+N".into(),
        }
    }
}

pub const DEFAULT_FILE: &str = r#"# ─────────────────────────────────────────────
#  Navi · configuración
#  Después de editar: clic derecho en el ícono → "Recargar configuración"
# ─────────────────────────────────────────────

# ── Alarma por inactividad ──
# Minutos sin teclado/mouse/gamepad para que Navi diga "¡Hey, escucha!"
idle_threshold_min = 5
# Cada cuánto repite la alarma (segundos) y cuántas veces en total
alarm_repeat_sec = 60
alarm_max_repeats = 3

# ── Check-ins periódicos ──
checkins = true
# Cada cuántos minutos de uso activo pregunta "¿sigues enfocado?" (± jitter aleatorio)
checkin_every_min = 35
checkin_jitter_min = 5
# Segundos que el overlay espera respuesta antes de ocultarse
prompt_timeout_sec = 45
# Duración de la pausa corta cuando respondes "cansado"
break_min = 5

# ── Silencio automático ──
# Si estás VIENDO algo con sonido (video, juego, llamada) no cuenta como inactividad.
# La música NO silencia a Navi: puedes trabajar con música y te sigue cuidando.
suppress_on_audio = true
audio_peak_threshold = 0.01
# Apps de música: su audio se ignora
music_apps = "spotify.exe, applemusic.exe, itunes.exe, deezer.exe, tidal.exe, amazon music.exe, foobar2000.exe, aimp.exe, musicbee.exe, winamp.exe, youtube music.exe, ytmdesktop.exe"
# Navegadores: su audio silencia solo si alguna ventana muestra un sitio de video (y no uno de música)
browser_apps = "chrome.exe, msedge.exe, firefox.exe, brave.exe, opera.exe, vivaldi.exe, arc.exe, zen.exe"
video_title_words = "YouTube, Netflix, Twitch, Prime Video, Disney+, HBO, Crunchyroll, Vimeo, Plex, Jellyfin, Kick, Apple TV, Paramount+, Star+, ViX"
music_title_words = "YouTube Music, Spotify, SoundCloud, Deezer, Apple Music, Tidal, Amazon Music, Bandcamp"
# Cualquier otra app con sonido (VLC, juegos, Discord...) sí silencia
# Segundos que se mantiene el silencio después de que el audio se detiene
audio_hold_sec = 15
# Juegos en pantalla completa, presentaciones, modo "no molestar" de Windows
suppress_on_fullscreen = true
# Mover el control/gamepad cuenta como actividad
gamepad_counts_as_activity = true
# Horario en que Navi está activo (vacío = siempre). Ej: "08:00-23:00"
active_hours = ""

# ── Avisos ──
sound = true
# WAV propio opcional (vacío = sonido integrado de Navi)
sound_file = ""
# Notificación de Windows además del hada (solo en la alarma de inactividad y avisos de pausa)
toast = true
# Dónde flota el hada: top-center | center | top-left | top-right | bottom-left | bottom-right
overlay_position = "top-center"

# ── Atajos de teclado ──
# Mientras el hada está visible, <key_modifiers> + cualquier flecha te mete a su globo.
# Ya dentro: ← → para moverte, Enter para confirmar, Esc para cerrar.
# Al responder, el foco vuelve a la ventana donde estabas.
key_modifiers = "Ctrl+Shift"
# Milisegundos tras aparecer el overlay en los que se ignora cualquier respuesta (anti-impulso)
answer_guard_ms = 800
# Pausar / reanudar Navi desde cualquier lugar
hotkey_pause = "Ctrl+Alt+N"
"#;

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
        let _ = std::fs::write(&p, DEFAULT_FILE);
    }
    match std::fs::read_to_string(&p) {
        Ok(s) => parse(&s),
        Err(e) => (Config::default(), vec![format!("no se pudo leer {}: {e}", p.display())]),
    }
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
        let v = v.trim().trim_matches('"').trim();
        let ok = match k {
            "idle_threshold_min" => num(v, &mut c.idle_threshold_min),
            "alarm_repeat_sec" => num(v, &mut c.alarm_repeat_sec),
            "alarm_max_repeats" => num(v, &mut c.alarm_max_repeats),
            "checkins" => boolean(v, &mut c.checkins),
            "checkin_every_min" => num(v, &mut c.checkin_every_min),
            "checkin_jitter_min" => num(v, &mut c.checkin_jitter_min),
            "prompt_timeout_sec" => num(v, &mut c.prompt_timeout_sec),
            "break_min" => num(v, &mut c.break_min),
            "answer_guard_ms" => num(v, &mut c.answer_guard_ms),
            "suppress_on_audio" => boolean(v, &mut c.suppress_on_audio),
            "audio_peak_threshold" => num(v, &mut c.audio_peak_threshold),
            "audio_hold_sec" => num(v, &mut c.audio_hold_sec),
            "music_apps" => set(&mut c.audio_rules.music_apps, list(v)),
            "browser_apps" => set(&mut c.audio_rules.browser_apps, list(v)),
            "video_title_words" => set(&mut c.audio_rules.video_words, list(v)),
            "music_title_words" => set(&mut c.audio_rules.music_words, list(v)),
            "suppress_on_fullscreen" => boolean(v, &mut c.suppress_on_fullscreen),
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
            "sound_file" => {
                c.sound_file = v.to_string();
                true
            }
            "toast" => boolean(v, &mut c.toast),
            // `overlay_corner` era el nombre anterior; se acepta por compatibilidad.
            "overlay_position" | "overlay_corner" => match v {
                "top-center" => set(&mut c.overlay_position, Position::TopCenter),
                "center" => set(&mut c.overlay_position, Position::Center),
                "top-left" => set(&mut c.overlay_position, Position::TopLeft),
                "top-right" => set(&mut c.overlay_position, Position::TopRight),
                "bottom-left" => set(&mut c.overlay_position, Position::BottomLeft),
                "bottom-right" => set(&mut c.overlay_position, Position::BottomRight),
                _ => false,
            },
            "key_modifiers" => {
                c.key_modifiers = v.to_string();
                true
            }
            // Claves de versiones anteriores: se ignoran sin avisar.
            "key_prev" | "key_next" | "key_confirm" | "key_dismiss" => true,
            "hotkey_pause" => {
                c.hotkey_pause = v.to_string();
                true
            }
            _ => {
                warn.push(format!("línea {}: clave desconocida '{k}'", i + 1));
                continue;
            }
        };
        if !ok {
            warn.push(format!("línea {}: valor inválido para '{k}': {v}", i + 1));
        }
    }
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
fn parse_hours(v: &str) -> Option<(u32, u32)> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_cleanly() {
        let (c, w) = parse(DEFAULT_FILE);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.idle_threshold_min, 5.0);
        assert_eq!(c.alarm_max_repeats, 3);
        assert_eq!(c.overlay_position, Position::TopCenter);
        assert_eq!(c.key_modifiers, "Ctrl+Shift");
        assert_eq!(c.active_hours, None);
    }

    #[test]
    fn parses_values_and_warns() {
        let (c, w) = parse("idle_threshold_min = 0.5 # rápido\nactive_hours = \"08:00-23:30\"\nfoo = 1\nsound = quizá\n");
        assert_eq!(c.idle_threshold_min, 0.5);
        assert_eq!(c.active_hours, Some((480, 1410)));
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn hours_across_midnight() {
        assert!(in_hours((22 * 60, 2 * 60), 23 * 60));
        assert!(in_hours((22 * 60, 2 * 60), 60));
        assert!(!in_hours((22 * 60, 2 * 60), 12 * 60));
        assert!(in_hours((8 * 60, 23 * 60), 12 * 60));
    }
}
