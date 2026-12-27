//! Vol automatique d'un drone composé : `vol`, plein gaz, puis batterie presque vide.
use crate::scenario::Flight;
use crate::{Options, params, start_flat};
use drone_params::{DroneParams, Table};

/// Rend le code de sortie. S'arrête à la première partie ratée.
pub fn run(o: Options) -> Result<u8, String> {
    let p = params(&o)?;
    type Part = (&'static str, DroneParams, fn(&mut Flight));
    let parts: [Part; 2] = [
        ("plein", p.clone(), |f| {
            f.hover();
            if f.failures == 0 {
                f.rates(0.05);
                f.full_throttle();
            }
        }),
        ("faible", quarter(&p), |f| {
            f.hold_on_low_battery();
            f.rates(0.10);
        }),
    ];
    for (name, p, fly) in parts {
        println!("Batterie : {name}");
        let mut o = o.clone();
        o.workdir.push(name);
        o.journal = None;
        let mut f = start_flat(o, p)?;
        fly(&mut f);
        if f.failures > 0 {
            return Ok(1);
        }
    }
    Ok(0)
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
}
