//! Fautes d'un joueur : la graine doit vraiment changer le vol.
use drone_core::State;
use drone_params::DroneParams;
use drone_pilot::hover;
use drone_pilot::player::Player;
use drone_pilot::rates::Rates;
use drone_pilot::track::Track;
use glam::{DQuat, DVec3};
use map_format::TracePoint;
use std::f64::consts::TAU;

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base/data/drones/5inch-6s"
);
const RADIUS: f64 = 30.0;
const LAP_M: f64 = TAU * RADIUS;
const GATES: [f64; 4] = [0.0, 40.0, 55.0, 120.0];

/// Quatre tours d'un cercle.
fn circle() -> Vec<TracePoint> {
    let points = (0..=8_000).map(|k| {
        let turn = TAU * f64::from(k) / 2_000.0;
        let out = DQuat::from_rotation_z(turn) * DVec3::X;
        TracePoint {
            position_m: (RADIUS * out + DVec3::Z * 3.0).into(),
            direction: DVec3::Z.cross(out).into(),
            curvature: (-out / RADIUS).into(),
            along_m: RADIUS * turn,
            speed_mps: 12.0,
            time_s: RADIUS * turn / 12.0,
        }
    });
    points.collect()
}

fn spoiled(seed: u64) -> Vec<TracePoint> {
    let mut points = circle();
    Player::new(seed).spoil(&mut points, LAP_M, &GATES);
    points
}

/// Écart de chaque point avec le tracé.
fn aside(points: &[TracePoint]) -> Vec<f64> {
    let gap = |p: &TracePoint| DVec3::from(p.position_m).with_z(0.0).length() - RADIUS;
    points.iter().map(gap).collect()
}

/// Manches donnés à un drone posé sur le tracé sans faute, en allant toujours aussi vite.
fn sticks(seed: u64, shaken: bool) -> Vec<([f64; 3], f64)> {
    let text = std::fs::read_to_string(format!("{ROOT}/physics.toml")).unwrap();
    let params = DroneParams::from_toml(&text).unwrap();
    let settings = std::fs::read_to_string(format!("{ROOT}/betaflight.txt")).unwrap();
    let rates = Rates::read(&settings).unwrap();
    let mut track = Track::new(&circle(), 1.0, hover::table(&params), rates);
    if shaken {
        track.shake(Player::new(seed).shake());
    }
    let steps = circle().into_iter().map(|p| {
        let mut s = State::new(&params, p.position_m.into(), DQuat::IDENTITY);
        s.velocity = p.speed_mps * DVec3::from(p.direction);
        track.steer(&s)
    });
    steps.collect()
}

#[test]
fn each_seed_is_another_player() {
    for seed in 1..=8 {
        let (one, two) = (Player::new(seed), Player::new(seed + 1));
        assert!((one.reaction_s - two.reaction_s).abs() > 1e-4, "{seed}");
        assert!((one.late_s - two.late_s).abs() > 1e-4, "{seed}");
        assert_eq!(spoiled(seed), spoiled(seed));
        let far = aside(&spoiled(seed))
            .into_iter()
            .zip(aside(&spoiled(seed + 1)));
        let far = far.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(far > 0.2, "graines {seed} et suivante : {far} m d'écart");
    }
    // Le tremblement aussi : pas un millième de manche, des centièmes.
    let gap = |a: Vec<([f64; 3], f64)>, b: Vec<([f64; 3], f64)>| {
        let gaps = a.iter().zip(&b).map(|(a, b)| (a.0[0] - b.0[0]).abs());
        gaps.fold(0.0, f64::max)
    };
    assert!(gap(sticks(1, true), sticks(2, true)) > 0.01);
    let small = gap(sticks(1, true), sticks(1, false));
    assert!((0.01..=0.0301).contains(&small), "{small}");
}

#[test]
fn a_wide_turn_goes_outside_slows_down_and_spares_the_gates() {
    let clean = circle();
    let mut faults = 0;
    for seed in 1..=8 {
        let points = spoiled(seed);
        let aside = aside(&points);
        for ((p, clean), aside) in points.iter().zip(&clean).zip(&aside) {
            assert!((-1e-6..=2.001).contains(aside), "{seed} : {aside}");
            let to_gate = GATES.map(|g| {
                let gap = (clean.along_m - g).rem_euclid(LAP_M);
                gap.min(LAP_M - gap)
            });
            if to_gate.into_iter().fold(f64::INFINITY, f64::min) < 0.2 {
                assert!(*aside < 0.02, "{seed} : {aside} au portique");
            }
            // La vitesse baisse avec l'écart, de 40 % au plus.
            assert!((7.19..=12.0).contains(&p.speed_mps));
            faults += u32::from(*aside > 0.5);
        }
        // La direction écrite est celle du chemin.
        for w in points.windows(2) {
            let step = DVec3::from(w[1].position_m) - DVec3::from(w[0].position_m);
            assert!(
                step.normalize().dot(w[0].direction.into()) > 0.999,
                "{seed}"
            );
        }
    }
    assert!(faults > 1_000, "{faults}");
}
