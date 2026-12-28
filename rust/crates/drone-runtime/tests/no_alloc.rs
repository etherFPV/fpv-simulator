//! Un choc qui abîme le drone n'alloue rien : ce binaire de test compte les allocations.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Pose, Sim, SimConfig, TickInput};
use glam::{DQuat, DVec3};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });
struct Counting;

// SAFETY: délègue tout à `System` ; le compteur est une simple cellule du thread.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        COUNT.with(|c| c.set(c.get() + 1));
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn damage_repair_and_respawn_allocate_nothing() {
    // Réaliste : hélices en marche, coups de pale, balourd, batterie éjectée.
    for (level, speed, spin) in [
        (Level::Simplified, 8.0, 0.0),
        (Level::Realistic, 8.0, 1000.0),
        (Level::Realistic, 22.0, 1000.0),
    ] {
        crash(level, speed, spin);
    }
}

fn crash(level: Level, speed: f64, spin: f64) {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let mut sim = Sim::new(SimConfig {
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
    });
    let mut s = State::new(sim.params(), DVec3::Z, DQuat::from_rotation_x(1.4));
    s.velocity = DVec3::NEG_Z * speed;
    s.omega = [spin; 4];
    sim.set_state(s);
    let input = TickInput {
        motors: Some([0.0; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    };
    let before = COUNT.with(Cell::get);
    let hurt = (0..4_000)
        .filter(|_| sim.advance(&input).damage.iter().any(Option::is_some))
        .count();
    sim.wear_blade(2, 1, 0.5);
    let point = sim.checkpoint();
    sim.restore(&point);
    let repaired = sim.repair();
    sim.reset();
    let after = COUNT.with(Cell::get);
    assert!(hurt > 0 && repaired == Ok(()), "{level:?} à {speed} m/s");
    assert_eq!(after, before, "{level:?} à {speed} m/s");
}

#[test]
fn flying_in_the_wind_allocates_nothing() {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let scenario = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
    let mut sim = Sim::new(SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 1,
        damage: Level::Off,
    });
    let weather = weather::Weather::new(weather::Setup {
        scenario: weather::Scenario::from_toml(scenario).unwrap(),
        seed: 1,
        shelter: 0.0,
        ground_z_m: 0.0,
    });
    let weather = std::sync::Arc::new(weather.unwrap());
    let input = TickInput {
        motors: Some([0.0; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    };
    let before = COUNT.with(Cell::get);
    sim.set_weather(Some(weather.clone())).unwrap();
    for _ in 0..4_000 {
        sim.advance(&input);
    }
    let after = COUNT.with(Cell::get);
    assert!(sim.wind()[0].length() > 0.5);
    assert_eq!(after, before);
}
