/// Constantes usuelles de l'air sec et de la vapeur d'eau, J/(kg·K).
const DRY: f64 = 287.05;
const VAPOUR: f64 = 461.5;

/// Air au départ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirSample {
    pub temperature_c: f64,
    pub pressure_pa: f64,
    /// Humidité relative, de 0 à 1.
    pub humidity: f64,
}

/// Densité en kg/m³, puis vitesse du son en m/s.
pub fn air(sample: &AirSample) -> (f64, f64) {
    let t = sample.temperature_c;
    let kelvin = t + 273.15;
    // Pression de vapeur : formule de Magnus du guide n° 8 de l'OMM.
    let vapour = sample.humidity * 611.2 * (17.62 * t / (243.12 + t)).exp();
    let rho = (sample.pressure_pa - vapour) / (DRY * kelvin) + vapour / (VAPOUR * kelvin);
    (rho, (1.4 * sample.pressure_pa / rho).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valeurs d'un calcul séparé : elles contrôlent le code, pas la physique.
    #[test]
    fn air_values() {
        for (temperature_c, humidity, rho, sound) in [
            (15.0, 0.0, 1.2250122659906946, 340.29228686527705),
            (-10.0, 0.0, 1.3413919226495103, 325.195465066781),
            (35.0, 0.0, 1.1455047361519344, 351.90373754764244),
            (35.0, 0.6, 1.131112986659019, 354.13539015957775),
        ] {
            let got = air(&AirSample {
                temperature_c,
                pressure_pa: 101_325.0,
                humidity,
            });
            assert!(
                (got.0 / rho - 1.0).abs() < 1e-9,
                "{temperature_c} : {got:?}"
            );
            assert!(
                (got.1 / sound - 1.0).abs() < 1e-9,
                "{temperature_c} : {got:?}"
            );
        }
    }
}
