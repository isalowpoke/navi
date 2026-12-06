//! Registro de eventos en %APPDATA%\navi\events.csv y resumen del día para el menú.

use crate::config;
use crate::signals::local_time;
use std::io::Write;
use std::path::PathBuf;

pub fn path() -> PathBuf {
    config::dir().join("events.csv")
}

pub fn log(event: &str, detail: &str) {
    let p = path();
    let new = !p.exists();
    let _ = std::fs::create_dir_all(config::dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        if new {
            let _ = writeln!(f, "fecha,hora,evento,detalle");
        }
        let t = local_time();
        let _ = writeln!(
            f,
            "{:04}-{:02}-{:02},{:02}:{:02}:{:02},{},{}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, event, detail
        );
    }
}

/// Contadores del día en memoria (se reinician al cambiar la fecha).
#[derive(Default)]
pub struct Today {
    day: (u16, u16, u16),
    pub alarms: u32,
    pub distracted: u32,
    pub focused: u32,
    pub breaks: u32,
}

impl Today {
    pub fn record(&mut self, event: &str, detail: &str) {
        let t = local_time();
        let day = (t.wYear, t.wMonth, t.wDay);
        if day != self.day {
            *self = Today { day, ..Default::default() };
        }
        match event {
            "alarma" if detail == "1" => self.alarms += 1,
            "descanso" => self.breaks += 1,
            "respuesta" if detail.ends_with(":distraido") => self.distracted += 1,
            "respuesta" if detail.ends_with(":enfocado") || detail.ends_with(":pensando") => self.focused += 1,
            _ => {}
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "Hoy: {} alarmas · {} distracciones · {} enfocado · {} pausas",
            self.alarms, self.distracted, self.focused, self.breaks
        )
    }
}
