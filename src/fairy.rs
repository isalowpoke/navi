//! Las hadas: identidad, color y estilo de movimiento.
//! El dibujo vive en `overlay.rs`; aquí solo se describen.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fairy {
    #[default]
    Navi,
    Taya,
    Tael,
    Custom,
}

/// Cómo se ve y se mueve el hada.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub color: (u8, u8, u8),
    pub flap: f32,       // multiplicador de la velocidad del aleteo (Navi = 1.0)
    pub bob: f32,        // multiplicador de la amplitud de la flotación (Navi = 1.0)
    pub jitter: f32,     // temblor/inquietud extra 0..1 (Navi = 0)
    pub halo: f32,       // multiplicador del radio del halo (Navi = 1.0)
    pub halo_alpha: f32, // opacidad del halo exterior (Navi = 0.38)
    pub sparks: u32,     // destellos orbitando (Navi = 3)
}

impl Fairy {
    /// En el orden en que aparecen en la ventana de configuración.
    pub const ALL: [Fairy; 4] = [Fairy::Navi, Fairy::Taya, Fairy::Tael, Fairy::Custom];

    pub fn key(self) -> &'static str {
        match self {
            Fairy::Navi => "navi",
            Fairy::Taya => "taya",
            Fairy::Tael => "tael",
            Fairy::Custom => "custom",
        }
    }

    /// Nombre visible para la persona.
    #[allow(dead_code)] // lo usará el selector de hadas
    pub fn label(self) -> &'static str {
        match self {
            Fairy::Navi => "Navi",
            Fairy::Taya => "Taya",
            Fairy::Tael => "Tael",
            Fairy::Custom => "Mi animación",
        }
    }

    pub fn from_key(k: &str) -> Option<Fairy> {
        Fairy::ALL.into_iter().find(|f| f.key() == k)
    }

    /// Sonido integrado que le corresponde (índice en `sound::PRESETS`).
    pub fn sound_preset(self) -> u8 {
        match self {
            Fairy::Taya => 4,
            Fairy::Tael => 5,
            // Navi y Custom usan la campanita.
            Fairy::Navi | Fairy::Custom => 0,
        }
    }

    pub fn style(self) -> Style {
        match self {
            Fairy::Taya => Style {
                color: (255, 200, 60),
                flap: 1.45,
                bob: 1.25,
                jitter: 0.6,
                halo: 0.95,
                halo_alpha: 0.40,
                sparks: 4,
            },
            Fairy::Tael => Style {
                color: (130, 70, 200),
                flap: 0.7,
                bob: 0.8,
                jitter: 0.0,
                halo: 1.3,
                halo_alpha: 0.48,
                sparks: 2,
            },
            // Navi y Custom comparten el estilo de Navi:
            // Custom usa el borde del globo y este estilo si su PNG falla.
            Fairy::Navi | Fairy::Custom => Style {
                color: (110, 200, 255),
                flap: 1.0,
                bob: 1.0,
                jitter: 0.0,
                halo: 1.0,
                halo_alpha: 0.38,
                sparks: 3,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        for f in Fairy::ALL {
            assert_eq!(Fairy::from_key(f.key()), Some(f));
        }
    }

    #[test]
    fn taya_flaps_faster_than_navi_and_navi_than_tael() {
        let navi = Fairy::Navi.style();
        let taya = Fairy::Taya.style();
        let tael = Fairy::Tael.style();
        assert!(taya.flap > navi.flap);
        assert!(navi.flap > tael.flap);
    }
}
