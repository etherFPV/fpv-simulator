//! Les manches des vols de course ne changent pas d'un bit quand le pilote apprend autre chose.
use drone_core::State;
use drone_params::DroneParams;
use drone_pilot::rates::Rates;
use drone_pilot::track::Track;
use glam::{DQuat, dvec3};
use map_format::TracePoint;

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base/data/drones/5inch-6s"
);

#[test]
fn the_sticks_of_a_race_are_the_same_to_the_bit() {
    let text = std::fs::read_to_string(format!("{ROOT}/physics.toml")).unwrap();
    let params = DroneParams::from_toml(&text).unwrap();
    let settings = std::fs::read_to_string(format!("{ROOT}/betaflight.txt")).unwrap();
    let points: Vec<_> = (0..1_500)
        .map(|k| {
            let along_m = 0.1 * f64::from(k);
            let (y, x) = libm::sincos(along_m / 12.0);
            TracePoint {
                position_m: [12.0 * x, 12.0 * y, 5.0],
                direction: [-y, x, 0.0],
                curvature: [-x / 12.0, -y / 12.0, 0.0],
                along_m,
                speed_mps: 8.0 + 3.0 * y,
                time_s: along_m / 8.0,
            }
        })
        .collect();
    let table = vec![[0.0, 0.0], [10.0, 0.25], [80.0, 1.0]];
    let mut track = Track::new(&points, 0.9, table, Rates::read(&settings).unwrap());
    let mut hash = 0u64;
    for p in points.iter().step_by(3) {
        let turn = DQuat::from_rotation_x(0.4) * DQuat::from_rotation_z(p.time_s);
        let at = glam::DVec3::from(p.position_m) + dvec3(0.2, -0.1, 0.3);
        let mut s = State::new(&params, at, turn);
        s.velocity = 7.0 * glam::DVec3::from(p.direction) + dvec3(0.0, 0.3, 0.2);
        s.specific_force = dvec3(0.3, 0.1, 11.0);
        let (sticks, throttle) = track.steer(&s);
        for x in sticks.into_iter().chain([throttle]) {
            hash = hash.rotate_left(7) ^ x.to_bits();
        }
    }
    // Calculé avec le pilote de `main` (adc8f07), avant d'y réunir le duel.
    assert_eq!(hash, 10_723_232_202_793_597_106);
}
