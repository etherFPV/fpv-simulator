//! Défauts des adversaires, sans Betaflight.
use content_id::ContentId;
use drone_core::State;
use drone_params::DroneParams;
use drone_pilot::hover;
use drone_pilot::level::Level;
use drone_pilot::rates::Rates;
use drone_pilot::track::{Track, path};
use drone_runtime::catalog::ContentCatalog;
use glam::{DQuat, DVec3};
use map_format::{Trace, TracePoint};
use std::path::Path;

const LEVELS: [&str; 3] = ["debutant", "moyen", "bon"];
/// Place au portique donnée aux essais, en mètres.
const ROOM_M: f64 = 0.45;

fn id(name: &str) -> ContentId {
    ContentId::resolve(name, "etherfpv.base").unwrap()
}

fn open() -> (ContentCatalog, DroneParams, String) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
    let catalog = ContentCatalog::open(&base).unwrap();
    let drone = catalog.drone(&id("5inch-6s")).unwrap();
    (catalog, drone.params, drone.settings)
}

fn spoiled(trace: &Trace, name: &str, seed: u64) -> (Vec<TracePoint>, f64) {
    let mut points = path(&trace.approach, &trace.points, 3);
    let lap_m = trace.points[trace.points.len() - 1].along_m;
    let level = Level::named(name).unwrap();
    let delay_s = level.spoil(&mut points, lap_m, ROOM_M, seed);
    (points, delay_s)
}

/// Mêmes mesures : le drone est posé sur le tracé sans défaut, à la vitesse prévue.
fn sticks(trace: &Trace, params: &DroneParams, settings: &str, seed: u64) -> Vec<([f64; 3], f64)> {
    let (points, _) = spoiled(trace, "moyen", seed);
    let rates = Rates::read(settings).unwrap();
    let mut track = Track::new(&points, 0.65, hover::table(params), rates);
    let steps = path(&trace.approach, &trace.points, 3);
    let steps = steps.iter().map(|p| {
        let mut s = State::new(params, p.position_m.into(), DQuat::IDENTITY);
        s.velocity = 0.65 * p.speed_mps * DVec3::from(p.direction);
        track.steer(&s)
    });
    steps.collect()
}

#[test]
fn same_seed_same_sticks() {
    let (catalog, params, settings) = open();
    let trace = catalog.trace(&id("anneau-10"), &params).unwrap();
    let fly = |seed| sticks(&trace, &params, &settings, seed);
    let first = fly(7);
    assert!(first == fly(7), "une autre source de hasard que la graine");
    assert!(first != fly(8), "la graine ne sert pas");
}

#[test]
fn faults_leave_room_and_never_stop_the_drone() {
    let (catalog, params, _) = open();
    let trace = catalog.trace(&id("bando"), &params).unwrap();
    let clean = path(&trace.approach, &trace.points, 3);
    let mut slowed = [0; 3];
    for (k, name) in LEVELS.iter().enumerate() {
        for seed in 0..50 {
            let (points, delay_s) = spoiled(&trace, name, seed);
            assert!((0.1..=0.7).contains(&delay_s));
            for (a, b) in clean.iter().zip(&points) {
                let shift = DVec3::from(a.position_m).distance(b.position_m.into());
                assert!(shift <= ROOM_M / 3.0 + 1e-9, "{name} : {shift} m");
                assert!((0.59 * a.speed_mps..=a.speed_mps).contains(&b.speed_mps));
            }
            slowed[k] += usize::from(
                clean
                    .iter()
                    .zip(&points)
                    .any(|(a, b)| a.speed_mps != b.speed_mps),
            );
        }
    }
    let [beginner, medium, good] = slowed;
    assert!(
        beginner == 50 && beginner > medium && medium > good,
        "{slowed:?}"
    );
}

#[test]
fn a_trace_is_for_one_drone_and_one_map() {
    let (catalog, params, _) = open();
    let other = catalog.drone(&id("whoop-65-1s")).unwrap().params;
    let changed = DroneParams {
        body: drone_params::Body {
            mass_kg: 1.1 * params.body.mass_kg,
            ..params.body.clone()
        },
        ..params.clone()
    };
    let refused = |map: &str, p: &DroneParams| catalog.trace(&id(map), p).unwrap_err().to_string();
    assert!(refused("bando", &other).contains("aucun tracé"));
    assert!(refused("piece", &params).contains("aucun tracé"));
    assert!(refused("bando", &changed).contains("autre drone"));
}

