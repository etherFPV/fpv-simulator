//! Vol automatique d'un drone composé, en deux parties : batterie pleine, puis presque vide.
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
            let capacity_mah = p.battery.capacity_c / 3.6;
            let mut f = start_flat(o, p)?;
            f.hover();
            if f.failures == 0 {
                let command = hover::command(f.mean_throttle());
                let used = f.last().used_mah;
                f.rates(0.05);
                let full = f.full_throttle();
                // La batterie s'use pendant le vol : le calcul est lu à la charge du moment.
                let [early, late] = [used, full.used_mah].map(|u| 1.0 - u / capacity_mah);
                println!(
                    "  Charge : {:.0} % au stationnaire, {:.0} % à plein gaz",
                    early * 100.0,
                    late * 100.0
                );
                let [_, hover, ..] = expected.at(early);
                let [_, _, omega, current, voltage, climb] = expected.at(late);
                let flown = [
                    command,
                    full.omega,
                    full.current_a,
                    full.voltage_v,
                    full.climb,
                ];
                for (name, ok, detail) in compare(flown, [hover, omega, current, voltage, climb]) {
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

/// Lus dans le rapport, pour chaque charge calculée. La charge d'abord.
const FIELDS: [&str; 6] = [
    "charge",
    "hover_command",
    "omega_rad_s",
    "current_a",
    "voltage_v",
    "climb_m_s",
];

/// Calcul de l'atelier, fait avec `physics.toml` : une ligne par charge, de la plus haute à la
/// plus basse.
struct Expected(Vec<[f64; 6]>);

impl Expected {
    fn read(o: &Options, p: &DroneParams) -> Result<Self, String> {
        let failed = |e: String| format!("--rapport {} : {e}", o.report.display());
        let text = std::fs::read(&o.report).map_err(|e| failed(e.to_string()))?;
        let report: Value = serde_json::from_slice(&text).map_err(|e| failed(e.to_string()))?;
        let flight = &report["flight"];
        if flight["params_blake3"] != p.identity.params_blake3.as_str() {
            return Err(failed("fait pour une autre fiche".into()));
        }
        let rows = flight["at_charge"].as_array();
        let rows = rows.ok_or_else(|| failed("at_charge absent".into()))?;
        // Une valeur absente devient NaN : jamais acceptée.
        let row = |r: &Value| FIELDS.map(|name| r[name].as_f64().unwrap_or(f64::NAN));
        Ok(Self(rows.iter().map(row).collect()))
    }

    /// Entre les deux charges qui l'entourent ; NaN hors du calcul.
    fn at(&self, charge: f64) -> [f64; 6] {
        let around = |w: &&[[f64; 6]]| (w[1][0]..=w[0][0]).contains(&charge);
        self.0.windows(2).find(around).map_or([f64::NAN; 6], |w| {
            let t = (charge - w[1][0]) / (w[0][0] - w[1][0]);
            std::array::from_fn(|k| w[1][k] + t * (w[0][k] - w[1][k]))
        })
    }
}

/// Dans l'ordre de [`FIELDS`]. Tolérances et raisons : plans de l'atelier, tâche C3, puis B3
/// pour la montée.
fn compare(flown: [f64; 5], expected: [f64; 5]) -> [(&'static str, bool, String); 5] {
    let rules = [
        ("Commande de stationnaire", 100.0, "%", 0.10),
        ("Régime à plein gaz", 1.0, "rad/s", 0.08),
        ("Courant à plein gaz", 1.0, "A", 0.20),
        ("Tension à plein gaz", 1.0, "V", 0.04),
        ("Montée après 1 s de plein gaz", 1.0, "m/s", 0.15),
    ];
    std::array::from_fn(|k| {
        let (name, factor, unit, tolerance) = rules[k];
        let gap = flown[k] / expected[k] - 1.0;
        let detail = format!(
            "{:.1} {unit} pour {:.1} calculés, écart {:+.1} % ({:.0} % permis)",
            flown[k] * factor,
            expected[k] * factor,
            gap * 100.0,
            tolerance * 100.0
        );
        (name, gap.abs() < tolerance, detail)
    })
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
        let expected = [0.25, 2500.0, 100.0, 23.0, 40.0];
        let judge = |scale: [f64; 5]| {
            let flown = std::array::from_fn(|k| expected[k] * scale[k]);
            compare(flown, expected).map(|(_, ok, _)| ok)
        };
        assert_eq!(judge([1.09, 0.93, 0.81, 0.97, 0.86]), [true; 5]);
        assert_eq!(judge([1.11, 0.91, 0.79, 0.95, 0.84]), [false; 5]);
        // Aucune mesure : jamais accepté.
        assert_eq!(judge([f64::NAN; 5]), [false; 5]);
    }

    #[test]
    fn the_report_is_read_at_the_charge_left() {
        let rows = [1.0, 0.8, 0.5].map(|c| [c, 1.0 - c, 0.0, 0.0, 20.0 + c, 0.0]);
        let expected = Expected(rows.into());
        for charge in [1.0, 0.87, 0.8, 0.6, 0.5] {
            let row = expected.at(charge);
            assert!((row[1] - (1.0 - charge)).abs() < 1e-12, "{row:?}");
            assert!((row[4] - (20.0 + charge)).abs() < 1e-12, "{row:?}");
        }
        // Hors du calcul : aucune valeur, donc rien d'accepté.
        assert!(expected.at(0.4).iter().all(|v| v.is_nan()));
        assert!(Expected(vec![]).at(1.0).iter().all(|v| v.is_nan()));
    }
}
