//! Lectura de señales del sistema: inactividad, gamepad, audio/video y estado de Windows.
//! Todo es sondeo barato una vez por segundo.

use crate::audio::{self, Endpoint, ExeCache, Kind, Rules};
use crate::config::{in_hours, Config};
use crate::engine::Signals;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};

pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn local_time() -> SYSTEMTIME {
    unsafe {
        let mut st: SYSTEMTIME = core::mem::zeroed();
        GetLocalTime(&mut st);
        st
    }
}

/// Por qué está en silencio (para el tooltip/estadísticas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    None,
    Media,
    Fullscreen,
    OutOfHours,
}

/// Duración durante la cual el audio se atribuye a la campanita de Navi (respaldo por si
/// no se pueden leer las sesiones de audio por proceso).
const OWN_SOUND_MS: u64 = 3_000;
/// Cada cuánto se vuelven a leer los títulos de las ventanas del navegador.
const BROWSER_RECHECK_MS: u64 = 2_000;

pub struct Sampler {
    pads: [Pad; 4],
    last_pad_activity: u64,
    endpoint: Option<Endpoint>,
    endpoint_retry_at: u64,
    endpoint_refresh_at: u64,
    exes: ExeCache,
    browser_video: Option<(u64, bool)>,
    last_media_at: Option<u64>,
    own_sound_until: u64,
    own_pid: u32,
    pub why: Why,
}

#[derive(Clone, Copy, Default)]
struct Pad {
    connected: bool,
    packet: u32,
    next_probe: u64,
}

impl Sampler {
    pub fn new() -> Self {
        Sampler {
            pads: [Pad::default(); 4],
            last_pad_activity: 0,
            endpoint: None,
            endpoint_retry_at: 0,
            endpoint_refresh_at: 0,
            exes: ExeCache::default(),
            browser_video: None,
            last_media_at: None,
            own_sound_until: 0,
            own_pid: audio::own_pid(),
            why: Why::None,
        }
    }

    /// Llamar justo al reproducir el sonido de Navi, para que no se silencie a sí misma.
    pub fn own_sound_played(&mut self) {
        self.own_sound_until = now_ms() + OWN_SOUND_MS;
    }

    pub fn sample(&mut self, cfg: &Config) -> Signals {
        let now = now_ms();
        let mut idle = os_idle_ms(now);
        if cfg.gamepad_counts_as_activity {
            self.poll_pads(now);
            if self.last_pad_activity > 0 {
                idle = idle.min(now.saturating_sub(self.last_pad_activity));
            }
        }

        self.why = Why::None;
        if let Some(h) = cfg.active_hours {
            let st = local_time();
            if !in_hours(h, st.wHour as u32 * 60 + st.wMinute as u32) {
                self.why = Why::OutOfHours;
            }
        }
        if self.why == Why::None && cfg.suppress_on_fullscreen && windows_busy() {
            self.why = Why::Fullscreen;
        }
        if self.why == Why::None && cfg.suppress_on_audio {
            if self.media_playing(now, cfg) {
                self.last_media_at = Some(now);
            }
            if let Some(t) = self.last_media_at {
                if now.saturating_sub(t) <= (cfg.audio_hold_sec * 1000.0) as u64 {
                    self.why = Why::Media;
                }
            }
        }

        Signals { idle_ms: idle, suppressed: self.why != Why::None }
    }

    fn poll_pads(&mut self, now: u64) {
        for (i, p) in self.pads.iter_mut().enumerate() {
            // Sondear un slot desconectado es relativamente caro: solo cada 5 s.
            if !p.connected && now < p.next_probe {
                continue;
            }
            let mut st: XINPUT_STATE = unsafe { core::mem::zeroed() };
            let r = unsafe { XInputGetState(i as u32, &mut st) };
            if r == 0 {
                if p.connected && st.dwPacketNumber != p.packet {
                    self.last_pad_activity = now;
                }
                p.connected = true;
                p.packet = st.dwPacketNumber;
            } else {
                p.connected = false;
                p.next_probe = now + 5_000;
            }
        }
    }

    fn endpoint(&mut self, now: u64) -> Option<&Endpoint> {
        // Re-adquirir el dispositivo por defecto cada 30 s (cambio a audífonos, etc.).
        if self.endpoint.is_some() && now >= self.endpoint_refresh_at {
            self.endpoint = None;
        }
        if self.endpoint.is_none() && now >= self.endpoint_retry_at {
            self.endpoint = Endpoint::new();
            self.endpoint_refresh_at = now + 30_000;
            if self.endpoint.is_none() {
                self.endpoint_retry_at = now + 10_000;
            }
        }
        self.endpoint.as_ref()
    }

    /// ¿Hay algo "para ver" sonando (video, juego, llamada), y no solo música?
    fn media_playing(&mut self, now: u64, cfg: &Config) -> bool {
        let thr = cfg.audio_peak_threshold;
        let Some(ep) = self.endpoint(now) else { return false };
        // Compuerta barata: si el dispositivo está en silencio, no hay nada que revisar.
        match ep.peak() {
            Some(p) if p > thr => {}
            Some(_) => return false,
            None => {
                self.endpoint = None;
                return false;
            }
        }
        let Some(pids) = ep.audible_sessions(thr) else {
            // Sin acceso a las sesiones: comportamiento simple (cualquier audio cuenta).
            return now >= self.own_sound_until;
        };
        let rules = &cfg.audio_rules;
        let mut browser_audible = false;
        for pid in pids {
            if pid == self.own_pid {
                continue; // la campanita de Navi
            }
            let exe = self.exes.get(pid, now).unwrap_or_default();
            match rules.kind_of(&exe) {
                Kind::Ignore => {}
                Kind::Quiet => return true,
                Kind::Browser => browser_audible = true,
            }
        }
        browser_audible && self.browser_shows_video(now, rules)
    }

    fn browser_shows_video(&mut self, now: u64, rules: &Rules) -> bool {
        if let Some((at, v)) = self.browser_video {
            if now.saturating_sub(at) < BROWSER_RECHECK_MS {
                return v;
            }
        }
        let titles = audio::window_titles_of(&rules.browser_apps, &mut self.exes, now);
        let v = titles.iter().any(|t| rules.title_is_video(t));
        self.browser_video = Some((now, v));
        v
    }
}

fn os_idle_ms(now: u64) -> u64 {
    let mut lii = LASTINPUTINFO { cbSize: core::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut lii) } == 0 {
        return 0;
    }
    // dwTime es un tick de 32 bits; comparamos con los 32 bits bajos (maneja el wrap de 49 días).
    (now as u32).wrapping_sub(lii.dwTime) as u64
}

fn windows_busy() -> bool {
    let mut st = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut st) };
    hr >= 0
        && matches!(st, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE | QUNS_QUIET_TIME)
}
