//! Coût d'un pas de 1 ms de `Sim::advance` selon le réglage des dégâts.
//! `cargo run --release -p drone-runtime --example cout_degats`, sur une machine calme.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Pose, Sim, SimConfig, TickInput};
use glam::{DQuat, DVec3};
use std::time::Instant;

fn sim(level: Level) -> Sim {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    Sim::new(SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 1,
        damage: level,
    })
}

/// Médiane et p99, en µs.
fn measure(name: &str, mut one: impl FnMut() -> Vec<f64>) {
    let mut all: Vec<f64> = (0..5).flat_map(|_| one()).collect();
    all.sort_by(f64::total_cmp);
    let at = |q: f64| all[((all.len() - 1) as f64 * q) as usize];
    println!(
        "{name:<44} médiane {:.2} µs, p99 {:.2} µs",
        at(0.5),
        at(0.99)
    );
}

/// Vol sans contact, 20 000 pas ; `worn` : une pale ébréchée et une hélice perdue.
fn flight(level: Level, worn: bool) -> Vec<f64> {
    let mut sim = sim(level);
    let input = TickInput {
        motors: Some([0.3; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    };
    sim.advance(&input);
    let mut s = State::new(sim.params(), DVec3::Z * 500.0, DQuat::IDENTITY);
    s.omega = [1063.0; 4];
    sim.set_state(s);
    if worn {
        sim.wear_blade(0, 0, 0.08);
        (0..3).for_each(|blade| sim.wear_blade(3, blade, 1.0));
    }
    (0..20_000)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(sim.advance(&input));
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect()
}

/// 100 chutes sur la tranche, hélices en marche : seuls les pas avec contact comptent.
fn crashes(level: Level) -> Vec<f64> {
    let mut sim = sim(level);
    let input = TickInput {
        motors: Some([0.2; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    };
    sim.advance(&input);
    let mut all = Vec::new();
    for k in 0..100 {
        sim.reset();
        let turn = DQuat::from_rotation_x(1.2 + 0.004 * f64::from(k));
        let mut s = State::new(sim.params(), DVec3::Z * 0.3, turn);
        s.velocity = DVec3::NEG_Z * 8.0;
        s.omega = [1000.0; 4];
        sim.set_state(s);
        for _ in 0..300 {
            let start = Instant::now();
            let out = std::hint::black_box(sim.advance(&input));
            if out.impulse > 0.0 {
                all.push(start.elapsed().as_secs_f64() * 1e6);
            }
        }
    }
    all
}

fn main() {
    for level in [Level::Off, Level::Simplified, Level::Realistic] {
        measure(&format!("{level:?}, vol sans contact"), || {
            flight(level, false)
        });
    }
    measure("Realistic, vol, hélices abîmées", || {
        flight(Level::Realistic, true)
    });
    for level in [Level::Off, Level::Simplified, Level::Realistic] {
        measure(&format!("{level:?}, pas avec contact"), || crashes(level));
    }
}
