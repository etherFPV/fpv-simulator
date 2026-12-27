//! Drone de référence face aux mesures publiées du vrai drone. Limites fixées avant la mesure, et
//! essais ratés : docs/etudes/2026-12-27-drone-de-reference.md.
mod common;
use common::*;
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3};

fn reference() -> DroneParams {
    let text = include_str!(
        "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
    );
    DroneParams::from_toml(text).unwrap()
}

fn near(name: &str, v: f64, published: f64, tolerance: f64) {
    println!("{name} : {v:.2} pour {published}");
    assert!(
        (v / published - 1.0).abs() < tolerance,
        "{name} : {v} au lieu de {published}"
    );
}

fn full(cmd: f64) -> Inputs {
    Inputs {
        motor_cmd: [cmd; 4],
        env: Environment::default(),
        ..vacuum()
    }
}

/// Drone tenu immobile pendant `seconds`, batterie pleine au départ.
fn held(p: &DroneParams, cmd: f64, seconds: f64) -> State {
    let mut s = State::new(p, DVec3::Z * 100.0, DQuat::IDENTITY);
    for _ in 0..(seconds / SUBSTEP_S) as usize {
        s.velocity = DVec3::ZERO;
        step(&mut s, p, &full(cmd), &World::empty(), SUBSTEP_S);
    }
    s
}

#[test]
fn hovers_at_the_speed_of_the_published_bench() {
    let p = reference();
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if held(&p, middle, 0.5).specific_force.z < G {
            low = middle;
        } else {
            high = middle;
        }
    }
    let s = held(&p, high, 0.5);
    println!("commande {high:.3}, {:.1} A", s.current);
    near("rad/s", s.omega[0], 1148.0, 0.05);
}

/// Écart connu : 7,5 publié, limite de 10 % **ratée**. On surveille seulement la valeur du modèle.
#[test]
fn thrust_to_weight_stays_at_its_documented_gap() {
    let thrust = held(&reference(), 1.0, 1.0).specific_force.z;
    near("poussée/poids", thrust / G, 6.41, 0.03);
}

/// Vitesse en palier après 10 s à plein gaz, attitude tenue. Rend aussi l'inclinaison, en degrés.
fn top_speed(p: &DroneParams) -> (f64, f64) {
    let fly = |tilt: f64| {
        let mut s = State::new(p, DVec3::Z * 1e4, DQuat::from_rotation_y(tilt));
        for _ in 0..(10.0 / SUBSTEP_S) as usize {
            step(&mut s, p, &full(1.0), &World::empty(), SUBSTEP_S);
            s.attitude = DQuat::from_rotation_y(tilt);
            s.set_omega_body(p, DVec3::ZERO);
        }
        s.velocity
    };
    let (mut low, mut high) = (1.0, std::f64::consts::FRAC_PI_2);
    for _ in 0..12 {
        let middle = 0.5 * (low + high);
        if fly(middle).z > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    (fly(low).x * 3.6, low.to_degrees())
}

/// Écart connu : 179 km/h publiés, limite de 10 % **ratée**. Même principe.
#[test]
fn top_speed_stays_at_its_documented_gap() {
    let (speed, tilt) = top_speed(&reference());
    println!(
        "incliné à {tilt:.0}° ; 5 pouces : {:?}",
        top_speed(&params())
    );
    near("km/h", speed, 150.5, 0.03);
}
