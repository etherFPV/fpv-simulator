//! Vitesse de rotation demandée par les manches, d'après le fichier de réglages Betaflight.

const AXES: [&str; 3] = ["roll", "pitch", "yaw"];

#[derive(Clone)]
pub struct Rates {
    /// Un couple (sensibilité, super) par axe, ou les réglages d'usine.
    axes: Option<[[f64; 2]; 3]>,
    /// Inclinaison la plus forte du mode Angle, en degrés.
    pub angle_limit: f64,
}

/// Valeur d'une ligne « set nom = valeur ». `None` : valeur d'usine.
pub(crate) fn setting<'a>(settings: &'a str, name: &str) -> Option<&'a str> {
    let mut lines = settings.lines().filter_map(|l| l.strip_prefix("set "));
    lines.find_map(|l| {
        let (key, value) = l.split_once('=')?;
        (key.trim() == name).then(|| value.trim())
    })
}

impl Rates {
    pub fn read(settings: &str) -> Result<Self, String> {
        let get = |name: &str| setting(settings, name);
        // 60° : valeur d'usine.
        let angle_limit = get("angle_limit").map_or(Ok(60.0), str::parse);
        let angle_limit = angle_limit.map_err(|_| "angle_limit : nombre attendu")?;
        match get("rates_type") {
            None => {
                return Ok(Self {
                    axes: None,
                    angle_limit,
                });
            }
            Some("BETAFLIGHT") => {}
            Some(other) => return Err(format!("rates_type {other} : non géré ici")),
        }
        let mut axes = [[0.0; 2]; 3];
        for (axis, values) in AXES.iter().zip(&mut axes) {
            for (kind, value) in ["rc_rate", "srate"].iter().zip(values.iter_mut()) {
                let name = format!("{axis}_{kind}");
                let read = get(&name).and_then(|v| v.parse::<f64>().ok());
                *value = read.ok_or(format!("{name} : nombre attendu"))? / 100.0;
            }
            // Au-delà, Betaflight change de formule.
            if values[0] > 2.0 {
                return Err(format!("{axis}_rc_rate : 200 au plus, non géré au-delà"));
            }
        }
        Ok(Self {
            axes: Some(axes),
            angle_limit,
        })
    }

    /// Manche qui donne cette part, de −1 à 1, de l'inclinaison la plus forte du mode Angle :
    /// Betaflight y applique la même courbe qu'à la vitesse de rotation.
    pub fn stick(&self, axis: usize, share: f64) -> f64 {
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..12 {
            let middle = 0.5 * (low + high);
            if self.requested(axis, middle) < share.abs() * self.requested(axis, 1.0) {
                low = middle;
            } else {
                high = middle;
            }
        }
        high.copysign(share)
    }

    /// En °/s, sans expo.
    pub fn requested(&self, axis: usize, stick: f64) -> f64 {
        match self.axes {
            // « Actual rates » d'usine : 70 °/s au centre, 670 au maximum.
            None => 70.0 * stick + 600.0 * stick * stick.abs(),
            // « Betaflight rates », sensibilité de 2 au plus, vérifiée à la lecture.
            Some(axes) => 200.0 * axes[axis][0] * stick / (1.0 - axes[axis][1] * stick.abs()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_rates_of_each_drone() {
        let of = |text| Rates::read(text).unwrap();
        let factory = of(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt"
        ));
        assert_eq!(factory.requested(0, -1.0), -670.0);
        // Moitié de l'inclinaison : 335 = 70 x + 600 x².
        assert!((factory.stick(0, -0.5) + 0.691).abs() < 1e-3);
        let text = include_str!(
            "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/betaflight.txt"
        );
        let own = of(text);
        assert!((own.requested(2, -1.0) + 533.3).abs() < 0.1);
        assert!(Rates::read("set rates_type = KISS").is_err());
        let yaw = |rate: u32| text.replace("yaw_rc_rate = 80", &format!("yaw_rc_rate = {rate}"));
        assert!(Rates::read(&yaw(200)).is_ok() && Rates::read(&yaw(201)).is_err());
    }
}
