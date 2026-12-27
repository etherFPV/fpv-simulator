//! Le vol ne change pas sans que [`drone_core::PHYSICS_VERSION`] le dise.
//!
//! La fiche est figée dans `reference.toml` : recaler le vrai drone ne doit rien changer ici.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!("reference.toml")).unwrap()
}

/// Position, vitesse, attitude (x, y, z, w) et régimes.
type End = [Vec<f64>; 4];

fn end(s: &State) -> End {
    [
        s.position.to_array().to_vec(),
        s.velocity.to_array().to_vec(),
        s.attitude.to_array().to_vec(),
        s.omega.to_vec(),
    ]
}

/// Écart relatif à la grandeur entière, ou à une unité SI si elle est plus petite.
fn same(now: End, version_1: End, tolerance: f64) {
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    for (a, b) in now.iter().zip(&version_1) {
        let gap: Vec<_> = a.iter().zip(b).map(|(x, y)| x - y).collect();
        assert!(
            a.len() == b.len() && norm(&gap) <= tolerance * norm(b).max(1.0),
            "le vol a changé : si c'est voulu, augmenter PHYSICS_VERSION (règle dans \
             drone-core/src/lib.rs), puis écrire ici ces valeurs :\n{now:?}"
        );
    }
}

#[test]
fn a_flight_without_contact_never_changes() {
    let p = params();
    let mut s = State::new(&p, dvec3(0.0, 0.0, 50.0), DQuat::IDENTITY);
    let mut i = Inputs {
        motor_cmd: [0.0; 4],
        // Un vent par hélice, puis celui du châssis.
        wind: [0.0, 0.5, 1.0, 1.5, 2.0].map(|k| dvec3(3.0, -1.0 + k, 0.4 * k)),
        env: Environment::default(),
    };
    const LEGS: [[f64; 4]; 4] = [
        [0.50, 0.49, 0.50, 0.49],
        [0.30, 0.34, 0.31, 0.35],
        [0.42, 0.38, 0.41, 0.37],
        [0.10, 0.12, 0.60, 0.58],
    ];
    for motors in LEGS {
        i.motor_cmd = motors;
        for _ in 0..2_000 {
            step(&mut s, &p, &i, &World::empty(), SUBSTEP_S);
        }
    }
    same(
        end(&s),
        [
            vec![6.544168579092181, -1.0163186606090118, 41.20784601239869],
            vec![2.845584444868716, -0.6040300165523306, -8.913757005987792],
            vec![
                0.5801000772583722,
                0.5136583426836111,
                0.49695010181660454,
                0.39074237505141807,
            ],
            vec![
                418.55993227312024,
                504.9727583995958,
                2316.5404495486177,
                2250.900839334547,
            ],
        ],
        1e-9,
    );
}

/// Un mètre de chute, puis une demi-seconde au sol.
#[test]
fn a_fall_never_changes() {
    let p = params();
    let tilt = DQuat::from_scaled_axis(dvec3(0.2, 0.1, 0.5));
    let mut s = State::new(&p, dvec3(0.0, 0.0, 1.0), tilt);
    s.velocity = dvec3(0.5, 0.0, 0.0);
    let i = Inputs {
        motor_cmd: [0.05; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    };
    let mut touched = None;
    let mut k = 0;
    while touched.is_none_or(|t| k < t + 2_000) {
        let report = step(&mut s, &p, &i, &World::flat(0.0), SUBSTEP_S);
        if report.impact.is_some() {
            touched.get_or_insert(k);
        }
        k += 1;
        assert!(k < 10_000, "aucun choc");
    }
    same(
        end(&s),
        [
            vec![
                0.23161016383921892,
                -0.004822147828741682,
                0.025000000403084352,
            ],
            vec![0.0, 0.0, 0.0],
            vec![
                2.4695382415195314e-8,
                8.98696324638214e-9,
                0.20199694617203956,
                0.9793861514934595,
            ],
            vec![
                202.3341516057553,
                202.33415145570874,
                202.33413641515034,
                202.3341364672858,
            ],
        ],
        1e-6,
    );
}
