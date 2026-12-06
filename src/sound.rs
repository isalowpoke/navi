//! Sonido de Navi: un tintineo de hada sintetizado al arrancar (original, sin assets externos).
//! Se reproduce con PlaySoundW desde memoria, así que no hacen falta archivos ni crates de audio.

use crate::win::wide;
use std::sync::OnceLock;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT};

static CHIME: OnceLock<Vec<u8>> = OnceLock::new();

pub fn play(custom_file: &str) {
    unsafe {
        if !custom_file.is_empty() {
            let w = wide(custom_file);
            if PlaySoundW(w.as_ptr(), core::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) != 0 {
                return;
            }
        }
        let wav = CHIME.get_or_init(build_chime);
        PlaySoundW(wav.as_ptr() as *const u16, core::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Dos frases cortas ascendentes tipo campanita: "¡hey!" + "¡escucha!".
fn build_chime() -> Vec<u8> {
    const RATE: u32 = 22_050;
    // (inicio s, frecuencia Hz, duración s)
    let notes: [(f32, f32, f32); 5] = [
        (0.00, 1318.5, 0.22), // E6
        (0.09, 1760.0, 0.30), // A6
        (0.34, 1567.98, 0.16), // G6
        (0.42, 1975.5, 0.16), // B6
        (0.50, 2637.0, 0.40), // E7
    ];
    let total = 0.95f32;
    let n = (RATE as f32 * total) as usize;
    let mut buf = vec![0f32; n];
    for &(start, f, dur) in &notes {
        let s0 = (start * RATE as f32) as usize;
        let len = (dur * RATE as f32) as usize;
        for i in 0..len {
            let idx = s0 + i;
            if idx >= n {
                break;
            }
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.005).min(1.0);
            let env = attack * (-t * 9.0).exp();
            let w = core::f32::consts::TAU * f * t;
            // Fundamental + armónicos suaves = timbre de campanita.
            let s = w.sin() + 0.35 * (2.0 * w).sin() + 0.12 * (3.01 * w).sin();
            buf[idx] += 0.22 * env * s;
        }
    }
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
    fn chime_is_valid_wav() {
        let w = super::build_chime();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        let len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
        assert_eq!(w.len(), 44 + len);
    }
}