/// Au sommet de la bosse d'`anneau-10`, la force voulue est faible : une bouffée de 5 ms, celle que
/// donnent les hélices en pleine manœuvre, ne doit pas retourner le drone.
/// Manche déplacé de 0,33 sans lissage, de 0,10 avec : la limite est entre les deux.
#[test]
fn a_brief_push_of_the_air_does_not_flip_the_drone() {
    let (catalog, params, settings) = open();
    let trace = catalog.trace(&id("anneau-10"), &params).unwrap();
    let points = path(&trace.approach, &trace.points, 3);
    let top = (0..points.len())
        .max_by(|a, b| f64::total_cmp(&points[*a].position_m[2], &points[*b].position_m[2]))
        .unwrap();
    let p = &points[top];
    let mut s = State::new(&params, p.position_m.into(), DQuat::IDENTITY);
    s.velocity = 0.85 * p.speed_mps * DVec3::from(p.direction);
    let rates = Rates::read(&settings).unwrap();
    let mut track = Track::new(&points, 0.85, hover::table(&params), rates);
    // Il s'incline d'abord comme le pilote le demande.
    let mut calm = [0.0; 3];
    for _ in 0..2000 {
        calm = track.steer(&s).0;
        let turn = DVec3::new(calm[0], calm[1], 0.0);
        s.attitude = (s.attitude * DQuat::from_scaled_axis(0.02 * turn)).normalize();
    }
    s.specific_force = 10.0 * DVec3::X;
    let pushed = (0..5).map(|_| track.steer(&s).0).last().unwrap();
    let moved = calm.iter().zip(pushed).map(|(a, b)| (a - b).abs());
    let moved = moved.fold(0.0, f64::max);
    assert!(
        moved < 0.2,
        "manches déplacés de {moved} : {calm:?}, {pushed:?}"
    );
}

/// Poussé vers le haut entre les portiques 7 et 8 d'`anneau-10`, gaz au minimum : le drone ne se
/// jette pas vers le sol. Position et vitesse d'un vol qui se retournait. Sans la règle, le pilote
/// demande la rotation la plus forte.
#[test]
fn without_thrust_it_turns_slowly() {
    let (catalog, params, settings) = open();
    let trace = catalog.trace(&id("anneau-10"), &params).unwrap();
    let points = path(&trace.approach, &trace.points, 1);
    let place = DVec3::new(18.2, 42.4, 0.76);
    let far = |k: &usize| place.distance(points[*k].position_m.into());
    let near = (0..points.len())
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap();
    let p = &points[near];
    let mut s = State::new(&params, p.position_m.into(), DQuat::IDENTITY);
    s.position.z += 0.24;
    s.velocity = 0.85 * p.speed_mps * DVec3::from(p.direction) + 0.9 * DVec3::Z;
    let rates = Rates::read(&settings).unwrap();
    let mut track = Track::new(&points, 0.85, hover::table(&params), rates.clone());
    let steps = points[..=near].windows(2);
    let along = steps.map(|w| DVec3::from(w[0].position_m).distance(w[1].position_m.into()));
    track.seek(along.sum());
    let sticks = track.steer(&s).0;
    let asked = [0, 1].map(|axis| rates.requested(axis, sticks[axis]));
    let share = asked[0].hypot(asked[1]) / rates.requested(0, 1.0);
    println!("part de la rotation la plus forte : {share:.2}");
    assert!(share < 0.6, "{asked:.0?} °/s demandés");
}

/// Ce qui est accepté en plongée, à la plus forte descente d'`anneau-10` (14°) : placé et à la
/// vitesse prévue, il tourne sans être ralenti ; trop haut, il tourne lentement, mais encore.
#[test]
fn a_dive_too_high_turns_slowly_but_still_turns() {
    let (catalog, params, settings) = open();
    let trace = catalog.trace(&id("anneau-10"), &params).unwrap();
    let points = path(&trace.approach, &trace.points, 1);
    let steepest = (0..points.len())
        .min_by(|a, b| f64::total_cmp(&points[*a].direction[2], &points[*b].direction[2]))
        .unwrap();
    let p = &points[steepest];
    let steps = points[..=steepest].windows(2);
    let along = steps.map(|w| DVec3::from(w[0].position_m).distance(w[1].position_m.into()));
    let along: f64 = along.sum();
    let share = |too_high_m: f64| {
        let mut s = State::new(&params, p.position_m.into(), DQuat::IDENTITY);
        s.position.z += too_high_m;
        s.velocity = 0.85 * p.speed_mps * DVec3::from(p.direction);
        let rates = Rates::read(&settings).unwrap();
        let mut track = Track::new(&points, 0.85, hover::table(&params), rates.clone());
        track.seek(along);
        let sticks = track.steer(&s).0;
        let asked = [0, 1].map(|axis| rates.requested(axis, sticks[axis]));
        asked[0].hypot(asked[1]) / rates.requested(0, 1.0)
    };
    let placed = share(0.0);
    let high = [0.4, 0.6].map(share);
    println!("part de la rotation la plus forte : {placed:.2}, puis {high:.2?}");
    assert!(placed > 0.6, "ralenti sans raison : {placed}");
    assert!(
        high.iter().all(|h| (0.2..0.5).contains(h)),
        "0,4 et 0,6 m trop haut : {high:?}"
    );
}
