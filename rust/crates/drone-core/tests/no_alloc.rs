//! La boucle à 1 kHz ne doit rien allouer : ce binaire de test compte les allocations.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};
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
fn flying_and_crashing_allocate_nothing() {
    let text = include_str!("../../../../config/drones/5inch-6s.toml");
    let p = DroneParams::from_toml(text).unwrap();
    let mut s = State::new(&p, dvec3(0.0, 0.0, 0.5), DQuat::from_rotation_x(0.4));
    let mut sensors = Sensors::new(1, SensorNoise::default());
    let input = Inputs {
        motor_cmd: [0.1; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    };
    let world = World {
        ground_z: Some(0.0),
    };
    let before = COUNT.with(Cell::get);
    let mut touched = false;
    for _ in 0..8_000 {
        touched |= step(&mut s, &p, &input, &world, SUBSTEP_S).impact.is_some();
        sensors.accumulate(&p, &s, SUBSTEP_S);
        sensors.sample(&s, 9.80665);
    }
    let count = COUNT.with(Cell::get) - before;
    assert!(touched);
    assert_eq!(count, 0);
}
