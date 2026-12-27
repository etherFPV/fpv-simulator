//! Quelle pièce touche, et avec quelle énergie.
mod common;
use common::*;
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};

/// Touches des 20 ms qui suivent le premier contact.
fn first_shock(s: &mut State, p: &DroneParams, i: &Inputs, world: &World) -> Vec<Touch> {
    let mut touches = Touches::default();
    let mut all = Vec::new();
    let mut left = 80;
    for _ in 0..20_000 {
        step_touching(s, p, i, world, SUBSTEP_S, &mut touches);
        all.extend_from_slice(touches.as_slice());
        left -= i32::from(!all.is_empty());
        if left == 0 {
            return all;
        }
    }
    panic!("aucun contact");
}

fn floor(restitution: f64) -> World {
    let mut scene = scene();
    scene.materials[0].restitution = restitution;
    scene.materials[0].friction = 0.0;
    let at = dvec3(0.031, 0.017, 0.0);
    place(
        &mut scene,
        sheet(10, 0.4, |_, _| 0.0),
        7,
        at,
        DQuat::IDENTITY,
    );
    World::from_scene(&scene).unwrap()
}

#[test]
fn a_flat_fall_gives_all_its_energy_whatever_the_bounce() {
    let p = params();
    for (name, world) in [
        ("sol plan", World::flat(0.0)),
        ("sans rebond", floor(0.0)),
        ("rebond 0,8", floor(0.8)),
    ] {
        for height in [0.2, 1.0, 3.0] {
            // Glisse sans frottement : cette vitesse ne doit compter dans aucun choc.
            let slide = if name == "sol plan" { 0.0 } else { 6.0 };
            let from = -slide * (2.0 * height / G).sqrt();
            let mut s = State::new(&p, dvec3(from, 0.0, height + 0.025), DQuat::IDENTITY);
            s.velocity.x = slide;
            let touches = first_shock(&mut s, &p, &vacuum(), &world);
            let energy: f64 = touches.iter().map(|t| t.energy).sum();
            let expected = p.body.mass_kg * G * height;
            assert!(
                (energy / expected - 1.0).abs() < 0.01,
                "{name}, {height} m : {energy} J au lieu de {expected}"
            );
            assert!(touches.iter().all(|t| t.part == 0), "{touches:?}");
        }
    }
}

/// Petit cube heurté à 3 m/s, sans gravité : la pièce visée, et elle seule.
#[test]
fn a_small_obstacle_names_the_part_it_hits() {
    let p = params();
    let mut input = vacuum();
    input.env.gravity = 0.0;
    let check = |target: DVec3, from: DVec3, part: usize| {
        let mut scene = scene();
        let at = target + from * 0.05;
        place(
            &mut scene,
            block(DVec3::splat(5e-3)),
            9,
            at,
            DQuat::IDENTITY,
        );
        let world = World::from_scene(&scene).unwrap();
        let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        s.velocity = from * 3.0;
        let first = first_shock(&mut s, &p, &input, &world)[0];
        assert_eq!((first.part, first.object_id), (part, 9), "vers {from}");
        assert!(first.point.distance(target) < 0.012, "{first:?}");
        assert!((first.speed - 3.0).abs() < 1e-6, "{first:?}");
        assert!(first.normal.dot(from) < -0.99, "{first:?}");
    };
    let half = DVec3::from_array(p.boxes[0].half_m);
    for d in [DVec3::X, DVec3::Y, DVec3::Z] {
        check(half * d, d, 0);
        check(-half * d, -d, 0);
    }
    for (i, r) in p.rotors.iter().enumerate() {
        let center = DVec3::from_array(r.pos_m);
        let out = center.normalize();
        check(center + out * 0.5 * r.prop.diameter_m, out, 1 + i);
    }
}

#[test]
fn a_flat_ground_names_the_propeller_it_hits() {
    let p = params();
    for (i, r) in p.rotors.iter().enumerate() {
        let out = DVec3::from_array(r.pos_m).normalize();
        let tilt = DQuat::from_rotation_arc(out, DVec3::NEG_Z);
        let mut s = State::new(&p, DVec3::Z * 0.5, tilt);
        let first = first_shock(&mut s, &p, &vacuum(), &World::flat(0.0))[0];
        assert_eq!(first.part, 1 + i);
        // Dans le corps, pas dans le monde.
        assert!(first.point.normalize().dot(out) > 0.95, "{first:?}");
    }
}

#[test]
fn a_landed_drone_receives_no_shock() {
    let p = params();
    for world in [World::flat(0.0), floor(0.3)] {
        let mut s = State::on_ground(&p, DVec3::ZERO, 0.7);
        let mut touches = Touches::default();
        for _ in 0..40_000 {
            step_touching(&mut s, &p, &vacuum(), &world, SUBSTEP_S, &mut touches);
            assert!(touches.as_slice().iter().all(|t| t.speed < 0.3));
        }
        assert!(!touches.as_slice().is_empty(), "le drone est posé");
    }
}

/// Chutes en vrille : observer ne change rien, et l'énergie reste bornée.
#[test]
fn listening_changes_nothing_and_energy_is_bounded() {
    let p = params();
    let mut dice = Dice(11);
    for world in [World::flat(0.0), floor(0.3)] {
        for _ in 0..40 {
            let turn = DQuat::from_scaled_axis(dice.direction() * 3.0);
            let mut s = State::new(&p, DVec3::Z * 0.6, turn);
            s.velocity = dice.vector() * 8.0;
            s.set_omega_body(&p, dice.vector() * 20.0);
            let mut silent = s;
            let mut touches = Touches::default();
            for _ in 0..4_000 {
                let before = energy(&s, &p) - p.body.mass_kg * G * s.position.z;
                let a = step_touching(&mut s, &p, &vacuum(), &world, SUBSTEP_S, &mut touches);
                let b = step(&mut silent, &p, &vacuum(), &world, SUBSTEP_S);
                assert!(s == silent && a == b);
                let given: f64 = touches.as_slice().iter().map(|t| t.energy).sum();
                assert!(given <= before * 1.01 + 1e-3, "{given} J pour {before}");
            }
        }
    }
}
