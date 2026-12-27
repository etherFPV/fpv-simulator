use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
}
fn state(p: &DroneParams, force: DVec3, w: DVec3) -> State {
    let mut s = State::new(p, dvec3(1.0, 2.0, 3.0), DQuat::from_rotation_z(0.4));
    s.specific_force = force;
    s.set_omega_body(p, w);
    s
}
/// Lecture sans bruit, après stabilisation du filtre.
fn read(p: &DroneParams, s: &State, gravity: f64) -> SensorFrame {
    let mut q = Sensors::new(1, SensorNoise::NONE);
    for _ in 0..100 {
        q.accumulate(p, s, SUBSTEP_S);
    }
    q.sample(s, gravity)
}
fn close(a: DVec3, b: DVec3) {
    assert!((a - b).length() < 1e-9, "{a} au lieu de {b}");
}

#[test]
fn still_drone_reads_one_g_upward() {
    let p = params();
    let f = read(
        &p,
        &state(&p, dvec3(0.0, 0.0, 9.80665), DVec3::ZERO),
        9.80665,
    );
    close(f.specific_force, dvec3(0.0, 0.0, 9.80665));
    close(f.gyro, DVec3::ZERO);
    close(f.position, dvec3(1.0, 2.0, 3.0));
}

#[test]
fn gravity_is_rescaled_so_betaflight_sees_one_g() {
    let p = params();
    let mars = state(&p, dvec3(0.0, 0.0, 3.72), DVec3::ZERO);
    close(
        read(&p, &mars, 3.72).specific_force,
        dvec3(0.0, 0.0, 9.80665),
    );
    // Presque sans gravité, la correction n'a plus de sens.
    close(read(&p, &mars, 0.1).specific_force, dvec3(0.0, 0.0, 3.72));
}

#[test]
fn offset_sensor_feels_rotation() {
    let mut p = params();
    p.body.imu_pos_m = [0.02, 0.0, 0.0];
    let mut s = state(&p, DVec3::ZERO, dvec3(0.0, 0.0, 10.0));
    s.angular_accel = dvec3(0.0, 0.0, 50.0);
    // Centripète −ω²r, tangentielle α·r.
    close(read(&p, &s, 9.80665).specific_force, dvec3(-2.0, 1.0, 0.0));
}

#[test]
fn ranges_are_those_of_a_real_sensor() {
    let p = params();
    let f = read(
        &p,
        &state(&p, DVec3::splat(900.0), DVec3::splat(-99.0)),
        9.80665,
    );
    close(f.specific_force, DVec3::splat(16.0 * 9.80665));
    close(f.gyro, DVec3::splat(-2000f64.to_radians()));
}

#[test]
fn a_short_shock_is_averaged_over_the_packet() {
    let p = params();
    let mut q = Sensors::new(1, SensorNoise::NONE);
    for force in [0.0, 40.0, 0.0, 0.0] {
        q.accumulate(
            &p,
            &state(&p, dvec3(0.0, 0.0, force), DVec3::ZERO),
            SUBSTEP_S,
        );
    }
    let s = state(&p, DVec3::ZERO, DVec3::ZERO);
    close(q.sample(&s, 9.80665).specific_force, dvec3(0.0, 0.0, 10.0));
}

#[test]
fn noise_has_the_right_size_and_repeats() {
    let p = params();
    let s = state(&p, DVec3::ZERO, DVec3::ZERO);
    let series = |seed| {
        let mut q = Sensors::new(seed, SensorNoise::default());
        (0..4000)
            .map(|_| {
                q.accumulate(&p, &s, 1e-3);
                q.sample(&s, 9.80665)
            })
            .collect::<Vec<_>>()
    };
    let a = series(7);
    assert_eq!(a, series(7));
    assert_ne!(a, series(8));
    let deviation = |f: &dyn Fn(&SensorFrame) -> f64| {
        (a.iter().map(|x| f(x).powi(2)).sum::<f64>() / a.len() as f64).sqrt()
    };
    for (v, expected) in [
        (deviation(&|f| f.gyro.x.to_degrees()), 0.1),
        (deviation(&|f| f.specific_force.y), 0.05),
        (deviation(&|f| f.position.z - 3.0), 0.1),
    ] {
        assert!(
            (v / expected - 1.0).abs() < 0.08,
            "{v} au lieu de {expected}"
        );
    }
}
