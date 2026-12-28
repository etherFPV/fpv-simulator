//! Petit drone caréné de 25 g : mêmes règles que le 5 pouces, à une échelle dix fois plus petite.
mod common;
use common::*;
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, EulerRot, dvec3};
use std::f64::consts::{FRAC_PI_2, TAU};

fn whoop() -> DroneParams {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml");
    DroneParams::from_toml(text).unwrap()
}

/// Rayon de contrôle des cartes d'intérieur.
#[test]
fn it_fits_in_its_control_sphere() {
    let p = whoop();
    let reach = contact_points(&p).map(|r| r.length()).fold(0.0, f64::max);
    assert!(reach < 0.06, "{reach}");
}

/// L'image ne montre alors jamais l'autre côté d'un mur touché, voir `DroneSim.Vue`.
#[test]
fn every_camera_is_deep_inside_its_drone() {
    let reference = include_str!(
        "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
    );
    let reference = DroneParams::from_toml(reference).unwrap();
    for p in [params(), whoop(), reference] {
        let c = DVec3::from_array(p.camera.pos_m);
        assert!(p.boxes.iter().any(|b| {
            let away = (c - DVec3::from_array(b.pos_m)).abs();
            (DVec3::from_array(b.half_m) - away).min_element() >= 0.012 - 1e-9
        }));
    }
}

/// Commande moteur publiée : 39,5 % ± 5 points (décision 73).
#[test]
fn it_hovers_at_the_published_command() {
    let p = whoop();
    let climb = |cmd: f64| {
        let mut s = State::new(&p, DVec3::Z * 10.0, DQuat::IDENTITY);
        let input = Inputs {
            motor_cmd: [cmd; 4],
            env: Environment::default(),
            ..vacuum()
        };
        for _ in 0..4_000 {
            step(&mut s, &p, &input, &World::flat(0.0), SUBSTEP_S);
        }
        s.velocity.z
    };
    assert!(climb(0.345) < 0.0 && climb(0.445) > 0.0);
}

/// Pavés `[min, max]` réunis en un seul maillage.
fn blocks(list: &[[[f64; 3]; 2]]) -> dscol::Mesh {
    let (mut v, mut t) = (vec![], vec![]);
    for c in list {
        let first = v.len() as u32;
        v.extend((0..8).map(|k| dvec3(c[k & 1][0], c[k >> 1 & 1][1], c[k >> 2][2])));
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            t.push([a, b, c].map(|k| k + first));
            t.push([a, c, d].map(|k| k + first));
        }
    }
    mesh(v, t)
}

fn world(list: &[[[f64; 3]; 2]]) -> World {
    let mut scene = scene();
    place(&mut scene, blocks(list), 1, DVec3::ZERO, DQuat::IDENTITY);
    World::from_scene(&scene).unwrap()
}

/// Lance le drone 600 fois, de 1 à 12 m/s, vers `aim`. Dans le vide, l'énergie ne peut monter.
fn throw_at(world: &World, aim: DVec3, inside: impl Fn(DVec3) -> bool) {
    let p = whoop();
    let mut touched = 0;
    for k in 0..600 {
        let a = f64::from(k);
        let speed = 1.0 + 11.0 * (0.618 * a).fract();
        let side = 0.8 * (1.7 * a).sin();
        let ahead = dvec3(side, 1.0, 0.3 * (2.3 * a).sin()).normalize();
        let jitter = dvec3(0.05 * (3.1 * a).sin(), 0.0, 0.1 * (4.7 * a).cos());
        let turn = DQuat::from_euler(
            EulerRot::XYZ,
            1.5 * (5.1 * a).sin(),
            1.5 * (6.3 * a).cos(),
            a,
        );
        let mut s = State::new(&p, aim + jitter - 0.4 * ahead, turn);
        s.velocity = ahead * speed;
        let mut hit = false;
        for _ in 0..1_000 {
            let before = energy(&s, &p);
            let kinetic = before - p.body.mass_kg * G * s.position.z;
            let r = step(&mut s, &p, &vacuum(), world, SUBSTEP_S);
            assert!(s.is_finite(), "lancer {k}");
            if r.impact.is_some() {
                hit = true;
                let gain = (energy(&s, &p) - before) / kinetic.max(1e-3);
                assert!(gain < 1e-4, "lancer {k} : énergie gagnée {gain:.1e}");
            }
            assert!(!inside(s.position), "lancer {k} : {}", s.position);
        }
        touched += i32::from(hit);
    }
    assert!(touched > 200, "{touched} chocs seulement");
}

