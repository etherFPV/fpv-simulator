//! Effet d'un vent régulier, calculé par le noyau seul : ni turbulence, ni Betaflight.
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use drone_pilot::hover::{Throttle, hover};
use glam::{DQuat, DVec3};

/// Vents de la comparaison, en m/s.
const WINDS: [f64; 3] = [4.0, 6.0, 8.0];

fn input(command: f64, wind: f64) -> Inputs {
    Inputs {
        motor_cmd: [command; 4],
        wind: [DVec3::X * wind; 5],
        env: Environment::default(),
    }
}

/// Accélération, en repère du monde, d'un drone tenu immobile et penché contre le vent.
fn held(p: &DroneParams, tilt: f64, command: f64, wind: f64) -> DVec3 {
    let world = World::flat(-1e6);
    let attitude = DQuat::from_rotation_y(-tilt);
    let input = input(command, wind);
    let mut s = State::new(p, DVec3::ZERO, attitude);
    // 0,5 s : moteurs stabilisés.
    for _ in 0..2_000 {
        s.velocity = DVec3::ZERO;
        s.attitude = attitude;
        s.angular_momentum = DVec3::ZERO;
        step(&mut s, p, &input, &world, SUBSTEP_S);
    }
    attitude * s.specific_force - DVec3::Z * input.env.gravity
}

/// Milieu de l'intervalle où `f` devient positive.
fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if f(middle) < 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// Inclinaison, en radians, qui tient la place dans ce vent.
pub fn tilt(p: &DroneParams, wind: f64) -> f64 {
    root(0.0, 0.8, |tilt| {
        let command = root(0.0, 1.0, |c| held(p, tilt, c, wind).z);
        -held(p, tilt, command, wind).x
    })
}

/// Chemin parcouru en 5 s par un drone à plat, manches lâchés.
pub fn drift(p: &DroneParams, wind: f64) -> f64 {
    let world = World::flat(-1e6);
    let level = root(0.0, 1.0, |c| held(p, 0.0, c, 0.0).z);
    let input = input(level, wind);
    let mut s = State::new(p, DVec3::ZERO, DQuat::IDENTITY);
    for _ in 0..(5.0 / SUBSTEP_S) as u32 {
        // Betaflight tient l'attitude ; la hauteur ne compte pas ici.
        s.attitude = DQuat::IDENTITY;
        s.angular_momentum = DVec3::ZERO;
        s.velocity.z = 0.0;
        step(&mut s, p, &input, &world, SUBSTEP_S);
    }
    s.position.x
}

/// Vent qui donnerait cette inclinaison au quadrimoteur de 0,65 kg de la source [6] du plan.
fn published_wind(tilt: f64) -> f64 {
    let area = 0.03 - 0.047 * tilt;
    (2.0 * 0.65 * 9.81 * tilt.sin() / (1.2 * area)).sqrt()
}

pub fn report(p: &DroneParams) -> Result<(), String> {
    hover(p, &Environment::default(), Throttle::default())
        .ok_or("Ce drone est trop lourd pour ses moteurs")?;
    for wind in WINDS {
        let tilt = tilt(p, wind);
        let same = published_wind(tilt);
        let gap = 100.0 * (same / wind - 1.0);
        println!(
            "vent {wind:.0} m/s : penché de {:.1}°, comme la source dans {same:.1} m/s ({gap:+.0} %) : {}",
            tilt.to_degrees(),
            if gap.abs() <= 25.0 {
                "proche"
            } else {
                "écart"
            }
        );
    }
    for wind in [3.0, 6.0] {
        println!(
            "vent {wind:.0} m/s : dérive de {:.1} m en 5 s, manches lâchés",
            drift(p, wind)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leans_into_the_wind_and_drifts_with_it() {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let p = DroneParams::from_toml(text).unwrap();
        let [weak, strong] = [3.0, 6.0].map(|w| tilt(&p, w));
        assert!(weak > 0.005 && strong > 1.5 * weak, "{weak} {strong}");
        let gone = drift(&p, 6.0);
        // Jamais plus loin que l'air lui-même.
        assert!(gone > 1.0 && gone < 30.0, "{gone}");
        // Courbe de la figure 4 de la source : 6 m/s vers 5°.
        assert!((published_wind(5.0_f64.to_radians()) - 6.0).abs() < 0.1);
    }
}
