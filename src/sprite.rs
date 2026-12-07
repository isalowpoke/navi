//! Hada propia: PNG con cuadros cuadrados en fila, cargado con WIC.
//! WIC a mano (vtables), igual que `audio.rs`: esta compilación de windows-sys no trae los tipos de WIC.

use crate::audio::{method, release};
use crate::win::wide;
use core::ffi::c_void;
use core::ptr::null_mut;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// Cada cuadro: `size * size` píxeles, BGRA premultiplicado (0xAARRGGBB).
pub struct Sprite {
    pub size: i32,
    pub frames: Vec<Vec<u32>>,
}

// GUIDs de wincodec.h.
const CLSID_WIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
const IID_IWIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xec5ec8a9_c395_4314_9c77_54d7a935ff70);
const GUID_WICPIXELFORMAT_32BPP_PBGRA: GUID = GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc910);

// Valores de los enums de wincodec.h.
const WIC_DECODE_ON_DEMAND: i32 = 0;
const WIC_DITHER_NONE: i32 = 0;
const WIC_PALETTE_CUSTOM: i32 = 0;

/// Tope de píxeles de origen (4096 × 4096).
const MAX_PIXELS: u64 = 4096 * 4096;

/// Descuenta la columna de cada cuadro y lo escala a `size × size`.
fn frame_count(w: u32, h: u32) -> Result<usize, String> {
    if w == 0 || h == 0 {
        return Err("la imagen está vacía".into());
    }
    if w % h != 0 {
        return Err("el ancho debe ser múltiplo del alto".into());
    }
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("la imagen es demasiado grande".into());
    }
    Ok((w / h) as usize)
}

/// Interpolación bilineal sobre valores premultiplicados (canal por canal).
fn scale_bilinear(src: &[u32], sw: usize, sh: usize, dst: usize) -> Vec<u32> {
    if dst == 0 || sw == 0 || sh == 0 || src.len() < sw * sh {
        return Vec::new();
    }
    let lerp = |a: f32, b: f32, t: f32| (a + (b - a) * t).round() as u32;
    let mut out = vec![0u32; dst * dst];
    for y in 0..dst {
        let fy = ((y as f32 + 0.5) * sh as f32 / dst as f32 - 0.5).max(0.0);
        let y0 = fy as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        for x in 0..dst {
            let fx = ((x as f32 + 0.5) * sw as f32 / dst as f32 - 0.5).max(0.0);
            let x0 = fx as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let tx = fx - x0 as f32;
            let (p00, p10, p01, p11) = (src[y0 * sw + x0], src[y0 * sw + x1], src[y1 * sw + x0], src[y1 * sw + x1]);
            let ch = |shift: u32| {
                let top = lerp(((p00 >> shift) & 0xFF) as f32, ((p10 >> shift) & 0xFF) as f32, tx);
                let bot = lerp(((p01 >> shift) & 0xFF) as f32, ((p11 >> shift) & 0xFF) as f32, tx);
                lerp(top as f32, bot as f32, ty)
            };
            out[y * dst + x] = ch(24) << 24 | ch(16) << 16 | ch(8) << 8 | ch(0);
        }
    }
    out
}

/// Carga el PNG y devuelve sus cuadros ya escalados a `size × size`.
pub fn load(path: &str, size: i32) -> Result<Sprite, String> {
    if size <= 0 {
        return Err("tamaño inválido".into());
    }
    if !std::path::Path::new(path).exists() {
        return Err("no se encontró el archivo".into());
    }
    let src = read_pixels(path)?;
    let (w, h) = src.size;
    let count = frame_count(w, h)?;
    let (fw, fh) = (h as usize, h as usize);
    let mut frames = Vec::with_capacity(count);
    for k in 0..count {
        let mut frame = vec![0u32; fw * fh];
        for y in 0..fh {
            let from = y * w as usize + k * fw;
            frame[y * fw..(y + 1) * fw].copy_from_slice(&src.px[from..from + fw]);
        }
        frames.push(scale_bilinear(&frame, fw, fh, size as usize));
    }
    Ok(Sprite { size, frames })
}

