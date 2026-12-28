//! Réponse des manches : bornes, vitesse demandée et préréglages de chaque type de rates.
//!
//! Formules écrites d'après leur description publique, puis comparées à Betaflight par
//! `tests/reglages.rs`.

/// Vitesse que Betaflight ne dépasse jamais, °/s.
const MAX_DEG_S: f64 = 1998.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatesType {
    Betaflight,
    Raceflight,
    Kiss,
    Actual,
    Quick,
}

/// Force d'un préréglage, la même d'un type à l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Soft,
    Normal,
    Sharp,
}

/// Réglages d'un axe, dans les unités de Betaflight : leur sens dépend du type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisRates {
    pub rc_rate: u16,
    pub srate: u16,
    pub expo: u16,
    /// Limite posée après la courbe, °/s : souvent bien plus que la vitesse demandée.
    pub limit: u16,
}

/// Axes dans l'ordre roulis, tangage, lacet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rates {
    pub kind: RatesType,
    pub axes: [AxisRates; 3],
}

impl RatesType {
    pub const ALL: [Self; 5] = [
        Self::Betaflight,
        Self::Raceflight,
        Self::Kiss,
        Self::Actual,
        Self::Quick,
    ];

    /// Nom dans Betaflight.
    pub fn name(self) -> &'static str {
        match self {
            Self::Betaflight => "BETAFLIGHT",
            Self::Raceflight => "RACEFLIGHT",
            Self::Kiss => "KISS",
            Self::Actual => "ACTUAL",
            Self::Quick => "QUICK",
        }
    }

    /// Plus grandes valeurs de `rc_rate`, `srate` et `expo`. Au-delà, Betaflight rabote sans
    /// prévenir.
    pub fn limits(self) -> [u16; 3] {
        match self {
            Self::Betaflight => [255, 100, 100],
            Self::Raceflight => [200, 255, 100],
            Self::Kiss => [255, 99, 100],
            Self::Actual => [200, 200, 100],
            Self::Quick => [255, 200, 100],
        }
    }
}

impl Rates {
    /// Environ 450, 670 et 900 °/s en butée [supposé] ; « normal » est proche du réglage
    /// d'origine de Betaflight.
    pub fn preset(kind: RatesType, preset: Preset) -> Self {
        let choices = match kind {
            RatesType::Betaflight | RatesType::Kiss => [[90, 60, 0], [100, 70, 0], [100, 78, 0]],
            RatesType::Raceflight => [[25, 80, 50], [37, 80, 50], [50, 80, 50]],
            RatesType::Actual => [[5, 45, 0], [7, 67, 0], [9, 90, 0]],
            RatesType::Quick => [[90, 45, 0], [100, 67, 0], [100, 90, 0]],
        };
        let [rc_rate, srate, expo] = choices[preset as usize];
        let axis = AxisRates {
            rc_rate,
            srate,
            expo,
            limit: MAX_DEG_S as u16,
        };
        Self {
            kind,
            axes: [axis; 3],
        }
    }

    /// Vitesse demandée en °/s, manche de -1 à 1. `axis` : roulis, tangage, lacet.
    pub fn deg_s(&self, axis: usize, stick: f64) -> f64 {
        let AxisRates {
            rc_rate,
            srate,
            expo,
            limit,
        } = self.axes[axis];
        let [rc, s, e] = [rc_rate, srate, expo].map(|v| f64::from(v) / 100.0);
        let x = stick.abs().min(1.0);
        let gain = |part: f64| 1.0 / (1.0 - part).clamp(0.01, 1.0);
        let speed = match self.kind {
            RatesType::Betaflight => {
                let rc = if rc > 2.0 {
                    rc + 14.54 * (rc - 2.0)
                } else {
                    rc
                };
                200.0 * rc * (x.powi(4) * e + x * (1.0 - e)) * gain(x * s)
            }
            RatesType::Kiss => 200.0 * rc * (x.powi(3) * e + x * (1.0 - e)) * gain(x * s),
            RatesType::Raceflight => {
                let curved = x * (1.0 + e * (x * x - 1.0));
                1000.0 * rc * curved * (1.0 + x * s)
            }
            RatesType::Actual => {
                let more = (s - rc).max(0.0);
                1000.0 * (rc * x + more * x * (x.powi(5) * e + x * (1.0 - e)))
            }
            RatesType::Quick => {
                let center = 200.0 * rc;
                let part = 1.0 - center / (1000.0 * s).max(center);
                let curved = x.powi(3) * e + x * (1.0 - e);
                center * x * gain(curved * part)
            }
        };
        speed.min(f64::from(limit)).copysign(stick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changer de type garde la même force ; les trois forces se distinguent.
    #[test]
    fn a_preset_feels_the_same_in_every_type() {
        for (preset, expected) in [
            (Preset::Soft, 450.0),
            (Preset::Normal, 670.0),
            (Preset::Sharp, 900.0),
        ] {
            for kind in RatesType::ALL {
                let rates = Rates::preset(kind, preset);
                let full = rates.deg_s(0, 1.0);
                assert!((full / expected - 1.0).abs() < 0.02, "{rates:?} : {full}");
                assert_eq!(rates.deg_s(0, -1.0), -full);
            }
        }
    }
}
