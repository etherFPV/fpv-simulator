//! Leçons livrées : un bon vol réussit, un vol fautif échoue avec le conseil attendu. Les vrais
//! vols sont dans `scripts/vols.sh`.
mod common;
use common::*;
use drone_course::Gate;
use drone_rules::*;
use glam::{DVec3, dvec3};

const LESSONS: [&str; 5] = [
    include_str!("../../../../maps/ecole/lecons/lecon-1.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-2.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-3.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-4.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-5.toml"),
];

const FIELD: Zone = Zone {
    min: [0.0, 0.0],
    max: [300.0, 300.0],
};

fn begin(number: usize) -> Flying {
    begin_in(number, None)
}

/// Devant les portiques du terrain d'école : 4 m sur 3 m, tous les 15 m, posés au sol.
fn begin_in(number: usize, field: Option<Zone>) -> Flying {
    let gates = (0..5).map(|k| Gate {
        width_m: 4.0,
        height_m: 3.0,
        ..gate(&format!("g{}", k + 1), gate_center(k), 90.0)
    });
    let mut f = teach_in(LESSONS[number - 1], gates.collect(), field);
    f.pilot.assisted = number < 4;
    f.take_off();
    f
}

fn gate_center(k: usize) -> DVec3 {
    HOME + dvec3(25.0, 35.0 + 15.0 * k as f64, 1.5)
}

/// Seule fin d'essai, et texte de son conseil.
fn end(f: &Flying, number: usize) -> (Outcome, Option<String>) {
    let ends = f.ends();
    let [(_, outcome, advice)] = ends[..] else {
        panic!("{ends:?}");
    };
    let lesson = Lesson::from_toml(LESSONS[number - 1], "etherfpv.base").unwrap();
    let advice = advice.map(|k| lesson.advice[k as usize].text.fr.clone());
    (outcome, advice)
}

fn up(z: f64) -> DVec3 {
    HOME + DVec3::Z * z
}

/// Avance vers le nord de `from` à `to`, à 5 m/s.
fn forward(f: &mut Flying, from: f64, to: f64) {
    f.velocity = DVec3::Y * 5.0;
    let steps = ((to - from) / 0.005).round() as u32;
    f.fly((1..=steps).map(|k| up(2.0) + DVec3::Y * (from + 0.005 * f64::from(k))));
}

#[test]
fn the_files_agree() {
    for (k, text) in LESSONS.iter().enumerate() {
        let l = Lesson::from_toml(text, "etherfpv.base").unwrap();
        assert_eq!(l.id.name(), format!("lecon-{}", k + 1));
        assert_eq!(l.map.name(), "terrain-ecole");
        assert!(l.requires.iter().all(|r| r.name() == format!("lecon-{k}")));
        assert_eq!(Lesson::from_toml(&l.to_toml(), "autre").unwrap(), l);
    }
}

#[test]
fn lesson_1_controls_then_landing() {
    for (speed, expected) in [(0.5, Outcome::Success), (1.2, Outcome::Failed)] {
        let mut f = begin(1);
        f.stay(100, up(1.6));
        // Roulis, tangage, lacet ; à droite ou en avant d'abord.
        for k in [0, 1, 3] {
            for side in [0.4, -0.4] {
                // Trop peu : ne compte pas.
                f.sticks[k] = side / 2.0;
                let told = f.told.len();
                f.stay(50, up(1.6));
                assert_eq!(f.told.len(), told);
                f.sticks[k] = side;
                f.stay(50, up(1.6));
                assert_eq!(f.told.len(), told + 1);
            }
            f.sticks[k] = 0.0;
        }
        f.velocity = DVec3::Z * -speed;
        f.fly((0..200).map(|_| up(0.1)));
        f.impulse = 0.005;
        f.stay(600, up(0.0));
        let (outcome, advice) = end(&f, 1);
        assert_eq!(outcome, expected);
        let slower = "Descends plus doucement : baisse les gaz petit à petit.";
        assert_eq!(advice.as_deref(), (speed > 1.0).then_some(slower));
    }
}

