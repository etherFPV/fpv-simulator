//! Coût de la météo pour un pas de 1 ms, dans `venteux` : le vent en cinq points, à 20 m/s,
//! puis le pas entier du simulateur, en vol.
//!
//! `cout_meteo budget` : échoue si un p99 atteint son budget. À lancer par `scripts/mesurer.sh`.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Phase, Pose, Sim, SimConfig, TickInput, Weather};
use glam::{DQuat, DVec3, dvec3};
use std::hint::black_box;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use weather::{Scenario, Setup};

/// Part de la météo, puis pas entier sans contact (noyau de vol, section 12), en µs.
const WIND_BUDGET: f64 = 10.0;
const STEP_BUDGET: f64 = 60.0;

/// Rend le p99.
fn report(name: &str, mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    let p99 = times[times.len() * 99 / 100];
    println!(
        "{name} : {} pas, médiane {:.1} µs, p99 {p99:.1} µs, max {:.1} µs",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );
    p99
}

/// Pas entier d'un drone en l'air, avec ou sans météo.
fn steps(weather: Option<Arc<Weather>>) -> Vec<f64> {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let params = DroneParams::from_toml(text).expect("drone d'exemple");
    let start = State::new(&params, 100.0 * DVec3::Z, DQuat::IDENTITY);
    let mut sim = Sim::new(SimConfig {
        params,
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 1,
        damage: Level::Off,
    });
    sim.set_weather(weather).expect("drone au sol");
    let input = TickInput {
        motors: Some([0.28; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: Some(0.0),
    };
    (0..100_000)
        .map(|k| {
            // Retour en l'air avant de toucher le sol.
            if k % 1_000 == 0 {
                sim.set_state(start);
            }
            let clock = Instant::now();
            black_box(sim.advance(black_box(&input)));
            let us = clock.elapsed().as_secs_f64() * 1e6;
            assert!(k < 1_000 || sim.phase() == Phase::Flying);
            us
        })
        .collect()
}

fn main() -> ExitCode {
    let text = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
    let scenario = Scenario::from_toml(text).expect("scénario livré");
    let setup = Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: 0.0,
    };
    let weather = Arc::new(Weather::new(setup).expect("scénario correct"));
    // Quatre hélices et le centre.
    let arms = [
        (0.1, 0.1),
        (0.1, -0.1),
        (-0.1, 0.1),
        (-0.1, -0.1),
        (0.0, 0.0),
    ]
    .map(|(x, y)| dvec3(x, y, 0.0));
    let wind = (0..100_000u32)
        .map(|k| {
            let at = dvec3(0.02 * f64::from(k), 0.0, 3.0);
            let clock = Instant::now();
            let winds: [DVec3; 5] = arms.map(|arm| weather.wind(u64::from(k), black_box(at + arm)));
            black_box(winds);
            clock.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    let wind = report("vent, cinq points", wind);
    report("pas entier, sans météo", steps(None));
    let step = report("pas entier, venteux", steps(Some(weather)));
    // Écrit pour qu'un NaN échoue.
    let ok = wind < WIND_BUDGET && step < STEP_BUDGET;
    println!(
        "{} : p99 sous {WIND_BUDGET} µs pour le vent, {STEP_BUDGET} µs pour le pas",
        if ok {
            "✔ Budget tenu"
        } else {
            "✘ Budget dépassé"
        }
    );
    let judged = std::env::args().nth(1).as_deref() == Some("budget");
    ExitCode::from(u8::from(judged && !ok))
}
