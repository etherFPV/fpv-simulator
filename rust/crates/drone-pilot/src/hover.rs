//! Stationnaire calculé depuis la fiche du drone, sans aucune valeur propre à un modèle.
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3};

/// Réglages d'usine de Betaflight : ralenti de 5,5 %, début de course des gaz à 1050 µs.
const IDLE: f64 = 0.055;
const MIN_CHECK: f64 = 0.05;

#[derive(Clone, Copy, Debug)]
pub struct Hover {
    /// Régime des moteurs, rad/s.
    pub omega: f64,
    /// Manche des gaz, de 0 à 1.
    pub throttle: f64,
}

/// Commande des moteurs que Betaflight tire du manche des gaz, sans correction d'attitude.
pub fn command(throttle: f64) -> f64 {
    IDLE + (1.0 - IDLE) * ((throttle - MIN_CHECK) / (1.0 - MIN_CHECK)).max(0.0)
}

/// Batterie pleine, loin du sol. `None` si le drone ne peut pas se porter.
pub fn hover(p: &DroneParams, env: &Environment) -> Option<Hover> {
    push(p, env, env.gravity)
}

/// Gaz qui donnent cette poussée par kilo, en m/s², sur place. `None` : trop pour ce drone.
pub fn push(p: &DroneParams, env: &Environment, wanted: f64) -> Option<Hover> {
    let world = World::flat(-1e6);
    // 0,5 s : les moteurs sont stabilisés, la batterie n'a presque pas baissé. Plus long, dix
    // constantes de temps, pour de grandes hélices.
    let r = &p.rotors[0];
    let lag_s = r.j_kg_m2 * r.motor.r_eff_ohm * r.motor.kv_rad_s_v.powi(2);
    let steps = (0.5_f64.max(10.0 * lag_s) / SUBSTEP_S).round() as usize;
    let settle = |command: f64| {
        let mut s = State::new(p, DVec3::ZERO, DQuat::IDENTITY);
        let input = Inputs {
            motor_cmd: [command; 4],
            wind: [DVec3::ZERO; 5],
            env: env.clone(),
        };
        for _ in 0..steps {
            s.velocity = DVec3::ZERO;
            step(&mut s, p, &input, &world, SUBSTEP_S);
        }
        s
    };
    if settle(1.0).specific_force.z < wanted {
        return None;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if settle(middle).specific_force.z < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    let mixed = ((high - IDLE) / (1.0 - IDLE)).max(0.0);
    Some(Hover {
        omega: settle(high).omega[0],
        throttle: MIN_CHECK + (1.0 - MIN_CHECK) * mixed,
    })
}

/// Poussée par kilo et manche des gaz, croissants, jusqu'au plus fort que ce drone sait donner, sur Terre.
pub fn table(p: &DroneParams) -> Vec<[f64; 2]> {
    let pushes = (1..40).map(|k| 2.0 * f64::from(k));
    pushes
        .map_while(|wanted| Some([wanted, push(p, &Environment::default(), wanted)?.throttle]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Option<Hover> {
        hover(
            &DroneParams::from_toml(text).unwrap(),
            &Environment::default(),
        )
    }

    #[test]
    fn each_drone_has_its_own_hover() {
        let big = of(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
        ))
        .unwrap();
        let small = of(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"
        ))
        .unwrap();
        // Valeur du document pour le 5 pouces ; poids et poussée de la fiche pour le petit.
        assert!((big.omega / 1063.0 - 1.0).abs() < 0.005, "{big:?}");
        let expected = f64::sqrt(0.0257 * 9.80665 / (4.0 * 5.5e-9));
        assert!((small.omega / expected - 1.0).abs() < 0.005, "{small:?}");
        assert!((0.2..0.3).contains(&big.throttle), "{big:?}");
        assert!((0.25..0.45).contains(&small.throttle), "{small:?}");
    }
}
