//! Un pas de règles n'alloue rien : ce binaire de test compte les allocations.
mod common;
use common::*;
use drone_rules::*;
use glam::{DQuat, DVec3, dvec3};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });
struct Counting;

// SAFETY: délègue tout à `System` ; le compteur est une simple cellule du thread.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        COUNT.with(|c| c.set(c.get() + 1));
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn laps_crashes_and_respawns_allocate_nothing() {
    let gates = vec![
        gate("a", DVec3::X * 10.0, 0.0),
        gate("b", DVec3::X * 20.0, 0.0),
    ];
    let mut game = game(Kind::Race, course(gates), Some(ZONE));
    let pilot = Pilot {
        armed: true,
        ..Pilot::default()
    };
    let mut out = Events::new();
    let mut laps = 0;
    let before = COUNT.with(Cell::get);
    for k in 0..10_000u32 {
        // 1 000 pas par tour : aller dans les portiques, retour par au-dessus.
        let k = k % 1_000;
        let position = if k < 500 {
            dvec3(0.05 * f64::from(k), 0.0, 0.0)
        } else {
            dvec3(25.0 - 0.05 * f64::from(k - 500), 0.0, 50.0)
        };
        let tick = Tick {
            flying: true,
            position,
            velocity: DVec3::X * 50.0,
            attitude: DQuat::IDENTITY,
            sticks: None,
            impulse: if k == 700 { 10.0 } else { 0.0 },
            person: false,
            fragile: false,
            pilot: &pilot,
        };
        game.step(&tick, &mut out);
        let lap = |e: &GameEvent| matches!(e, GameEvent::Lap { .. });
        laps += out.iter().filter(|e| lap(e)).count();
        out.clear();
        std::hint::black_box(game.view());
    }
    game.respawned(Return::Asked, &mut out);
    let after = COUNT.with(Cell::get);
    assert_eq!((laps, after), (9, before));
}

/// Soixante-quatre zones et autant de conditions, toutes suivies à chaque pas ; l'essai change
/// d'étape, échoue, donne un conseil et recommence.
#[test]
fn a_full_lesson_allocates_nothing() {
    let mut f = teach(&heavy_lesson(), vec![]);
    let mut out = Events::new();
    let mut ends = 0;
    let pilot = f.pilot;
    let before = COUNT.with(Cell::get);
    for k in 0..10_000u32 {
        let k = k % 1_000;
        let tick = Tick {
            flying: true,
            position: HOME + DVec3::Z * f64::from(k) * 0.01,
            velocity: DVec3::X,
            attitude: DQuat::IDENTITY,
            sticks: Some([(f64::from(k) * 0.1).sin(); 4]),
            impulse: if k == 900 { 10.0 } else { 0.0 },
            person: false,
            fragile: false,
            pilot: &pilot,
        };
        f.game.step(&tick, &mut out);
        let end = |e: &LessonEvent| {
            matches!(
                e,
                LessonEvent::TryEnd {
                    advice: Some(_),
                    ..
                }
            )
        };
        ends += usize::from(f.game.lesson_event().as_ref().is_some_and(end));
        if k == 950 {
            f.game.respawned(Return::Asked, &mut out);
        }
        out.clear();
        std::hint::black_box(f.game.view());
    }
    let after = COUNT.with(Cell::get);
    assert_eq!((ends, after), (10, before));
}

/// Une poursuite entière, chute et reprise comprises, et la pose du drone de tête.
#[test]
fn a_chase_allocates_nothing() {
    let mut h = Hunt::new("normal");
    let setup = h.setup.clone();
    let before = COUNT.with(Cell::get);
    h.follow_for(9_000, 8.0);
    h.crash();
    let spot = h.asked.expect("reprise");
    h.resume();
    h.place_m = spot.along_m;
    h.follow_for(9_000, 8.0);
    let view = h.view();
    std::hint::black_box(setup.lead_pose(&view, h.ns));
    let after = COUNT.with(Cell::get);
    assert_eq!((view.again, after), (0, before));
}

/// Touches, chute et réapparition d'un duel.
#[test]
fn a_duel_allocates_nothing() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.news.reserve(64);
    let before = COUNT.with(Cell::get);
    m.run(2_100);
    m.crash(1);
    let asked = m.duel.ask(1);
    m.run(6_000);
    std::hint::black_box(m.duel.view());
    let after = COUNT.with(Cell::get);
    assert_eq!((asked, m.news.len(), after), (true, 3, before));
}
