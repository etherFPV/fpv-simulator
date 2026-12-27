//! Coût d'un pas de 1 ms : quatre sous-pas et les capteurs, en vol puis en roulant au sol.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};
use std::time::Instant;

fn main() {
    let text = include_str!("../../../../config/drones/5inch-6s.toml");
    let p = DroneParams::from_toml(text).expect("drone d'exemple");
    let world = World {
        ground_z: Some(0.0),
    };
    for (name, height, cmd) in [("vol", 1000.0, 0.3), ("sol", 0.1, 0.15)] {
        let mut s = State::new(&p, dvec3(0.0, 0.0, height), DQuat::from_rotation_x(0.2));
        let mut sensors = Sensors::new(1, SensorNoise::default());
        let mut times: Vec<f64> = (0..20_000)
            .map(|k| {
                let gust = dvec3((k as f64 * 0.01).sin(), 0.3, 0.0);
                let input = Inputs {
                    motor_cmd: [cmd, cmd, cmd, cmd * 1.02],
                    wind: [gust, -gust, gust, DVec3::ZERO, gust],
                    env: Environment::default(),
                };
                let start = Instant::now();
                for _ in 0..4 {
                    step(&mut s, &p, &input, &world, SUBSTEP_S);
                    sensors.accumulate(&p, &s, SUBSTEP_S);
                }
                std::hint::black_box(sensors.sample(&s, input.env.gravity));
                start.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "{name} : médiane {:.1} µs, p99 {:.1} µs, max {:.1} µs",
            times[times.len() / 2],
            times[times.len() * 99 / 100],
            times[times.len() - 1]
        );
    }
}
