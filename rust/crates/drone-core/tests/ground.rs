//! Contact avec un sol plan.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DMat3, DQuat, DVec3, dvec3};

const G: f64 = 9.80665;
const FLOOR: World = World::flat(0.0);

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
}
fn idle() -> Inputs {
    Inputs {
        motor_cmd: [0.0; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    }
}
/// Hauteur du point le plus bas.
fn lowest(s: &State, p: &DroneParams) -> f64 {
    contact_points(p)
        .map(|r| (s.position + s.attitude * r).z)
        .fold(f64::INFINITY, f64::min)
}
fn energy(s: &State, p: &DroneParams) -> f64 {
    let w = s.omega_body(p);
    let i = DMat3::from_cols_array_2d(&p.body.inertia_kg_m2);
    p.body.mass_kg * (0.5 * s.velocity.length_squared() + G * s.position.z) + 0.5 * w.dot(i * w)
}

#[test]
fn landed_drone_does_not_drift() {
    let p = params();
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.7);
    assert!(lowest(&s, &p).abs() < 1e-12);
    let start = s;
    for _ in 0..40_000 {
        step(&mut s, &p, &idle(), &FLOOR, SUBSTEP_S);
    }
    let moved = (s.position - start.position).length();
    assert!(moved < 1e-4, "déplacé de {moved} m");
    assert!(s.attitude.angle_between(start.attitude) < 1e-4);
    assert!(
        (s.specific_force.z - G).abs() < 0.05,
        "{}",
        s.specific_force
    );
}

#[test]
fn dropped_drone_comes_to_rest_without_sinking() {
    let p = params();
    for tilt in [DVec3::ZERO, dvec3(0.5, 0.3, 0.0), dvec3(3.0, 0.2, 0.0)] {
        let mut s = State::new(&p, dvec3(0.0, 0.0, 1.2), DQuat::from_scaled_axis(tilt));
        let mut deepest = 0.0f64;
        let mut hits = 0;
        for _ in 0..20_000 {
            let report = step(&mut s, &p, &idle(), &FLOOR, SUBSTEP_S);
            hits += usize::from(report.impact.is_some_and(|i| i.speed > 0.5));
            deepest = deepest.min(lowest(&s, &p));
        }
        assert!(hits > 0);
        assert!(deepest > -1e-3, "enfoncé de {deepest}");
        assert!(s.velocity.length() < 1e-3, "{}", s.velocity);
        assert!(s.omega_body(&p).length() < 1e-2, "{}", s.omega_body(&p));
    }
}

#[test]
fn impacts_never_create_energy() {
    let p = params();
    for k in 0..60 {
        let a = f64::from(k);
        let mut s = State::new(
            &p,
            dvec3(0.0, 0.0, 0.5),
            DQuat::from_scaled_axis(3.0 * dvec3(a.sin(), (2.0 * a).cos(), a.cos())),
        );
        s.velocity = dvec3(30.0 * a.cos(), 10.0 * a.sin(), -80.0 * (a / 60.0));
        s.set_omega_body(&p, 30.0 * dvec3((3.0 * a).sin(), a.cos(), (5.0 * a).sin()));
        let mut e = energy(&s, &p);
        for _ in 0..4_000 {
            step(&mut s, &p, &idle(), &FLOOR, SUBSTEP_S);
            let now = energy(&s, &p);
            assert!(now <= e * 1.001 + 1e-6, "cas {k} : {e} puis {now}");
            e = now;
        }
        assert!(
            s.is_finite() && lowest(&s, &p) > -5e-3,
            "{}",
            lowest(&s, &p)
        );
    }
}

#[test]
fn friction_stops_a_slide() {
    let p = params();
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
    s.velocity = dvec3(1.0, 0.0, 0.0);
    let mut t = 0.0;
    while s.velocity.x > 1e-3 && t < 2.0 {
        step(&mut s, &p, &idle(), &FLOOR, SUBSTEP_S);
        t += SUBSTEP_S;
    }
    // μ = 0,5 : v/(μ·g), à l'air près.
    assert!((t - 0.204).abs() < 0.02, "{t}");
}

#[test]
fn takes_off_from_the_ground() {
    let p = params();
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
    let mut i = idle();
    i.motor_cmd = [0.5; 4];
    for _ in 0..4_000 {
        step(&mut s, &p, &i, &FLOOR, SUBSTEP_S);
    }
    assert!(s.position.z > 1.0, "{}", s.position);
    assert!(s.position.truncate().length() < 0.05);
}

#[test]
fn a_barely_sufficient_thrust_still_lifts() {
    let p = params();
    let climb = |cmd: f64| {
        let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
        let mut i = idle();
        i.motor_cmd = [cmd; 4];
        (0..12_000).for_each(|_| _ = step(&mut s, &p, &i, &FLOOR, SUBSTEP_S));
        s
    };
    // Première commande, par pas de 0,1 %, dont la poussée dépasse le poids.
    let cmd = (200..350)
        .map(|k| f64::from(k) * 1e-3)
        .find(|c| climb(*c).position.z > 0.03)
        .expect("aucun décollage");
    assert!((0.24..0.27).contains(&cmd), "{cmd}");
}

/// Un grand drone, admis par les paramètres, ne s'enfonce pas dans un sol plan.
#[test]
fn a_large_drone_stays_on_the_ground() {
    let mut p = params();
    p.boxes[0].pos_m = [0.0, 0.0, -1.0];
    p.boxes[0].half_m = [0.5, 0.5, 1.0];
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
    for _ in 0..4_000 {
        step(&mut s, &p, &idle(), &FLOOR, SUBSTEP_S);
    }
    assert!(lowest(&s, &p) > -1e-3, "enfoncé de {} m", -lowest(&s, &p));
}