#[test]
fn lesson_2_stay_in_the_bubble() {
    let center = HOME + dvec3(0.0, 5.0, 2.0);
    let mut f = begin(2);
    f.stay(10_002, center);
    assert_eq!(end(&f, 2), (Outcome::Success, None));
    // Sort toutes les neuf secondes ; gaz calmes, puis agités.
    let calmer = "Bouge les gaz moins vite, par petites touches.";
    for (shaken, advice) in [(false, None), (true, Some(calmer.into()))] {
        let mut f = begin(2);
        for k in 0..90_000u32 {
            if shaken {
                f.sticks[2] = if k / 150 % 2 == 0 { -0.3 } else { 0.1 };
            }
            let out = if k % 9_000 == 0 { 1.1 } else { 0.0 };
            f.stay(1, center + DVec3::X * out);
        }
        assert_eq!(end(&f, 2), (Outcome::TimeUp, advice));
    }
}

#[test]
fn lesson_3_forward_then_stop() {
    let mut f = begin(3);
    f.stay(10, up(2.0));
    forward(&mut f, 0.0, 19.0);
    f.stay(2_000, up(2.0) + DVec3::Y * 19.0);
    assert_eq!(end(&f, 3), (Outcome::Success, None));
    let mut f = begin(3);
    f.stay(10, up(2.0));
    // Ni dériver lentement dans le point, ni le traverser vite.
    forward(&mut f, 0.0, 19.0);
    f.velocity = DVec3::Y * 0.6;
    let drift = |k: u32| up(2.0) + DVec3::Y * (19.0 + 0.0006 * f64::from(k));
    f.fly((0..3_000).map(drift));
    forward(&mut f, 20.8, 23.9);
    assert_eq!(f.ends(), []);
    forward(&mut f, 23.9, 24.1);
    let late = "Redresse plus tôt : le drone glisse encore après.";
    assert_eq!(end(&f, 3), (Outcome::Failed, Some(late.into())));
}

/// 10 m/s vers le nord à cette hauteur, qui peut changer en route.
fn along(f: &mut Flying, metres: f64, height: impl Fn(f64) -> f64) {
    let steps = (metres / 0.01).round() as u32;
    f.fly((1..=steps).map(|k| {
        let y = 0.01 * f64::from(k);
        up(height(y)) + DVec3::Y * y
    }));
}

/// Monte à 3 m en passant par toutes les hauteurs, puis s'y arrête.
fn climb(f: &mut Flying) {
    f.fly((0..3_000).map(|k| up(0.001 * f64::from(k))));
    f.stay(1_000, up(3.0));
}

#[test]
fn lesson_4_hold_the_height() {
    let more = "Ajoute un peu de gaz en t'inclinant.";
    let less = "Baisse un peu les gaz dès que tu montes.";
    // Hauteur perdue ou gagnée en 100 m, autour de 3 m.
    for (change, outcome, advice) in [
        (0.0, Outcome::Success, None),
        (-0.9, Outcome::Success, None),
        (0.9, Outcome::Success, None),
        (-1.2, Outcome::Failed, Some(more)),
        (1.2, Outcome::Failed, Some(less)),
    ] {
        let mut f = begin(4);
        climb(&mut f);
        along(&mut f, 101.0, |y| 3.0 + change * y / 100.0);
        assert_eq!(end(&f, 4), (outcome, advice.map(Into::into)), "{change}");
    }
    // Un choc à bonne hauteur : le décollage n'est pas pris pour une descente.
    let mut f = begin(4);
    climb(&mut f);
    along(&mut f, 50.0, |_| 3.0);
    f.impulse = 10.0;
    f.fly([up(3.0) + DVec3::Y * 50.0]);
    assert_eq!(end(&f, 4), (Outcome::Crash, None));
}

/// Passe les cinq portiques, le dernier à cet écart de son centre, à droite et en haut.
fn through(f: &mut Flying, right: f64, above: f64) {
    for k in 0..5 {
        let off = if k == 4 {
            dvec3(right, 0.0, above)
        } else {
            DVec3::ZERO
        };
        let step = |j: i32| gate_center(k) + off + DVec3::Y * 0.01 * (f64::from(j) + 0.5);
        f.fly((-100..100).map(step));
    }
}

