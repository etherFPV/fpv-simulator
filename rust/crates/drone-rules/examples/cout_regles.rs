//! Coût d'un pas de règles sur un parcours de 1 000 portiques, un passage tous les 20 pas.
//! `cout_regles budget` : échoue si le p99 atteint le budget. À lancer par `scripts/mesurer.sh`.
use drone_course::{Course, Direction, Gate, GateKind, Pass, Start};
use drone_rules::*;
use glam::{DVec3, dvec3};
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
            impulse: 0.0,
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
    times.sort_by(f64::total_cmp);
    let p99 = times[times.len() * 99 / 100];
    println!(
        "Règles : {} pas, {passes} passages, médiane {:.2} µs, p99 {p99:.2} µs, max {:.1} µs (budget {BUDGET_US} µs)",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );
    let judged = std::env::args().nth(1).as_deref() == Some("budget");
    ExitCode::from(u8::from(judged && p99 >= BUDGET_US || passes < 9_000))
}
