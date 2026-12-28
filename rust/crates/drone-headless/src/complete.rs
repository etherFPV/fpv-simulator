//! Vol automatique d'un drone composé, en deux parties : batterie pleine, puis presque vide.
use crate::scenario::{Full, Settled};
use crate::{Options, params, start_flat};
use drone_params::{DroneParams, Table};
use serde_json::Value;

/// Rend le code de sortie.
pub fn run(o: Options) -> Result<u8, String> {
    if o.weather.is_some() {
        // Le vent penche le drone : un drone sain y serait refusé.
        return Err("complet : se vole sans vent, retirer --meteo".into());
    }
    let p = params(&o)?;
    println!("Batterie : {}", o.part);
    let failures = match o.part.as_str() {
        "plein" => {
            let expected = Expected::read(&o, &p)?;
            let mut f = start_flat(o, p)?;
            f.hover();
            if f.failures == 0 {
                let stick = f.mean_throttle();
                let command = f.range.command(stick);
                let early_mah = f.last().used_mah;
                f.rates(0.05);
                let settled = f.settled(LEAST_USED * expected.capacity_mah);
                let full = f.full_throttle();
                let flown = Flown {
                    command,
                    early_mah,
                    settled,
                    full,
                };
                let charge = expected.charge(full.used_mah);
                println!("  Charge à plein gaz : {:.0} %", charge * 100.0);
                for (name, ok, detail) in expected.compare(&flown) {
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

/// Part de la capacité à prendre avant de juger la batterie : plus tôt, la tension en dit trop peu.
const LEAST_USED: f64 = 0.05;

/// Lus dans le rapport, pour chaque charge calculée. La charge d'abord.
const FIELDS: [&str; 8] = [
    "charge",
    "hover_command",
    "hover_current_a",
    "hover_voltage_v",
    "omega_rad_s",
    "current_a",
    "voltage_v",
    "climb_m_s",
];
/// Puis ceux-ci, une valeur par rotor.
const PER_ROTOR: [&str; 2] = ["hover_motor_omega_rad_s", "hover_motor_command"];
type Row = [f64; 16];

/// Ce que le vol a mesuré.
struct Flown {
    command: f64,
    early_mah: f64,
    settled: Settled,
    full: Full,
}

/// Calcul de l'atelier, fait avec `physics.toml` : une ligne par charge, de la plus haute à la
/// plus basse.
struct Expected {
    rows: Vec<Row>,
    capacity_mah: f64,
}

/// Point `t` entre `a` et `b`.
fn between(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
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
        let rows = flight["at_charge"].as_array();
        let rows = rows.ok_or_else(|| failed("at_charge absent".into()))?;
        // Une valeur absente devient NaN : jamais acceptée.
        let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let row = |r: &Value| {
            std::array::from_fn(|k| match k.checked_sub(FIELDS.len()) {
                None => number(&r[FIELDS[k]]),
                Some(k) => number(&r[PER_ROTOR[k / 4]][k % 4]),
            })
        };
        Ok(Self {
            rows: rows.iter().map(row).collect(),
            capacity_mah: number(&flight["capacity_mah"]),
        })
    }

    /// Charge restante selon la capacité du rapport, pas celle de la fiche qui vole.
    fn charge(&self, used_mah: f64) -> f64 {
        1.0 - used_mah / self.capacity_mah
    }

    /// Ligne où la colonne `k`, qui décroît avec la charge, vaut `v` ; NaN hors du calcul.
    fn at(&self, k: usize, v: f64) -> Row {
        let around = |w: &&[Row]| (w[1][k]..=w[0][k]).contains(&v);
        self.rows
            .windows(2)
            .find(around)
            .map_or([f64::NAN; 16], |w| {
                let t = (v - w[1][k]) / (w[0][k] - w[1][k]);
                std::array::from_fn(|k| between(w[1][k], w[0][k], t))
            })
    }

    /// Tolérances et raisons : plans de l'atelier, tâche C3 ; plan du serveur MCP, B3 pour la
    /// montée, D pour la consommation, la capacité et chaque moteur.
    fn compare(&self, flown: &Flown) -> [(&'static str, bool, String); 9] {
        const VOLTAGE: usize = 3;
        let (s, full) = (&flown.settled, &flown.full);
        let hover_command = self.at(0, self.charge(flown.early_mah))[1];
        let [_, _, hover_a, _, _, _, _, _, motors @ ..] = self.at(0, self.charge(s.used_mah));
        let [_, _, _, _, omega, current, voltage, climb, ..] =
            self.at(0, self.charge(full.used_mah));
        // La tension donne la charge perdue ; les mAh pris donnent alors la capacité.
        let lost = 1.0 - self.at(VOLTAGE, s.voltage_v)[0];
        let capacity = s.used_mah / lost;
        // Le moteur le plus loin du calcul. NaN passe devant tous les autres.
        let worst = |flown: [f64; 4], expected: &[f64]| {
            let pairs = flown.into_iter().zip(expected.iter().copied());
            let gap = |(f, e): &(f64, f64)| (f / e - 1.0).abs();
            let worst = pairs.max_by(|a, b| gap(a).total_cmp(&gap(b)));
            worst.expect("quatre moteurs")
        };
        let (motor_omega, motor_omega_due) = worst(s.omega, &motors[..4]);
        let (motor_command, motor_command_due) = worst(s.command, &motors[4..]);
        [
            (
                "Commande de stationnaire",
                flown.command,
                hover_command,
                "%",
                0.10,
            ),
            (
                "Consommation en stationnaire",
                s.current_a,
                hover_a,
                "A",
                0.10,
            ),
            (
                "Capacité de la batterie",
                capacity,
                self.capacity_mah,
                "mAh",
                0.15,
            ),
            (
                "Régime du moteur le plus loin du calcul",
                motor_omega,
                motor_omega_due,
                "rad/s",
                0.04,
            ),
            (
                "Commande du moteur le plus loin du calcul",
                motor_command,
                motor_command_due,
                "%",
                0.08,
            ),
            ("Régime à plein gaz", full.omega, omega, "rad/s", 0.08),
            ("Courant à plein gaz", full.current_a, current, "A", 0.20),
            ("Tension à plein gaz", full.voltage_v, voltage, "V", 0.04),
            (
                "Montée après 1 s de plein gaz",
                full.climb,
                climb,
                "m/s",
                0.15,
            ),
        ]
        .map(|(name, flown, expected, unit, tolerance)| {
            let gap = flown / expected - 1.0;
            let factor = if unit == "%" { 100.0 } else { 1.0 };
            let detail = format!(
                "{:.1} {unit} pour {:.1} calculés, écart {:+.1} % ({:.0} % permis)",
                flown * factor,
                expected * factor,
                gap * 100.0,
                tolerance * 100.0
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

    /// Batterie de 1000 mAh, 25 V pleine et 20 V vide ; moteurs tous différents.
    fn expected() -> Expected {
        let row = |charge: f64| {
            let volt = 20.0 + 5.0 * charge;
            [
                charge,
                0.25,
                6.0,
                volt,
                2500.0,
                100.0,
                volt - 2.0,
                40.0,
                1000.0,
                1050.0,
                1100.0,
                1150.0,
                0.24,
                0.25,
                0.26,
                0.27,
            ]
        };
        Expected {
            rows: [1.0, 0.8, 0.5].map(row).into(),
            capacity_mah: 1000.0,
        }
    }

    /// Le vol que ce calcul attend, à 100 puis 120 mAh pris.
    fn healthy() -> Flown {
        Flown {
            command: 0.25,
            early_mah: 20.0,
            settled: Settled {
                omega: [1000.0, 1050.0, 1100.0, 1150.0],
                command: [0.24, 0.25, 0.26, 0.27],
                voltage_v: 24.5,
                current_a: 6.0,
                used_mah: 100.0,
            },
            full: Full {
                omega: 2500.0,
                current_a: 100.0,
                voltage_v: 22.4,
                climb: 40.0,
                used_mah: 120.0,
            },
        }
    }

    fn judge(change: impl Fn(&mut Flown)) -> [bool; 9] {
        let mut flown = healthy();
        change(&mut flown);
        expected().compare(&flown).map(|(_, ok, _)| ok)
    }

    #[test]
    fn each_gap_with_the_report_is_refused() {
        assert_eq!(judge(|_| ()), [true; 9]);
        // Facteur accepté, puis refusé, pour chaque mesure dans l'ordre.
        type Change = fn(&mut Flown, f64);
        let cases: [(Change, f64, f64); 9] = [
            (|f, k| f.command *= k, 1.09, 1.11),
            (|f, k| f.settled.current_a *= k, 1.09, 1.11),
            // Charge perdue multipliée par 1/k : 0,5 V de moins qu'à pleine charge.
            (|f, k| f.settled.voltage_v = 25.0 - 0.5 / k, 0.87, 0.83),
            (|f, k| f.settled.omega[2] *= k, 1.03, 1.05),
            (|f, k| f.settled.command[1] *= k, 0.93, 0.91),
            (|f, k| f.full.omega *= k, 0.93, 0.91),
            (|f, k| f.full.current_a *= k, 0.81, 0.79),
            (|f, k| f.full.voltage_v *= k, 0.97, 0.95),
            (|f, k| f.full.climb *= k, 0.86, 0.84),
        ];
        for (k, (change, good, bad)) in cases.into_iter().enumerate() {
            assert_eq!(judge(|f| change(f, good)), [true; 9], "mesure {k}");
            let mut only = [true; 9];
            only[k] = false;
            assert_eq!(judge(|f| change(f, bad)), only, "mesure {k}");
            // Aucune mesure : jamais accepté.
            assert_eq!(judge(|f| change(f, f64::NAN)), only, "mesure {k}");
        }
    }

    #[test]
    fn the_report_is_read_at_the_charge_left() {
        let e = expected();
        for charge in [1.0, 0.87, 0.8, 0.6, 0.5] {
            let row = e.at(0, charge);
            assert!((row[3] - (20.0 + 5.0 * charge)).abs() < 1e-12, "{row:?}");
            assert!((e.at(3, row[3])[0] - charge).abs() < 1e-12, "{row:?}");
        }
        // Hors du calcul : aucune valeur, donc rien d'accepté.
        assert!(e.at(0, 0.4).iter().all(|v| v.is_nan()));
        assert!(e.at(3, 25.1).iter().all(|v| v.is_nan()));
    }
}