#[test]
fn lesson_5_through_the_gates() {
    let beyond = "Vise au-delà du portique, pas ses bords.";
    // Drone de 0,2 m de rayon. Marges : 1,3 m ; 0,3 m ; 0,1 m ; portique manqué.
    for (right, outcome, advice) in [
        (0.0, Outcome::Success, None),
        (1.5, Outcome::Success, None),
        (-1.7, Outcome::Failed, Some(beyond)),
        (2.5, Outcome::Failed, Some(beyond)),
    ] {
        let mut f = begin(5);
        through(&mut f, right, 0.0);
        assert_eq!(end(&f, 5), (outcome, advice.map(Into::into)), "{right}");
    }
    // Contournés de très loin : aucun n'est même vu comme manqué.
    let mut f = begin(5);
    f.fly((0..90_000).map(|k| gate_center(0) + dvec3(20.0, 0.001 * f64::from(k), 0.0)));
    let light = "Le temps est fini : traverse le portique allumé, ne le contourne pas.";
    assert_eq!(end(&f, 5), (Outcome::TimeUp, Some(light.into())));
    // Trop bas : dit au troisième essai, à la place du conseil général.
    let mut f = begin(5);
    let mut told = vec![];
    for _ in 0..3 {
        through(&mut f, 0.0, -1.2);
        told.push(f.ends().last().unwrap().2);
        f.respawn();
        f.take_off();
    }
    assert_eq!(told, [Some(2), Some(2), Some(1)]);
}

/// Un élève n'échoue jamais sans explication : toutes les leçons, toutes les fins.
#[test]
fn every_failure_is_explained() {
    type Act = fn(&mut Flying);
    let ways: [(Outcome, Act); 7] = [
        (Outcome::Crash, |f| {
            f.impulse = 10.0;
            f.fly([HOME]);
        }),
        (Outcome::TimeUp, |f| {
            f.stay(120_000, up(0.5));
        }),
        (Outcome::LeftMap, |f| {
            f.fly([HOME + DVec3::X * 500.0]);
        }),
        (Outcome::Respawned, |f| {
            f.respawn();
        }),
        (Outcome::ModeChanged, |f| {
            f.pilot.assisted ^= true;
            f.stay(1, HOME);
        }),
        (Outcome::Disarmed, |f| {
            f.pilot.armed = false;
            f.stay(5_001, HOME);
        }),
        (Outcome::Refused, |f| {
            f.game.conditions(Reasons::WEATHER);
            f.stay(1, HOME);
        }),
    ];
    for (k, text) in LESSONS.iter().enumerate() {
        let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap();
        for (outcome, act) in ways {
            let mut f = begin_in(k + 1, Some(FIELD));
            act(&mut f);
            let [(_, seen, advice)] = f.ends()[..] else {
                panic!("{} {outcome:?} : {:?}", lesson.id, f.ends());
            };
            assert_eq!(seen, outcome, "{}", lesson.id);
            let told = lesson.explain(seen, advice).unwrap();
            assert!(!told.fr.is_empty() && !told.en.is_empty());
        }
        // Consigne manquée : la leçon dit elle-même pourquoi, sans phrase générale.
        for fail in lesson.steps.iter().flat_map(|s| &s.fail) {
            let known = lesson
                .advice
                .iter()
                .any(|a| a.when == *fail && a.count == 1);
            assert!(known, "{} : {fail:?} sans conseil", lesson.id);
        }
        assert_eq!(lesson.explain(Outcome::Success, None), None);
    }
}

/// Moteurs coupés après le décollage : 5 s pour réarmer, puis l'essai s'arrête et le dit.
#[test]
fn motors_off_ends_the_try_after_five_seconds() {
    for (k, text) in LESSONS.iter().enumerate() {
        let mut f = begin(k + 1);
        for _ in 0..2 {
            f.pilot.armed = false;
            f.stay(5_000, HOME);
            assert_eq!(f.ends(), [], "leçon {}", k + 1);
            f.pilot.armed = true;
            f.stay(1, HOME);
        }
        f.pilot.armed = false;
        f.stay(5_001, HOME);
        let [(_, outcome, advice)] = f.ends()[..] else {
            panic!("leçon {} : {:?}", k + 1, f.ends());
        };
        let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap();
        let told = lesson.explain(outcome, advice).unwrap().fr;
        assert_eq!(told, "Les moteurs sont coupés : arme et recommence.");
    }
}
