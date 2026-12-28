//! Vol automatique d'un drone composé, en deux parties : batterie pleine, puis presque vide.
use crate::scenario::Full;
use crate::{Options, params, start_flat};
use drone_params::{DroneParams, Table};
use drone_pilot::hover;
use serde_json::Value;

/// Rend le code de sortie.
pub fn run(o: Options) -> Result<u8, String> {
    let p = params(&o)?;
    println!("Batterie : {}", o.part);
    let failures = match o.part.as_str() {
        "plein" => {
            let expected = Expected::read(&o, &p)?;
            let mut f = start_flat(o, p)?;
            f.hover();
            if f.failures == 0 {
                let command = hover::command(f.mean_throttle());
                f.rates(0.05);
                let full = f.full_throttle();
                for (name, ok, detail) in expected.compare(command, &full) {
                    f.check(name, ok, detail);
                }
                println!("  Comparé au calcul : contrôle de fabrication, pas de réalisme.");
            }
            f.failures
        }
        "faible" => {
            let mut f = start_flat(o, quarter(&p))?;
            f.hold_on_low_battery();
            f.rates(0.10);
            f.failures
        }
        _ => return Err("complet : --partie plein ou faible".into()),
    };
    Ok(u8::from(failures > 0))
}

/// Calcul de l'atelier, fait avec `physics.toml`, batterie pleine.
struct Expected {
    hover_command: f64,
    full: Full,
}

impl Expected {
    fn read(o: &Options, p: &DroneParams) -> Result<Self, String> {
        let failed = |e: String| format!("--rapport {} : {e}", o.report.display());
        let text = std::fs::read(&o.report).map_err(|e| failed(e.to_string()))?;
        let report: Value = serde_json::from_slice(&text).map_err(|e| failed(e.to_string()))?;
        let flight = &report["flight"];
        if flight["params_blake3"] != p.identity.params_blake3.as_str() {
            return Err(failed("fait pour une autre fiche".into()));
        }
        let number = |name: &str| {
            let v = flight["full_battery"][name].as_f64();
            v.ok_or_else(|| failed(format!("{name} absent")))
        };
        Ok(Self {
            hover_command: number("hover_command")?,
            full: Full {
                omega: number("omega_rad_s")?,
                current_a: number("current_a")?,
                voltage_v: number("voltage_v")?,
                climb: number("climb_m_s")?,
            },
        })
    }

    /// Tolérances et raisons : plans de l'atelier, tâche C3, puis B3 pour la montée.
    fn compare(&self, command: f64, flown: &Full) -> [(&'static str, bool, String); 5] {
        let (percent, full) = (100.0, &self.full);
        [
            (
                "Commande de stationnaire",
                command * percent,
                self.hover_command * percent,
                0.10,
                "%",
            ),
            ("Régime à plein gaz", flown.omega, full.omega, 0.08, "rad/s"),
            (
                "Courant à plein gaz",
                flown.current_a,
                full.current_a,
                0.20,
                "A",
            ),
            (
                "Tension à plein gaz",
                flown.voltage_v,
                full.voltage_v,
                0.04,
                "V",
            ),
            (
                "Montée après 1 s de plein gaz",
                flown.climb,
                full.climb,
                0.15,
                "m/s",
            ),
        ]
        .map(|(name, flown, expected, tolerance, unit)| {
            let gap = flown / expected - 1.0;
            let detail = format!(
                "{flown:.1} {unit} pour {expected:.1} calculés, écart {:+.1} % ({:.0} % permis)",
                gap * percent,
                tolerance * percent
            );
            (name, gap.abs() < tolerance, detail)
        })
    }
}

/// Même drone, batterie pleine à 25 % seulement : capacité × 0,25 et tension à vide
/// `E'(s) = E(0,25·s)`. La boucle démarre toujours à « charge 1 » : c'est exactement le même vol.
pub fn quarter(p: &DroneParams) -> DroneParams {
    const SHARE: f64 = 0.25;
    let mut p = p.clone();
    p.battery.capacity_c *= SHARE;
    // Points de la table sous la charge de départ, étirés, puis ce départ lui-même.
    let under = p.ocv.x().iter().zip(p.ocv.y()).filter(|(x, _)| **x < SHARE);
    let (mut x, mut y): (Vec<_>, Vec<_>) = under.map(|(x, y)| (x / SHARE, *y)).unzip();
    x.push(1.0);
    y.push(p.ocv.at(SHARE));
    p.ocv = Table::new(&x, &y).expect("table coupée, toujours croissante");
    (p.battery.soc, p.battery.ocv_cell_v) = (x, y);
    p.identity.params_blake3 = p.physics_hash();
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use drone_core::{Environment, Inputs, State, World, step};
    use glam::{DQuat, DVec3};

    #[test]
    fn quarter_battery_is_equivalent() {
        for text in [
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"),
            include_str!(
                "../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"
            ),
        ] {
            let full = DroneParams::from_toml(text).unwrap();
            let short = quarter(&full);
            // Toujours une fiche valable, sous sa propre empreinte.
            assert_eq!(DroneParams::from_toml(&short.to_toml()).unwrap(), short);
            let world = World::empty();
            let mut a = State::new(&full, DVec3::ZERO, DQuat::IDENTITY);
            a.battery.soc = 0.25;
            a.battery.vb = f64::from(full.battery.cells) * full.ocv.at(0.25);
            let mut b = State::new(&short, DVec3::ZERO, DQuat::IDENTITY);
            for k in 0..30_000 {
                // Gaz variables, de 20 à 40 %.
                let command = 0.3 + 0.1 * (f64::from(k) * 1e-3).sin();
                let input = Inputs {
                    motor_cmd: [command; 4],
                    wind: [DVec3::ZERO; 5],
                    env: Environment::default(),
                };
                for (s, p) in [(&mut a, &full), (&mut b, &short)] {
                    s.velocity = DVec3::ZERO;
                    step(s, p, &input, &world, 1e-3);
                }
                let close = |x: f64, y: f64| (x - y).abs() < 1e-9 * y.abs().max(1.0);
                assert!(close(a.battery.vb, b.battery.vb), "pas {k}");
                assert!(close(a.current, b.current), "pas {k}");
            }
            assert!((a.battery.soc - 0.25 * b.battery.soc).abs() < 1e-9 && a.battery.soc < 0.24);
        }
    }

    #[test]
    fn a_gap_with_the_report_is_refused() {
        let expected = Expected {
            hover_command: 0.25,
            full: Full {
                omega: 2500.0,
                current_a: 100.0,
                voltage_v: 23.0,
                climb: 40.0,
            },
        };
        let judge = |scale: [f64; 5]| {
            let flown = Full {
                omega: 2500.0 * scale[1],
                current_a: 100.0 * scale[2],
                voltage_v: 23.0 * scale[3],
                climb: 40.0 * scale[4],
            };
            expected
                .compare(0.25 * scale[0], &flown)
                .map(|(_, ok, _)| ok)
        };
        assert_eq!(judge([1.09, 0.93, 0.81, 0.97, 0.86]), [true; 5]);
        assert_eq!(judge([1.11, 0.91, 0.79, 0.95, 0.84]), [false; 5]);
        // Aucune mesure : jamais accepté.
        assert_eq!(judge([f64::NAN; 5]), [false; 5]);
    }
}
