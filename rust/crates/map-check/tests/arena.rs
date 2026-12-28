//! Arène du duel : un drone lancé n'en sort jamais.
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, contact_points, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};
use map_core::{Document, Quality, build};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

/// Dedans : du mur au mur, du sol au filet.
const LOW: DVec3 = dvec3(2.0, 2.0, 0.0);
const HIGH: DVec3 = dvec3(62.0, 42.0, 15.0);
const SHOTS: usize = 60;

#[test]
fn a_thrown_drone_stays_in_the_arena() {
    let text = include_str!("../../../../maps/duel/arene.json");
    let scene = build(&Document::from_json(text).unwrap(), Quality::Final)
        .unwrap()
        .scene;
    let world = World::from_scene(&scene).unwrap();
    let p = DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap();
    let mut rng = ChaCha8Rng::seed_from_u64(7);
    let mut unit = || f64::from(rng.next_u32()) / f64::from(u32::MAX);
    // Les quatre murs, le sol et le filet, jusque dans les coins.
    for face in 0..6 {
        let (axis, up) = (face / 2, face % 2 == 1);
        let mut touched = 0;
        for shot in 0..SHOTS {
            let mut any = || dvec3(unit(), unit(), unit());
            let mut from = LOW + 0.5 + any() * (HIGH - LOW - 1.0);
            from[axis] = if up {
                HIGH[axis] - 3.0
            } else {
                LOW[axis] + 3.0
            };
            if !world.is_clear(from, 0.3) {
                continue;
            }
            let turn = DQuat::from_scaled_axis((any() - 0.5) * 6.0);
            let mut way = (any() - 0.5) * 1.5;
            way[axis] = if up { 1.0 } else { -1.0 };
            // Jusqu'au-delà de la vitesse de pointe de ce drone, 38 m/s.
            let speed = 5.0 + 40.0 * unit();
            let mut s = State::new(&p, from, turn);
            s.velocity = way.normalize() * speed;
            let inputs = Inputs {
                motor_cmd: [unit(), unit(), unit(), unit()],
                wind: [DVec3::ZERO; 5],
                env: Environment::default(),
            };
            let mut near = f64::INFINITY;
            for n in 0..(0.8 / SUBSTEP_S) as usize {
                step(&mut s, &p, &inputs, &world, SUBSTEP_S);
                for r in contact_points(&p) {
                    let at = s.position + s.attitude * r;
                    let out = (LOW - at).max(at - HIGH).max_element();
                    assert!(out < 5e-3, "face {face}, tir {shot}, pas {n} : {at}");
                    let side = if up {
                        HIGH[axis] - at[axis]
                    } else {
                        at[axis] - LOW[axis]
                    };
                    near = near.min(side);
                }
            }
            touched += usize::from(near < 5e-3);
        }
        assert!(touched > SHOTS / 2, "face {face} : {touched} touchers");
    }
}
