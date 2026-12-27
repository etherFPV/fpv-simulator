//! Coût du vent pour un pas de 1 ms : cinq points du drone, à 20 m/s, scénario venteux.
//!
//! `cout budget` : échoue si le p99 atteint le budget. À lancer par `scripts/mesurer.sh`.
use glam::{DVec3, dvec3};
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;
use weather::*;

/// Part de la météo dans le budget du noyau, en µs par pas.
const BUDGET: f64 = 10.0;

fn main() -> ExitCode {
    let scenario = Scenario {
        id: "venteux".into(),
        seed: 1,
        turbulence_height_m: 3.0,
        sun: Sun {
            elevation_deg: 35.0,
            azimuth_deg: 150.0,
        },
        wind_mps: 6.0,
        wind_from_deg: 240.0,
        gust_mps: 9.0,
        gust_interval_s: 20.0,
        gust_length_m: 40.0,
        turbulence: 1.0,
        roughness_m: 0.03,
        air: None,
        visibility_m: 20_000.0,
        cloud_cover: 0.2,
    };
    let setup = Setup {
        scenario,
        seed: 1,
        shelter: 0.0,
        ground_z_m: 0.0,
    };
    let weather = Weather::new(setup).expect("scénario correct");
    // Quatre hélices et le centre.
    let arms = [
        (0.1, 0.1),
        (0.1, -0.1),
        (-0.1, 0.1),
        (-0.1, -0.1),
        (0.0, 0.0),
    ]
    .map(|(x, y)| dvec3(x, y, 0.0));
    let mut times: Vec<f64> = (0..100_000u32)
        .map(|k| {
            let at = dvec3(0.02 * f64::from(k), 0.0, 3.0);
            let clock = Instant::now();
            let winds: [DVec3; 5] = arms.map(|arm| weather.wind(u64::from(k), black_box(at + arm)));
            black_box(winds);
            clock.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    let p99 = times[times.len() * 99 / 100];
    println!(
        "vent, cinq points : {} pas, médiane {:.1} µs, p99 {p99:.1} µs, max {:.1} µs",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );
    // Écrit pour qu'un NaN échoue.
    let ok = p99 < BUDGET;
    println!(
        "{} : p99 sous {BUDGET} µs",
        if ok {
            "✔ Budget tenu"
        } else {
            "✘ Budget dépassé"
        }
    );
    let judged = std::env::args().nth(1).as_deref() == Some("budget");
    ExitCode::from(u8::from(judged && !ok))
}