struct Pixels {
    size: (u32, u32),
    px: Vec<u32>,
}

/// Decodifica el PNG a BGRA premultiplicado con WIC.
fn read_pixels(path: &str) -> Result<Pixels, String> {
    let path = wide(path);
    unsafe {
        let mut factory: *mut c_void = null_mut();
        let hr = CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, null_mut(), CLSCTX_INPROC_SERVER, &IID_IWIC_IMAGING_FACTORY, &mut factory);
        if hr < 0 || factory.is_null() {
            return Err("no se pudo abrir el PNG".into());
        }

        let create_decoder: unsafe extern "system" fn(*mut c_void, *const u16, *const GUID, u32, i32, *mut *mut c_void) -> HRESULT = method(factory, 3);
        let mut decoder = null_mut();
        let hr = create_decoder(factory, path.as_ptr(), core::ptr::null(), GENERIC_READ, WIC_DECODE_ON_DEMAND, &mut decoder);
        if hr < 0 || decoder.is_null() {
            release(factory);
            return Err("no se pudo leer el PNG".into());
        }

        let create_converter: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT = method(factory, 10);
        let mut converter = null_mut();
        let hr = create_converter(factory, &mut converter);
        release(factory);
        if hr < 0 || converter.is_null() {
            release(decoder);
            return Err("no se pudo preparar el PNG".into());
        }

        let get_frame: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT = method(decoder, 13);
        let mut frame = null_mut();
        let hr = get_frame(decoder, 0, &mut frame);
        release(decoder);
        if hr < 0 || frame.is_null() {
            release(converter);
            return Err("el PNG no tiene imagen".into());
        }

        let init: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, i32, *mut c_void, f64, i32) -> HRESULT = method(converter, 8);
        let hr = init(converter, frame, &GUID_WICPIXELFORMAT_32BPP_PBGRA, WIC_DITHER_NONE, null_mut(), 0.0, WIC_PALETTE_CUSTOM);
        release(frame);
        if hr < 0 {
            release(converter);
            return Err("no se pudo convertir el PNG".into());
        }

        let get_size: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> HRESULT = method(converter, 3);
        let (mut w, mut h) = (0u32, 0u32);
        if get_size(converter, &mut w, &mut h) < 0 {
            release(converter);
            return Err("no se pudo medir el PNG".into());
        }
        if let Err(e) = frame_count(w, h) {
            release(converter);
            return Err(e);
        }

        let mut px = vec![0u32; (w as usize) * (h as usize)];
        let copy: unsafe extern "system" fn(*mut c_void, *const c_void, u32, u32, *mut u8) -> HRESULT = method(converter, 7);
        let stride = w * 4;
        let hr = copy(converter, core::ptr::null(), stride, stride * h, px.as_mut_ptr() as *mut u8);
        release(converter);
        if hr < 0 {
            return Err("no se pudieron leer los píxeles".into());
        }
        Ok(Pixels { size: (w, h), px })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_count_rules() {
        assert_eq!(frame_count(1024, 128), Ok(8));
        assert!(frame_count(100, 30).is_err());
        assert_eq!(frame_count(128, 128), Ok(1));
    }

    #[test]
    fn solid_color_survives_scaling() {
        let c = 0xFF_33_66_99u32;
        let out = scale_bilinear(&[c; 4], 2, 2, 4);
        assert!(out.iter().all(|&p| p == c));
    }

    #[test]
    fn one_pixel_fills_all() {
        let c = 0xFF_80_40_20u32;
        let out = scale_bilinear(&[c], 1, 1, 4);
        assert_eq!(out.len(), 16);
        assert!(out.iter().all(|&p| p == c));
    }
}
