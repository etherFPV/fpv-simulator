//! Leçons livrées : un bon vol réussit, un vol fautif échoue avec le conseil attendu. Les vrais
//! vols sont dans `scripts/vols.sh`.
mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};

const LESSONS: [&str; 3] = [
    include_str!("../../../../maps/ecole/lecons/lecon-1.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-2.toml"),
    include_str!("../../../../maps/ecole/lecons/lecon-3.toml"),
];

fn begin(number: usize) -> Flying {
    let mut f = teach(LESSONS[number - 1], vec![]);
    f.pilot.assisted = true;
    f.take_off();
    f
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
