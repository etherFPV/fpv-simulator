//! Coût d'un pas de règles : parcours de 1 000 portiques, un passage tous les 20 pas ; puis leçon
//! de 64 zones et 64 conditions.
//! `cout_regles budget` : échoue si le p99 atteint le budget. À lancer par `scripts/mesurer.sh`.
use drone_course::{Course, Direction, Gate, GateKind, Pass, Start};
use drone_rules::*;
use glam::{DQuat, DVec3, dvec3};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

const BUDGET_US: f64 = 10.0;
const GATES: u32 = 1_000;
/// Mètres entre deux portiques, et par pas.
const APART: f64 = 1.6;
const PACE: f64 = 0.08;

fn main() -> ExitCode {
    let gates = (0..GATES).map(|k| Gate {
        id: format!("g{k}"),
        kind: GateKind::Gate,
        center_m: [APART * f64::from(k), 0.0, 1.0],
        azimuth_deg: 0.0,
        tilt_deg: 0.0,
        width_m: 2.0,
        height_m: 2.0,
        side: None,
    });
    let gates: Vec<_> = gates.collect();
    let pass = |g: &Gate| Pass {
        gate: g.id.clone(),
        direction: Direction::Forward,
    };
    let course = Course {
        schema: 1,
        start: Start {
            position_m: [0.0; 3],
            azimuth_deg: 0.0,
        },
        passes: gates.iter().map(pass).collect(),
        gates,
        finish: 0,
        default_laps: 1,
    };
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
    let mode = Mode::from_toml(text, "etherfpv.base").expect("mode livré");
    let zone = Zone {
        min: [-100.0; 2],
        max: [2_000.0; 2],
    };
    let body = Body {
        mass_kg: 0.7,
        radius_m: 0.2,
    };
    let game = Game::new(Arc::new(mode), Arc::new(course), Some(zone), body, 0);
    let mut game = game.expect("parcours présent");
    let pilot = Pilot {
        armed: true,
        ..Pilot::default()
    };
    let (mut out, mut passes, mut times) = (Events::new(), 0, vec![]);
    for k in 0..200_000u32 {
        // Le retour au début se fait par au-dessus.
        let s = PACE * f64::from(k % 20_100) - 1.0;
        let z = if s < APART * f64::from(GATES) {
            1.0
        } else {
            50.0
        };
        let tick = Tick {
            flying: true,
            position: dvec3(s, 0.0, z),
            velocity: DVec3::X * 80.0,
            attitude: DQuat::IDENTITY,
            sticks: None,
            impulse: 0.0,
            person: false,
            fragile: false,
            pilot: &pilot,
        };
        let start = Instant::now();
        std::hint::black_box(game.step(&tick, &mut out));
        std::hint::black_box(game.view());
        times.push(start.elapsed().as_secs_f64() * 1e6);
        let gate = |e: &&GameEvent| matches!(e, GameEvent::Gate { .. });
        passes += out.iter().filter(gate).count();
        out.clear();
    }
    let race = report("Course", &format!("{passes} passages"), times);
    let lesson = lesson(body, &pilot);
    let judged = std::env::args().nth(1).as_deref() == Some("budget");
    let slow = race.max(lesson) >= BUDGET_US;
    ExitCode::from(u8::from(judged && slow || passes < 9_000))
}

/// p99, en µs.
fn lesson(body: Body, pilot: &Pilot) -> f64 {
    let text = include_str!("../tests/common/lecon-pleine.toml");
    let lesson = Lesson::from_toml(text, "etherfpv.base").expect("leçon permise");
    let course = Course {
        schema: 1,
        start: Start {
            position_m: [0.0; 3],
            azimuth_deg: 0.0,
        },
        gates: vec![],
        passes: vec![],
        finish: 0,
        default_laps: 0,
    };
    let game = Game::teach(Arc::new(lesson), Arc::new(course), None, body, 0);
    let mut game = game.expect("leçon sans portique");
    let (mut out, mut times, mut running) = (Events::new(), vec![], 0u32);
    for k in 0..50_000u32 {
        let tick = Tick {
            flying: true,
            position: DVec3::Z * 3.0,
            velocity: DVec3::X,
            attitude: DQuat::IDENTITY,
            sticks: Some([(f64::from(k) * 0.1).sin(); 4]),
            impulse: 0.0,
            person: false,
            fragile: false,
            pilot,
        };
        let start = Instant::now();
        std::hint::black_box(game.step(&tick, &mut out));
        std::hint::black_box(game.view());
        times.push(start.elapsed().as_secs_f64() * 1e6);
        let step = game.view().lesson.and_then(|l| l.step);
        running += u32::from(step == Some(1));
        out.clear();
    }
    assert!(running > 49_000, "la leçon n'a pas tourné : {running} pas");
    report("Leçon", "64 zones, 64 conditions", times)
}

fn report(name: &str, what: &str, mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    let p99 = times[times.len() * 99 / 100];
    println!(
        "{name} : {} pas, {what}, médiane {:.2} µs, p99 {p99:.2} µs, max {:.1} µs (budget {BUDGET_US} µs)",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );
    p99
}
