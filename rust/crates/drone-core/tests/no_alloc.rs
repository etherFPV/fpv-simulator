//! La boucle à 1 kHz ne doit rien allouer : ce binaire de test compte les allocations.
mod common;
use common::*;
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
    let p = params();
    crash(&p, &World::flat(0.0));

    let mut scene = scene();
    // Sol plat de 20 000 triangles : le cas le plus dur pour la construction de l'arbre.
    place(
        &mut scene,
        sheet(100, 0.05, |_, _| 0.0),
        1,
        DVec3::ZERO,
        DQuat::IDENTITY,
    );
    // Triangles de 1 cm : trop nombreux pour être gardés en liste.
    let bumpy = sheet(60, 0.01, |x, y| 0.02 * (30.0 * x).sin() * (20.0 * y).cos());
    place(&mut scene, bumpy, 2, DVec3::Z * 0.1, DQuat::IDENTITY);
    cable(
        &mut scene,
        dvec3(-1.0, 0.0, 0.4),
        dvec3(1.0, 0.1, 0.4),
        0.005,
        3,
    );
    let world = World::from_scene(&scene).unwrap();
    crash(&p, &world);

    let before = COUNT.with(Cell::get);
    let hits = (0..1_000).filter(|k| {
        let to = dvec3(0.004 * f64::from(*k) - 2.0, 0.3, -0.5);
        world.ray(DVec3::Z * 0.5, to).is_some()
    });
    assert_eq!(hits.count(), 1_000);
    assert_eq!(COUNT.with(Cell::get), before);
}

fn crash(p: &DroneParams, world: &World) {
    let mut s = State::new(p, dvec3(0.0, 0.0, 0.5), DQuat::from_rotation_x(0.4));
    let mut sensors = Sensors::new(1, SensorNoise::default());
    let mut input = vacuum();
    input.motor_cmd = [0.1; 4];
    input.env = Environment::default();
    let before = COUNT.with(Cell::get);
    let mut touched = false;
    for _ in 0..4_000 {
        touched |= step(&mut s, p, &input, world, SUBSTEP_S).impact.is_some();
        sensors.accumulate(p, &s, SUBSTEP_S);
        sensors.sample(&s, 9.80665);
    }
    let count = COUNT.with(Cell::get) - before;
    assert!(touched);
    assert_eq!(count, 0);
}
