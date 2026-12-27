//! Rien ne traverse le décor, même mince, même vite.
mod common;
use common::*;
use drone_core::*;
use dscol::Scene;
use glam::{DQuat, DVec3, dvec3};

/// Lance le drone sur le décor et vérifie qu'aucun des points `solid` ne traverse le drone,
/// que l'énergie ne monte pas et que rien ne diverge.
fn shoot(scene: &Scene, solid: &[DVec3], shots: usize, spin: f64, seed: u64) {
    let p = params();
    let world = World::from_scene(scene).unwrap();
    let mut dice = Dice(seed);
    let mut hits = 0;
    for shot in 0..shots {
        let direction = dice.direction();
        let target = solid[(dice.unit() * solid.len() as f64) as usize];
        // Vise un point quelconque du drone : centre, bras ou bout d'hélice.
        let aim = target + dice.vector() * dvec3(0.12, 0.12, 0.04);
        let mut s = State::new(
            &p,
            aim - direction * 0.6,
            DQuat::from_scaled_axis(3.0 * dice.vector()),
        );
        if solid.iter().any(|x| x.distance(s.position) < 0.2) {
            continue; // départ dans le décor
        }
        s.velocity = direction * 80.0;
        s.set_omega_body(&p, spin * dice.vector());
        let mut e = energy(&s, &p);
        let mut touched = false;
        for k in 0..160 {
            let before = s;
            let report = step(&mut s, &p, &vacuum(), &world, SUBSTEP_S);
            touched |= report.impact.is_some();
            assert!(s.is_finite(), "tir {shot}");
            let now = energy(&s, &p);
            // 2 mJ : le drone soulevé de 0,3 mm pour sortir d'une pénétration.
            assert!(
                now <= e + 1e-3 * e.abs() + 2e-3,
                "tir {shot}, pas {k} : {e} puis {now} J"
            );
            e = now;
            let from_body = |s: &State, x: DVec3| s.attitude.inverse() * (x - s.position);
            for x in solid {
                if x.distance_squared(s.position) < 0.09 {
                    assert!(
                        !pierces(&p, from_body(&before, *x), from_body(&s, *x)),
                        "tir {shot}, pas {k} : {x} traverse le drone"
                    );
                }
            }
        }
        hits += usize::from(touched);
    }
    assert!(hits * 2 > shots, "{hits} chocs sur {shots}");
}

fn plate_points(half: f64, n: i32) -> Vec<DVec3> {
    let at = |i: i32| half * f64::from(i) / f64::from(n);
    (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| dvec3(at(i), at(j), 0.0)))
        .collect()
}

#[test]
fn a_single_sheet_stops_everything() {
    let mut scene = scene();
    place(
        &mut scene,
        sheet(1, 0.3, |_, _| 0.0),
        1,
        DVec3::ZERO,
        DQuat::IDENTITY,
    );
    shoot(&scene, &plate_points(0.15, 10), 150, 35.0, 1);
}

#[test]
fn a_thin_wall_stops_a_fast_spinning_drone() {
    let mut scene = scene();
    let half = dvec3(0.15, 0.15, 0.005);
    place(&mut scene, block(half), 1, DVec3::ZERO, DQuat::IDENTITY);
    let mut points = plate_points(0.15, 10);
    points.iter_mut().for_each(|x| x.z = 0.005);
    points.extend(plate_points(0.15, 10).iter().map(|x| *x - DVec3::Z * 0.005));
    shoot(&scene, &points, 100, 200.0, 2);
}

#[test]
fn a_fine_curved_mesh_stops_everything() {
    let mut scene = scene();
    let bump = |x: f64, y: f64| 0.03 * (40.0 * x).sin() * (40.0 * y).cos();
    place(
        &mut scene,
        sheet(20, 0.015, bump),
        1,
        DVec3::ZERO,
        DQuat::IDENTITY,
    );
    let points: Vec<_> = scene.meshes[0]
        .vertices
        .iter()
        .map(|v| glam::Vec3::from_array(*v).as_dvec3())
        .collect();
    shoot(&scene, &points, 60, 35.0, 3);
}

#[test]
fn a_one_centimetre_cable_stops_everything() {
    let mut scene = scene();
    let (a, b) = (dvec3(-0.3, 0.02, -0.1), dvec3(0.3, 0.0, 0.1));
    cable(&mut scene, a, b, 0.005, 9);
    let points: Vec<_> = (0..=200).map(|i| a.lerp(b, f64::from(i) / 200.0)).collect();
    shoot(&scene, &points, 300, 100.0, 4);
}
