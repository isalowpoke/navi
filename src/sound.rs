//! Sonidos de Navi: tintineos de hada sintetizados (originales, sin assets externos).
//! Se reproducen con PlaySoundW desde memoria, así que no hacen falta archivos ni crates de audio.

use crate::win::wide;
use std::sync::OnceLock;
use windows_sys::Win32::Media::Audio::{
    waveOutSetVolume, PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT,
};

/// Nombres de los sonidos integrados, en orden de `sound_preset`.
pub const PRESETS: [&str; 6] = ["Campanita (Navi)", "Destello", "Gota", "Arpa suave", "Taya", "Tael"];

// Los buffers deben vivir mientras suenan (SND_ASYNC): se generan una vez y quedan estáticos.
static CACHE: [OnceLock<Vec<u8>>; 6] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

/// Reproduce el sonido de apertura: el archivo propio si existe, si no el integrado.
/// `volume` en % ajusta el volumen de Navi en el mezclador de Windows (también para el archivo).
pub fn play(preset: u8, volume: u8, custom_file: &str) {
    unsafe {
        let v = (volume.min(100) as u32 * 0xFFFF) / 100;
        waveOutSetVolume(core::ptr::null_mut(), v | (v << 16));
        if !custom_file.is_empty() {
            let w = wide(custom_file);
            if PlaySoundW(w.as_ptr(), core::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) != 0 {
                return;
            }
        }
        let i = (preset as usize).min(PRESETS.len() - 1);
        let wav = CACHE[i].get_or_init(|| build(i));
        PlaySoundW(wav.as_ptr() as *const u16, core::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// (inicio s, frecuencia Hz, duración s)
type Note = (f32, f32, f32);

const RATE: u32 = 22_050;

struct Voice {
    notes: &'static [Note],
    total: f32,
    /// Qué tan rápido se apaga cada nota.
    decay: f32,
    /// Peso de los armónicos (más = más brillante).
    bright: f32,
    /// Profundidad relativa del vibrato (0 = sin vibrato).
    vibrato: f32,
    /// Velocidad del vibrato en Hz.
    vib_rate: f32,
    /// Ganancia extra para que los presets graves no suenen débiles.
    gain: f32,
}

fn voice(preset: usize) -> Voice {
    match preset {
        // Arpegio rápido ascendente.
        1 => Voice {
            notes: &[(0.00, 1046.5, 0.18), (0.07, 1318.5, 0.18), (0.14, 1568.0, 0.18), (0.21, 2093.0, 0.45)],
            total: 0.75,
            decay: 8.0,
            bright: 0.5,
            vibrato: 0.0,
            vib_rate: 0.0,
            gain: 1.0,
        },
        2 => Voice {
            notes: &[(0.00, 1760.0, 0.20), (0.11, 1174.7, 0.40)],
            total: 0.6,
            decay: 11.0,
            bright: 0.15,
            vibrato: 0.0,
            vib_rate: 0.0,
            gain: 1.0,
        },
        3 => Voice {
            notes: &[(0.00, 880.0, 0.7), (0.12, 1108.7, 0.7), (0.24, 1318.5, 0.7), (0.36, 1760.0, 0.9)],
            total: 1.3,
            decay: 4.5,
            bright: 0.25,
            vibrato: 0.0,
            vib_rate: 0.0,
            gain: 1.0,
        },
        // Taya: trino rápido y luego dos notas ascendentes, brillante e inquieta.
        4 => Voice {
            notes: &[
                (0.000, 2093.0, 0.09),
                (0.045, 2349.3, 0.09),
                (0.090, 2093.0, 0.09),
                (0.135, 2349.3, 0.09),
                (0.180, 2093.0, 0.09),
                (0.225, 2349.3, 0.09),
                (0.315, 2637.0, 0.15),
                (0.465, 3136.0, 0.35),
            ],
            total: 0.95,
            decay: 10.0,
            bright: 0.45,
            vibrato: 0.0,
            vib_rate: 0.0,
            gain: 1.0,
        },
        // Tael: grave y suave, con un vibrato apenas perceptible.
        5 => Voice {
            notes: &[(0.00, 523.25, 0.55), (0.26, 392.0, 0.85)],
            total: 1.25,
            decay: 3.2,
            bright: 0.12,
            vibrato: 0.006,
            vib_rate: 5.5,
            gain: 1.4,
        },
        // La original: dos frases cortas ascendentes, "¡hey!" + "¡escucha!".
        _ => Voice {
            notes: &[
                (0.00, 1318.5, 0.22),  // E6
                (0.09, 1760.0, 0.30),  // A6
                (0.34, 1567.98, 0.16), // G6
                (0.42, 1975.5, 0.16),  // B6
                (0.50, 2637.0, 0.40),  // E7
            ],
            total: 0.95,
            decay: 9.0,
            bright: 0.35,
            vibrato: 0.0,
            vib_rate: 0.0,
            gain: 1.0,
        },
    }
}

/// Sintetiza el preset sin recortar, para poder comprobar que no satura.
fn synth(preset: usize) -> Vec<f32> {
    let v = voice(preset);
    let n = (RATE as f32 * v.total) as usize;
    let mut buf = vec![0f32; n];
    for &(start, f, dur) in v.notes {
        let s0 = (start * RATE as f32) as usize;
        let len = (dur * RATE as f32) as usize;
        for i in 0..len {
            let idx = s0 + i;
            if idx >= n {
                break;
            }
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.005).min(1.0);
            let env = attack * (-t * v.decay).exp();
            let w = core::f32::consts::TAU * f * t;
            // Con vibrato se modula la fase (no la frecuencia) para que el tono se mueva suave.
            let phase = if v.vibrato > 0.0 {
                w + (v.vibrato * f / v.vib_rate) * (core::f32::consts::TAU * v.vib_rate * t).sin()
            } else {
                w
            };
            // Fundamental + armónicos suaves = timbre de campanita.
            let s = phase.sin() + v.bright * (2.0 * phase).sin() + 0.12 * (3.01 * phase).sin();
            buf[idx] += 0.22 * v.gain * env * s;
        }
    }
    buf
}

fn build(preset: usize) -> Vec<u8> {
    let buf = synth(preset);
    let pcm: Vec<i16> = buf.iter().map(|x| (x.clamp(-1.0, 1.0) * 32_000.0) as i16).collect();
    wav_bytes(RATE, &pcm)
}

fn wav_bytes(rate: u32, pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); // tamaño del bloque fmt
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    v.extend_from_slice(&2u16.to_le_bytes()); // block align
    v.extend_from_slice(&16u16.to_le_bytes()); // bits por muestra
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn presets_are_valid_wav() {
        for p in 0..super::PRESETS.len() {
            let w = super::build(p);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(&w[8..12], b"WAVE");
            let len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
            assert_eq!(w.len(), 44 + len);
        }
    }

    #[test]
    fn presets_do_not_saturate() {
        for p in 0..super::PRESETS.len() {
            let s = super::synth(p);
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak <= 1.0, "el preset {p} satura: {peak}");
        }
    }
}
