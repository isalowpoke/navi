//! Lógica pura de Navi: máquina de estados sin dependencias del sistema operativo.
//! Todo el tiempo se maneja en milisegundos monotónicos (`now`), lo que permite testear con un reloj falso.

/// Tipo de pregunta que muestra el overlay.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PromptKind {
    /// Alarma por inactividad / regreso después de estar inactivo.
    Idle,
    /// Check-in periódico mientras estás activo.
    CheckIn,
    /// Terminó la pausa corta.
    BreakOver,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Focused,
    Distracted,
    Tired,
    Thinking,
    Back,
    MoreBreak,
}

impl Answer {
    pub fn code(self) -> &'static str {
        match self {
            Answer::Focused => "enfocado",
            Answer::Distracted => "distraido",
            Answer::Tired => "cansado",
            Answer::Thinking => "pensando",
            Answer::Back => "volvi",
            Answer::MoreBreak => "mas_pausa",
        }
    }
}

/// Opciones de respuesta para cada tipo de pregunta (en orden: 1, 2, 3).
pub fn options(kind: PromptKind) -> &'static [(Answer, &'static str)] {
    match kind {
        PromptKind::Idle => &[
            (Answer::Distracted, "Me distraje"),
            (Answer::Tired, "Cansado: pausa"),
            (Answer::Thinking, "Pensando"),
        ],
        PromptKind::CheckIn => &[
            (Answer::Focused, "Enfocado"),
            (Answer::Distracted, "Me distraje"),
            (Answer::Tired, "Cansado: pausa"),
        ],
        PromptKind::BreakOver => &[(Answer::Back, "¡Vamos!"), (Answer::MoreBreak, "5 min más")],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    ShowPrompt { kind: PromptKind, title: String, body: String },
    HidePrompt,
    Sound,
    Toast { title: String, body: String },
    Log { event: &'static str, detail: String },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Active,
    /// Alarma de inactividad sonando; `count` = cuántas veces ya sonó.
    Alarm { count: u32, next_at: u64, since: u64 },
    /// Ya sonó todas las veces: asumimos que te fuiste. Silencio hasta que vuelva el input.
    Away { since: u64 },
    /// Overlay con pregunta visible esperando respuesta.
    Asking { kind: PromptKind, shown_at: u64 },
    Break { until: u64 },
    /// Pausa manual; `None` = hasta que reanudes.
    Paused { until: Option<u64> },
}

#[derive(Clone, Debug)]
pub struct Timing {
    pub idle_threshold_ms: u64,
    pub alarm_repeat_ms: u64,
    pub alarm_max_repeats: u32,
    pub checkins: bool,
    pub checkin_every_ms: u64,
    pub checkin_jitter_ms: u64,
    pub prompt_timeout_ms: u64,
    pub break_ms: u64,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            idle_threshold_ms: 5 * 60_000,
            alarm_repeat_ms: 60_000,
            alarm_max_repeats: 3,
            checkins: true,
            checkin_every_ms: 35 * 60_000,
            checkin_jitter_ms: 5 * 60_000,
            prompt_timeout_ms: 45_000,
            break_ms: 5 * 60_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    /// Milisegundos desde el último input (teclado, mouse o gamepad).
    pub idle_ms: u64,
    /// Hay algo que justifica no molestar (audio, pantalla completa, fuera de horario...).
    pub suppressed: bool,
}

/// Input con menos de este tiempo de inactividad cuenta como "volviste".
const RETURN_IDLE_MS: u64 = 3_000;
/// Saltos de reloj mayores a esto se tratan como suspensión/hibernación.
const SLEEP_GAP_MS: u64 = 60_000;

pub struct Engine {
    pub t: Timing,
    pub mode: Mode,
    pub suppressed: bool,
    last_tick: Option<u64>,
    active_ms: u64,
    next_checkin_ms: u64,
    rng: u64,
}

impl Engine {
    pub fn new(t: Timing, seed: u64) -> Self {
        let mut e = Engine {
            t,
            mode: Mode::Active,
            suppressed: false,
            last_tick: None,
            active_ms: 0,
            next_checkin_ms: 0,
            rng: seed | 1,
        };
        e.reset_checkin();
        e
    }

    fn rand(&mut self) -> u64 {
        // xorshift64
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn reset_checkin(&mut self) {
        self.active_ms = 0;
        let j = self.t.checkin_jitter_ms;
        let base = self.t.checkin_every_ms;
        self.next_checkin_ms = if j == 0 {
            base
        } else {
            let off = self.rand() % (2 * j + 1);
            (base + off).saturating_sub(j).max(60_000)
        };
    }

    /// Minutos de foco activo acumulados desde el último check-in.
    pub fn active_min(&self) -> u64 {
        self.active_ms / 60_000
    }

    pub fn next_checkin_in_min(&self) -> u64 {
        self.next_checkin_ms.saturating_sub(self.active_ms).div_ceil(60_000)
    }

    pub fn tick(&mut self, now: u64, sig: Signals) -> Vec<Action> {
        let mut out = Vec::new();
        let dt = match self.last_tick {
            Some(prev) => now.saturating_sub(prev),
            None => 0,
        };
        self.last_tick = Some(now);
        self.suppressed = sig.suppressed;

        // El equipo estuvo suspendido: no tiene sentido alarmar por ese hueco.
        if dt > SLEEP_GAP_MS {
            if matches!(self.mode, Mode::Alarm { .. } | Mode::Away { .. } | Mode::Asking { .. }) {
                out.push(Action::HidePrompt);
                self.mode = Mode::Active;
            }
            out.push(Action::Log { event: "suspension", detail: format!("{}", dt / 60_000) });
            self.reset_checkin();
            return out;
        }

        match self.mode {
            Mode::Paused { until } => {
                if let Some(u) = until {
                    if now >= u {
                        self.mode = Mode::Active;
                        self.reset_checkin();
                        out.push(Action::Toast {
                            title: "Navi está de vuelta".into(),
                            body: "Terminó la pausa manual. ¡A enfocarse!".into(),
                        });
                        out.push(Action::Log { event: "pausa_fin", detail: String::new() });
                    }
                }
            }
            Mode::Break { until } => {
                if now >= until {
                    self.reset_checkin();
                    self.mode = Mode::Asking { kind: PromptKind::BreakOver, shown_at: now };
                    out.push(Action::Sound);
                    out.push(Action::ShowPrompt {
                        kind: PromptKind::BreakOver,
                        title: "¡Se acabó la pausa!".into(),
                        body: "¿Volvemos al foco?".into(),
                    });
                    out.push(Action::Log { event: "descanso_fin", detail: String::new() });
                }
            }
            Mode::Away { since } => {
                if sig.idle_ms < RETURN_IDLE_MS {
                    let mins = now.saturating_sub(since) / 60_000;
                    self.mode = Mode::Asking { kind: PromptKind::Idle, shown_at: now };
                    out.push(Action::ShowPrompt {
                        kind: PromptKind::Idle,
                        title: "¡Volviste!".into(),
                        body: "¿Qué pasó mientras no estabas?".into(),
                    });
                    out.push(Action::Log { event: "regreso", detail: format!("{mins}") });
                }
            }
            Mode::Alarm { count, next_at, since } => {
                if sig.idle_ms < RETURN_IDLE_MS {
                    // Volvió el input: dejamos de sonar y preguntamos qué pasó.
                    self.mode = Mode::Asking { kind: PromptKind::Idle, shown_at: now };
                    out.push(Action::ShowPrompt {
                        kind: PromptKind::Idle,
                        title: "¡Ahí estás!".into(),
                        body: "¿Qué pasó?".into(),
                    });
                    out.push(Action::Log { event: "alarma_atendida", detail: format!("{count}") });
                } else if sig.suppressed {
                    // Empezó un video/juego: no era distracción, cancelamos.
                    self.mode = Mode::Active;
                    out.push(Action::HidePrompt);
                    out.push(Action::Log { event: "alarma_suprimida", detail: String::new() });
                } else if now >= next_at {
                    if count < self.t.alarm_max_repeats {
                        let n = count + 1;
                        self.mode = Mode::Alarm { count: n, next_at: now + self.t.alarm_repeat_ms, since };
                        out.extend(self.alarm_actions(n, sig.idle_ms));
                    } else {
                        self.mode = Mode::Away { since };
                        out.push(Action::HidePrompt);
                        out.push(Action::Log { event: "ausente", detail: String::new() });
                    }
                }
            }
            Mode::Asking { kind, shown_at } => {
                if now.saturating_sub(shown_at) >= self.t.prompt_timeout_ms {
                    out.push(Action::HidePrompt);
                    out.push(Action::Log { event: "ignorado", detail: kind_code(kind).into() });
                    self.mode = Mode::Active;
                    if kind != PromptKind::Idle {
                        self.reset_checkin();
                    }
                }
            }
            Mode::Active => {
                if sig.suppressed {
                    // Contadores congelados.
                } else if sig.idle_ms >= self.t.idle_threshold_ms {
                    self.mode = Mode::Alarm { count: 1, next_at: now + self.t.alarm_repeat_ms, since: now };
                    out.extend(self.alarm_actions(1, sig.idle_ms));
                } else {
                    self.active_ms += dt;
                    if self.t.checkins && self.active_ms >= self.next_checkin_ms {
                        out.extend(self.start_checkin(now));
                    }
                }
            }
        }
        out
    }

    fn alarm_actions(&self, n: u32, idle_ms: u64) -> Vec<Action> {
        let mins = idle_ms / 60_000;
        let body = format!(
            "Llevas {mins} min sin actividad. ¿Sigues ahí? ({n}/{})",
            self.t.alarm_max_repeats
        );
        vec![
            Action::Sound,
            Action::ShowPrompt { kind: PromptKind::Idle, title: "¡Hey, escucha!".into(), body: body.clone() },
            Action::Toast { title: "¡Hey, escucha!".into(), body },
            Action::Log { event: "alarma", detail: format!("{n}") },
        ]
    }

    fn start_checkin(&mut self, now: u64) -> Vec<Action> {
        let mins = self.active_ms / 60_000;
        self.reset_checkin();
        self.mode = Mode::Asking { kind: PromptKind::CheckIn, shown_at: now };
        vec![
            Action::Sound,
            Action::ShowPrompt {
                kind: PromptKind::CheckIn,
                title: "¡Hey! Check-in".into(),
                body: format!("Llevas {mins} min en lo tuyo. ¿Sigues enfocado?"),
            },
            Action::Log { event: "checkin", detail: format!("{mins}") },
        ]
    }

    /// El usuario respondió en el overlay.
    pub fn answer(&mut self, now: u64, a: Answer) -> Vec<Action> {
        let kind = match self.mode {
            Mode::Asking { kind, .. } => kind,
            Mode::Alarm { .. } | Mode::Away { .. } => PromptKind::Idle,
            _ => return vec![Action::HidePrompt],
        };
        let mut out = vec![
            Action::HidePrompt,
            Action::Log { event: "respuesta", detail: format!("{}:{}", kind_code(kind), a.code()) },
        ];
        match a {
            Answer::Tired | Answer::MoreBreak => out.extend(self.start_break(now)),
            _ => {
                self.mode = Mode::Active;
                if kind != PromptKind::Idle {
                    self.reset_checkin();
                }
            }
        }
        out
    }

    /// Cerrar el overlay sin responder.
    pub fn dismiss(&mut self, _now: u64) -> Vec<Action> {
        let kind = match self.mode {
            Mode::Asking { kind, .. } => kind,
            Mode::Alarm { .. } | Mode::Away { .. } => PromptKind::Idle,
            _ => return vec![Action::HidePrompt],
        };
        self.mode = Mode::Active;
        if kind != PromptKind::Idle {
            self.reset_checkin();
        }
        vec![Action::HidePrompt, Action::Log { event: "descartado", detail: kind_code(kind).into() }]
    }

    pub fn start_break(&mut self, now: u64) -> Vec<Action> {
        self.mode = Mode::Break { until: now + self.t.break_ms };
        let mins = self.t.break_ms / 60_000;
        vec![
            Action::HidePrompt,
            Action::Toast {
                title: "Pausa corta".into(),
                body: format!("Levántate, estira, toma agua. Te aviso en {mins} min."),
            },
            Action::Log { event: "descanso", detail: format!("{mins}") },
        ]
    }

    pub fn pause(&mut self, now: u64, dur_ms: Option<u64>) -> Vec<Action> {
        self.mode = Mode::Paused { until: dur_ms.map(|d| now + d) };
        let detail = dur_ms.map(|d| format!("{}", d / 60_000)).unwrap_or_else(|| "indefinida".into());
        vec![Action::HidePrompt, Action::Log { event: "pausa", detail }]
    }

    pub fn resume(&mut self, _now: u64) -> Vec<Action> {
        self.mode = Mode::Active;
        self.reset_checkin();
        vec![Action::HidePrompt, Action::Log { event: "reanudar", detail: String::new() }]
    }

    pub fn checkin_now(&mut self, now: u64) -> Vec<Action> {
        self.start_checkin(now)
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.mode, Mode::Paused { .. })
    }

    /// Texto corto para el tooltip de la bandeja.
    pub fn status(&self, now: u64) -> String {
        match self.mode {
            Mode::Paused { until: Some(u) } => {
                format!("Navi · en pausa ({} min)", u.saturating_sub(now).div_ceil(60_000))
            }
            Mode::Paused { until: None } => "Navi · en pausa".into(),
            Mode::Break { until } => {
                format!("Navi · descanso ({} min)", until.saturating_sub(now).div_ceil(60_000))
            }
            Mode::Alarm { .. } => "Navi · ¡hey, escucha!".into(),
            Mode::Away { .. } => "Navi · ausente".into(),
            Mode::Asking { .. } => "Navi · esperando respuesta".into(),
            Mode::Active if self.suppressed => "Navi · en silencio (video/juego)".into(),
            Mode::Active if self.t.checkins => format!(
                "Navi · foco {} min · check-in en ~{} min",
                self.active_min(),
                self.next_checkin_in_min()
            ),
            Mode::Active => "Navi · vigilando".into(),
        }
    }
}

pub fn kind_code(k: PromptKind) -> &'static str {
    match k {
        PromptKind::Idle => "inactividad",
        PromptKind::CheckIn => "checkin",
        PromptKind::BreakOver => "fin_descanso",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Timing {
        Timing {
            idle_threshold_ms: 5 * 60_000,
            alarm_repeat_ms: 60_000,
            alarm_max_repeats: 3,
            checkins: true,
            checkin_every_ms: 30 * 60_000,
            checkin_jitter_ms: 0,
            prompt_timeout_ms: 30_000,
            break_ms: 5 * 60_000,
        }
    }

    /// Simula segundo a segundo. `idle_at(now)` da el idle en cada instante.
    fn run(e: &mut Engine, from: u64, to: u64, f: impl Fn(u64) -> Signals) -> Vec<Action> {
        let mut all = Vec::new();
        let mut now = from;
        while now <= to {
            all.extend(e.tick(now, f(now)));
            now += 1_000;
        }
        all
    }

    fn count_sounds(a: &[Action]) -> usize {
        a.iter().filter(|x| **x == Action::Sound).count()
    }

    #[test]
    fn alarm_fires_after_threshold_repeats_three_times_then_away() {
        let mut e = Engine::new(t(), 1);
        // Sin input desde t=0.
        let acts = run(&mut e, 0, 12 * 60_000, |now| Signals { idle_ms: now, suppressed: false });
        assert_eq!(count_sounds(&acts), 3, "debe sonar exactamente 3 veces");
        assert!(matches!(e.mode, Mode::Away { .. }));
    }

    #[test]
    fn no_alarm_before_threshold() {
        let mut e = Engine::new(t(), 1);
        let acts = run(&mut e, 0, 4 * 60_000, |now| Signals { idle_ms: now, suppressed: false });
        assert_eq!(count_sounds(&acts), 0);
        assert_eq!(e.mode, Mode::Active);
    }

    #[test]
    fn input_during_alarm_asks_what_happened() {
        let mut e = Engine::new(t(), 1);
        run(&mut e, 0, 5 * 60_000 + 10_000, |now| Signals { idle_ms: now, suppressed: false });
        assert!(matches!(e.mode, Mode::Alarm { count: 1, .. }));
        let acts = e.tick(5 * 60_000 + 11_000, Signals { idle_ms: 500, suppressed: false });
        assert!(matches!(e.mode, Mode::Asking { kind: PromptKind::Idle, .. }));
        assert!(acts.iter().any(|a| matches!(a, Action::ShowPrompt { kind: PromptKind::Idle, .. })));
        assert_eq!(count_sounds(&acts), 0);
    }

    #[test]
    fn return_from_away_shows_prompt() {
        let mut e = Engine::new(t(), 1);
        run(&mut e, 0, 12 * 60_000, |now| Signals { idle_ms: now, suppressed: false });
        assert!(matches!(e.mode, Mode::Away { .. }));
        e.tick(12 * 60_000 + 1_000, Signals { idle_ms: 100, suppressed: false });
        assert!(matches!(e.mode, Mode::Asking { kind: PromptKind::Idle, .. }));
    }

    #[test]
    fn suppression_freezes_idle_and_checkin() {
        let mut e = Engine::new(t(), 1);
        let acts = run(&mut e, 0, 60 * 60_000, |now| Signals { idle_ms: now, suppressed: true });
        assert!(acts.is_empty(), "{acts:?}");
        assert_eq!(e.active_min(), 0);
    }

    #[test]
    fn suppression_cancels_running_alarm() {
        let mut e = Engine::new(t(), 1);
        run(&mut e, 0, 5 * 60_000 + 5_000, |now| Signals { idle_ms: now, suppressed: false });
        assert!(matches!(e.mode, Mode::Alarm { .. }));
        let acts = e.tick(5 * 60_000 + 6_000, Signals { idle_ms: 5 * 60_000 + 6_000, suppressed: true });
        assert_eq!(e.mode, Mode::Active);
        assert!(acts.contains(&Action::HidePrompt));
    }

    #[test]
    fn checkin_after_active_time() {
        let mut e = Engine::new(t(), 1);
        // Siempre activo (idle 0).
        let acts = run(&mut e, 0, 31 * 60_000, |_| Signals { idle_ms: 0, suppressed: false });
        assert!(acts.iter().any(|a| matches!(a, Action::ShowPrompt { kind: PromptKind::CheckIn, .. })));
    }

    #[test]
    fn checkin_timeout_counts_as_ignored() {
        let mut e = Engine::new(t(), 1);
        e.tick(0, Signals::default());
        e.checkin_now(0);
        let acts = e.tick(31_000, Signals::default());
        assert_eq!(e.mode, Mode::Active);
        assert!(acts.iter().any(|a| matches!(a, Action::Log { event: "ignorado", .. })));
    }

    #[test]
    fn tired_answer_starts_break_and_break_ends_with_prompt() {
        let mut e = Engine::new(t(), 1);
        e.tick(0, Signals::default());
        e.checkin_now(0);
        e.answer(1_000, Answer::Tired);
        assert!(matches!(e.mode, Mode::Break { .. }));
        let acts = run(&mut e, 2_000, 5 * 60_000 + 2_000, |_| Signals { idle_ms: 400_000, suppressed: false });
        assert!(matches!(e.mode, Mode::Asking { kind: PromptKind::BreakOver, .. }));
        assert_eq!(count_sounds(&acts), 1, "durante el descanso no hay alarmas");
    }

    #[test]
    fn pause_expires() {
        let mut e = Engine::new(t(), 1);
        e.tick(0, Signals::default());
        e.pause(0, Some(15 * 60_000));
        let acts = run(&mut e, 1_000, 14 * 60_000, |now| Signals { idle_ms: now, suppressed: false });
        assert!(acts.is_empty());
        assert!(e.is_paused());
        let acts = run(&mut e, 14 * 60_000 + 1_000, 15 * 60_000 + 1_000, |_| Signals::default());
        assert_eq!(e.mode, Mode::Active);
        assert!(acts.iter().any(|a| matches!(a, Action::Toast { .. })));
    }

    #[test]
    fn indefinite_pause_never_expires() {
        let mut e = Engine::new(t(), 1);
        e.tick(0, Signals::default());
        e.pause(0, None);
        run(&mut e, 1_000, 3 * 3_600_000, |now| Signals { idle_ms: now, suppressed: false });
        assert!(e.is_paused());
    }

    #[test]
    fn sleep_gap_does_not_alarm() {
        let mut e = Engine::new(t(), 1);
        e.tick(0, Signals::default());
        let acts = e.tick(2 * 3_600_000, Signals { idle_ms: 2 * 3_600_000, suppressed: false });
        assert_eq!(count_sounds(&acts), 0);
        assert_eq!(e.mode, Mode::Active);
    }

    #[test]
    fn jitter_stays_in_range() {
        let mut tm = t();
        tm.checkin_jitter_ms = 5 * 60_000;
        for seed in 1..200 {
            let e = Engine::new(tm.clone(), seed);
            let n = e.next_checkin_ms;
            assert!((25 * 60_000..=35 * 60_000).contains(&n), "{n}");
        }
    }
}