#[test]
fn it_never_crosses_a_chair_leg() {
    let leg = world(&[[[-0.015, 0.0, -2.0], [0.015, 0.03, 3.0]]]);
    throw_at(&leg, DVec3::Z, |c| {
        c.x.abs() < 0.015 && (0.0..0.03).contains(&c.y)
    });
}

#[test]
fn it_never_crosses_a_corner_of_a_room() {
    let corner = world(&[
        [[-4.0, 0.0, -4.0], [4.0, 0.07, 4.0]],
        [[0.0, -4.0, -4.0], [0.07, 4.0, 4.0]],
    ]);
    throw_at(&corner, dvec3(-0.45, 0.0, 1.0), |c| {
        c.y > 0.0 && c.y < 0.07 || (0.0..0.07).contains(&c.x)
    });
}

#[test]
fn it_never_crosses_a_shelf() {
    let mut list = vec![
        [[-0.55, 0.0, 0.0], [-0.53, 0.5, 2.1]],
        [[-0.01, 0.0, 0.0], [0.01, 0.5, 2.1]],
        [[0.53, 0.0, 0.0], [0.55, 0.5, 2.1]],
    ];
    list.extend((0..6).map(|k| {
        let z = 0.41 * f64::from(k);
        [[-0.55, 0.0, z], [0.55, 0.5, z + 0.02]]
    }));
    let shelf = world(&list);
    throw_at(&shelf, dvec3(0.05, 0.0, 0.83), |c| {
        list.iter()
            .any(|b| (0..3).all(|k| (b[0][k]..b[1][k]).contains(&c[k])))
    });
}

#[test]
fn it_comes_to_rest_without_sinking() {
    let p = whoop();
    let floor = World::flat(0.0);
    let mut dice = Dice(7);
    for k in 0..200 {
        let turn = DQuat::from_scaled_axis(dice.direction() * TAU * dice.unit());
        let mut s = State::new(&p, DVec3::Z * (0.2 + 1.5 * dice.unit()), turn);
        let (mut deepest, mut still) = (0.0f64, 0);
        // Posé sur la tranche, il se balance jusqu'à 4,2 s avant de s'arrêter.
        for _ in 0..20_000 {
            step(&mut s, &p, &vacuum(), &floor, SUBSTEP_S);
            deepest = deepest.min(lowest(&s, &p, DVec3::Z));
            still = if s.velocity.length() < 0.01 {
                still + 1
            } else {
                0
            };
            if still == 400 {
                break; // 0,1 s sans bouger
            }
        }
        assert!(deepest > -1e-3, "chute {k} : {deepest}");
        assert!(still == 400, "chute {k} : {}", s.velocity);
    }
}

/// Les hélices sont protégées : contre un mur ou une tige de 1 cm, l'anneau touche d'abord.
#[test]
fn the_ring_touches_before_the_propeller() {
    let p = whoop();
    let wall = world(&[[[0.2, -3.0, -3.0], [0.3, 3.0, 3.0]]]);
    let rod = world(&[[[0.2, -0.005, -3.0], [0.21, 0.005, 3.0]]]);
    for (name, world, offsets) in [("mur", &wall, 1), ("tige", &rod, 41)] {
        for turn in 0..16 {
            for lean in [0.0, 0.4, -0.4] {
                for k in 0..offsets {
                    let y = (f64::from(k) - 20.0) * 0.002 * f64::from(offsets > 1);
                    let q = DQuat::from_rotation_y(lean)
                        * DQuat::from_rotation_z(f64::from(turn) * FRAC_PI_2 / 4.0);
                    let mut s = State::new(&p, dvec3(0.0, y, 0.0), q);
                    s.velocity = DVec3::X * 3.0;
                    let mut input = vacuum();
                    input.env.gravity = 0.0;
                    let mut touches = Touches::default();
                    for _ in 0..400 {
                        step_touching(&mut s, &p, &input, world, SUBSTEP_S, &mut touches);
                        if let Some(t) = touches.as_slice().first() {
                            assert!(t.part < p.boxes.len(), "{name} {turn} {lean} {y}");
                            break;
                        }
                    }
                    assert!(
                        !touches.as_slice().is_empty() || y.abs() > 0.03,
                        "{name} {y}"
                    );
                }
            }
        }
    }
}
