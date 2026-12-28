//! Déroulement d'un essai : départ, étapes, fin, conseil, réapparition.
mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};

const BUBBLE: &str = r#"
[[zone]]
id = "bulle"
shape = "sphere"
center_m = [0.0, 0.0, 2.0]
radius_m = 1.0
"#;
const IN: &str = "{ measure = \"inside\", target = \"bulle\" }";
const NEVER: &str = "{ measure = \"height_m\", min = 900 }";

fn at(x: f64, z: f64) -> DVec3 {
    HOME + dvec3(x, 0.0, z)
}

fn lesson(rest: &str) -> Flying {
    teach(&lesson_text(&format!("{BUBBLE}{rest}")), vec![])
}

/// Une étape impossible, pour voir comment l'essai finit autrement.
fn endless() -> Flying {
    let mut f = lesson(&step_text(NEVER, ""));
    f.take_off();
    f
}

fn advice(when: &str, count: u8, last: u8) -> String {
    format!(
        "[[advice]]\nwhen = {when}\ncount = {count}\nlast = {last}\n\
         text = {{ fr = \"a\", en = \"b\" }}\n"
    )
}

fn outcomes(f: &Flying) -> Vec<Outcome> {
    f.ends().iter().map(|e| e.1).collect()
}

/// Baisse l'interrupteur d'armement.
fn lower(f: &mut Flying) {
    (f.pilot.armed, f.pilot.switch_up) = (false, false);
    f.fly([HOME]);
}

fn again(f: &mut Flying) {
    f.respawn();
    (f.pilot.armed, f.pilot.switch_up) = (true, true);
    f.impulse = 0.0;
    f.take_off();
}

#[test]
fn for_s_restarts_when_broken() {
    let held = "{ measure = \"inside\", target = \"bulle\", for_s = 10.0 }";
    let mut f = lesson(&step_text(held, ""));
    f.take_off();
    f.stay(9_900, at(0.0, 2.0));
    f.stay(1, at(0.0, 3.5));
    f.stay(9_900, at(0.0, 2.0));
    assert_eq!(f.ends(), []);
    f.stay(99, at(0.0, 2.0));
    assert_eq!(f.ends(), []);
    f.stay(1, at(0.0, 2.0));
    assert_eq!(outcomes(&f), [Outcome::Success]);
}

/// La durée déjà tenue ne passe ni à l'essai suivant, ni à l'étape suivante.
#[test]
fn a_new_try_or_step_starts_counting_again() {
    let held = "{ measure = \"inside\", target = \"bulle\", for_s = 1.0 }";
    let mut f = lesson(&step_text(held, ""));
    f.take_off();
    f.stay(900, at(0.0, 2.0));
    again(&mut f);
    f.stay(900, at(0.0, 2.0));
    assert_eq!(outcomes(&f), [Outcome::Respawned]);

    let fast = "{ measure = \"speed_mps\", min = 5, for_s = 0.5 }";
    let mut f = lesson(&(step_text(IN, "") + &step_text(NEVER, "") + &advice(fast, 1, 1)));
    f.take_off();
    f.fly([HOME; 300]);
    f.fly([at(0.0, 2.0)]);
    f.fly([HOME; 300]);
    f.respawn();
    assert_eq!(f.ends(), [(701, Outcome::Respawned, None)]);
}

#[test]
fn all_success_conditions_hold_together() {
    let both = format!("{IN}, {{ measure = \"speed_mps\", min = 5 }}");
    let mut f = lesson(&step_text(&both, ""));
    f.take_off();
    f.stay(10, at(0.0, 2.0));
    f.fly([HOME; 10]); // 10 m/s, mais dehors
    assert_eq!(f.ends(), []);
    f.fly([at(0.0, 2.0)]);
    assert_eq!(outcomes(&f), [Outcome::Success]);
}

/// Rien n'est compté avant le décollage, et le temps limite part de là.
#[test]
fn the_try_starts_at_takeoff() {
    let mut f = endless_on_the_ground();
    f.stay(70_000, HOME);
    assert_eq!(
        (f.told.len(), f.game.view().lesson.unwrap().step),
        (0, None)
    );
    f.impulse = 0.0;
    f.take_off();
    let start = f.steps;
    assert_eq!(f.told, [(start, LessonEvent::Step { index: 0 })]);
    assert_eq!(f.game.view().lesson.unwrap().step, Some(0));
    // Une pause n'use pas le temps.
    for _ in 0..5_000 {
        f.step(false, HOME);
    }
    f.stay(59_999, HOME);
    assert_eq!(f.ends(), []);
    f.stay(1, HOME);
    assert_eq!(f.ends(), [(start + 65_000, Outcome::TimeUp, None)]);
    // Une seule fin par essai.
    f.stay(70_000, HOME);
    assert_eq!(f.ends().len(), 1);
}

/// Le dernier pas du temps permis compte encore pour réussir, pas pour changer d'étape.
#[test]
fn the_last_moment_still_counts() {
    // Vraie au même instant que la première étape.
    let next = step_text("{ measure = \"height_m\", min = 1.5 }", "");
    for (next, expected) in [("", Outcome::Success), (&*next, Outcome::TimeUp)] {
        let mut f = lesson(&(step_text(IN, "") + next));
        f.take_off();
        f.stay(59_999, HOME);
        assert_eq!(f.ends(), []);
        f.stay(1, at(0.0, 2.0));
        assert_eq!(outcomes(&f), [expected]);
    }
}

/// Le chemin se mesure depuis l'endroit du décollage, pas depuis le départ.
#[test]
fn the_path_starts_where_the_try_starts() {
    let path = "{ measure = \"path_m\", min = 2.998 }";
    let mut f = lesson(&step_text(path, ""));
    f.stay(AIRBORNE, at(50.0, 1.0));
    f.fly((1..=299).map(|k| at(50.0 + 0.01 * f64::from(k), 1.0)));
    assert_eq!(f.ends(), []);
    f.fly([at(53.0, 1.0)]);
    assert_eq!(outcomes(&f), [Outcome::Success]);
}

fn endless_on_the_ground() -> Flying {
    let mut f = lesson(&step_text(NEVER, ""));
    f.impulse = 0.005;
    f
}

#[test]
fn soft_landing_does_not_end_the_try() {
    let mut f = endless();
    f.impulse = 0.8; // 1,6 m/s pour 0,5 kg
    f.fly([HOME]);
    f.impulse = 0.005;
    f.stay(2_000, HOME);
    assert_eq!(f.ends(), []);
    f.impulse = 1.1; // 2,2 m/s
    f.fly([HOME]);
    assert_eq!(outcomes(&f), [Outcome::Crash]);
}

#[test]
fn mode_change_ends_it() {
    let mut f = endless();
    f.pilot.assisted = true;
    f.fly([HOME]);
    assert_eq!(outcomes(&f), [Outcome::ModeChanged]);
    // Même quand la leçon accepte les deux : un essai se vole d'une seule façon.
    for assisted in [false, true] {
        let text = lesson_text(&format!("{BUBBLE}{}", step_text(NEVER, "")));
        let mut f = teach(&text.replace("\"acro\"", "\"any\""), vec![]);
        f.pilot.assisted = assisted;
        f.take_off();
        f.stay(100, HOME);
        assert_eq!(f.ends(), []);
        f.pilot.assisted = !assisted;
        f.fly([HOME]);
        assert_eq!(outcomes(&f), [Outcome::ModeChanged]);
    }
}

/// Le jeu demande le bon mode de vol, sans jamais le changer : le départ attend.
#[test]
fn the_wrong_flight_mode_never_starts() {
    for (asked, assisted, starts) in [
        ("acro", false, true),
        ("acro", true, false),
        ("angle", true, true),
        ("angle", false, false),
        ("any", true, true),
        ("any", false, true),
    ] {
        let text = lesson_text(&format!("{BUBBLE}{}", step_text(IN, "")));
        let text = text.replace("\"acro\"", &format!("\"{asked}\""));
        let mut f = teach(&text, vec![]);
        f.pilot.assisted = assisted;
        f.take_off();
        f.stay(100, at(0.0, 2.0));
        let view = f.game.view().lesson.unwrap();
        assert_eq!(view.wrong_flight, !starts, "{asked} {assisted}");
        assert_eq!(f.ends().len(), usize::from(starts), "{asked} {assisted}");
    }
}

/// Décoller en Acro puis basculer ne démarre rien : le jeu dit de se poser.
#[test]
fn the_right_mode_in_the_air_asks_to_land() {
    let text = lesson_text(&format!("{BUBBLE}{}", step_text(IN, "")));
    let mut f = teach(&text.replace("\"acro\"", "\"angle\""), vec![]);
    let land = |f: &Flying| f.game.view().lesson.unwrap().land_first;
    f.take_off();
    assert!(!land(&f), "d'abord changer de mode");
    f.pilot.assisted = true;
    f.stay(1, at(0.0, 2.0));
    assert!(land(&f));
    assert_eq!(f.told, []);
    f.pilot.armed = false;
    f.stay(1, HOME);
    assert!(!land(&f), "désarmé : prêt à redécoller");
    f.pilot.armed = true;
    f.take_off();
    f.stay(1, at(0.0, 2.0));
    assert!(!land(&f));
    assert_eq!(outcomes(&f), [Outcome::Success]);
}

/// Dégâts, vent, autre monde : la leçon ne compte pas. Un appareil non classé n'y change rien.
#[test]
fn damage_and_wind_are_refused_in_a_lesson() {
    for refused in [Reasons::DAMAGE, Reasons::WEATHER, Reasons::WORLD] {
        let mut f = lesson(&step_text(IN, ""));
        f.game.conditions(refused);
        f.take_off();
        f.stay(100, at(0.0, 2.0));
        assert_eq!(f.told, []);
        assert_eq!(f.game.view().lesson.unwrap().refused, refused);
        f.game.conditions(Reasons::default());
        again(&mut f);
        f.stay(1, at(0.0, 2.0));
        assert_eq!(outcomes(&f), [Outcome::Success]);
    }
    let mut f = lesson(&step_text(IN, ""));
    f.pilot.device = Device::Other;
    f.take_off();
    f.stay(1, at(0.0, 2.0));
    assert_eq!(outcomes(&f), [Outcome::Success]);
}

/// Vent ou dégâts arrivés pendant l'essai : il s'arrête, il ne peut plus réussir.
#[test]
fn conditions_refused_during_a_try_end_it() {
    let mut f = lesson(&step_text(IN, ""));
    f.take_off();
    // Les mêmes conditions, jugées de nouveau, n'arrêtent rien.
    f.game.conditions(Reasons::default());
    f.stay(1, HOME);
    assert_eq!(f.ends(), []);
    f.game.conditions(Reasons::WEATHER);
    f.stay(1, at(0.0, 2.0));
    assert_eq!(outcomes(&f), [Outcome::Refused]);
    assert_eq!(f.game.view().lesson.unwrap().step, None);
    f.game.conditions(Reasons::default());
    again(&mut f);
    f.stay(1, at(0.0, 2.0));
    assert_eq!(outcomes(&f)[1..], [Outcome::Success]);
}

#[test]
fn steps_reset_measures() {
    let path = "{ measure = \"path_m\", min = 2.998 }";
    let fly = "{ measure = \"speed_mps\", min = 5, for_s = 0.5 }";
    let mut f = lesson(&(step_text(path, "") + &step_text(path, "") + &step_text(fly, "")));
    f.take_off();
    let start = f.steps;
    // 1 cm par pas : 3 m tous les 300 pas. Seuil entre deux pas, loin de tout arrondi.
    f.fly((1..=1_099).map(|k| at(0.01 * f64::from(k) + 0.005, 0.0)));
    assert_eq!(f.ends(), []);
    f.fly([at(11.005, 0.0)]);
    let step = |n: usize, index: u32| (start + n, LessonEvent::Step { index });
    assert_eq!(f.told[..3], [step(0, 0), step(300, 1), step(600, 2)]);
    assert_eq!(f.ends(), [(start + 1_100, Outcome::Success, None)]);
}

/// Une seule condition d'échec suffit, et elle passe avant la réussite du même pas.
#[test]
fn one_fail_is_enough_and_comes_first() {
    let fails = "{ measure = \"height_m\", min = 950 }, { measure = \"height_m\", max = -1 }";
    let mut f = lesson(&step_text(NEVER, fails));
    f.take_off();
    f.fly([at(0.0, -1.0)]);
    assert_eq!(outcomes(&f), [Outcome::Failed]);
    let mut f = lesson(&step_text(IN, "{ measure = \"height_m\", min = 2 }"));
    f.take_off();
    f.fly([at(0.0, 2.0)]);
    assert_eq!(outcomes(&f), [Outcome::Failed]);
    // Un choc au même pas : c'est lui qui est dit.
    let mut f = lesson(&step_text(NEVER, IN));
    f.take_off();
    f.impulse = 1.1;
    f.fly([at(0.0, 2.0)]);
    assert_eq!(outcomes(&f), [Outcome::Crash]);
}

#[test]
fn disarming_ends_the_try_except_in_a_landing_step() {
    let landed = "{ measure = \"landed\" }";
    let mut f = lesson(&(step_text(IN, "") + &step_text(landed, "")));
    f.take_off();
    lower(&mut f);
    f.stay(5_000, HOME);
    assert_eq!(outcomes(&f), [Outcome::Disarmed]);

    again(&mut f);
    f.fly([at(0.0, 2.0)]);
    // Se poser et couper est ce qui est demandé : aucune limite de 5 s.
    lower(&mut f);
    f.stay(6_000, HOME);
    f.impulse = 0.005;
    f.stay(1, HOME);
    assert_eq!((f.ends().len(), f.requests), (1, 1));
    f.stay(600, HOME);
    assert_eq!(outcomes(&f)[1..], [Outcome::Success]);
    // L'essai fini, l'interrupteur déjà baissé fait réapparaître.
    assert_eq!(f.requests, 2);

    // Avant 5 s, rester désarmé ne finit rien et ne fait pas réapparaître.
    let mut f = endless();
    lower(&mut f);
    f.stay(2_000, HOME);
    assert_eq!((f.ends().len(), f.requests), (0, 0));
}

/// Après une fin, baisser l'interrupteur suffit, même en mouvement ; pendant l'essai, jamais.
#[test]
fn the_switch_restarts_only_after_the_end() {
    let mut f = endless();
    f.stay(1_000, HOME);
    assert_eq!(f.requests, 0);
    f.impulse = 1.1;
    f.fly([HOME]);
    f.impulse = 0.0;
    f.fly([HOME; 100]);
    assert_eq!((f.ends().len(), f.requests), (1, 0));
    lower(&mut f);
    assert_eq!(f.requests, 1);
    again(&mut f);
    assert_eq!(f.told.last().unwrap().1, LessonEvent::Step { index: 0 });
}

#[test]
fn respawning_ends_a_running_try_once() {
    let mut f = endless();
    f.respawn();
    assert_eq!(outcomes(&f), [Outcome::Respawned]);
    // Pas décollé : rien à finir.
    f.respawn();
    assert_eq!(f.ends().len(), 1);
}

const HIGH: &str = "{ measure = \"height_m\", min = 10 }";
const FAST: &str = "{ measure = \"speed_mps\", min = 5 }";

/// Un essai raté, en passant en haut ou vite.
fn miss(f: &mut Flying, high: bool, fast: bool) -> LessonEvent {
    again(f);
    if high {
        f.stay(1, at(0.0, 10.0));
    }
    if fast {
        f.fly([HOME]);
    }
    f.velocity = DVec3::ZERO;
    f.impulse = 1.1;
    f.fly([HOME]);
    f.velocity = DVec3::X * 10.0;
    f.told.last().unwrap().1
}

fn end(advice: Option<u32>, seen: u8, of: u8) -> LessonEvent {
    LessonEvent::TryEnd {
        outcome: Outcome::Crash,
        advice,
        seen,
        of,
    }
}

#[test]
fn advice_order_and_count() {
    let mut f = lesson(&(step_text(NEVER, "") + &advice(HIGH, 1, 1) + &advice(FAST, 1, 1)));
    assert_eq!(miss(&mut f, true, true), end(Some(0), 1, 1));
    assert_eq!(miss(&mut f, false, true), end(Some(1), 1, 1));
    assert_eq!(miss(&mut f, false, false), end(None, 0, 0));

    // Vu seulement au pas du choc : c'est souvent là que tout se voit.
    again(&mut f);
    f.velocity = DVec3::ZERO;
    f.impulse = 1.1;
    f.fly([at(0.0, 10.0)]);
    assert_eq!(f.told.last().unwrap().1, end(Some(0), 1, 1));

    // Quatre fois sur cinq : rien au troisième échec.
    let mut f = lesson(&(step_text(NEVER, "") + &advice(HIGH, 4, 5)));
    for _ in 0..3 {
        assert_eq!(miss(&mut f, true, false), end(None, 0, 0));
    }
    assert_eq!(miss(&mut f, true, false), end(Some(0), 4, 4));
    assert_eq!(miss(&mut f, true, false), end(Some(0), 5, 5));
    // Une habitude absente de cet essai n'explique pas cet échec.
    assert_eq!(miss(&mut f, false, false), end(None, 0, 0));
}

/// Un essai réussi compte dans les derniers essais, mais ne donne aucun conseil.
#[test]
fn no_advice_after_a_success() {
    let tips = advice(FAST, 2, 2) + &advice(FAST, 1, 1);
    let mut f = lesson(&(step_text(IN, "") + &tips));
    f.take_off();
    f.fly([HOME, at(0.0, 2.0)]);
    let won = LessonEvent::TryEnd {
        outcome: Outcome::Success,
        advice: None,
        seen: 0,
        of: 0,
    };
    assert_eq!(f.told.last().unwrap().1, won);
    assert_eq!(miss(&mut f, false, true), end(Some(0), 2, 2));
}

/// Une carte sans passage : refus avant le vol, pas une leçon impossible.
#[test]
fn a_gate_lesson_needs_gates() {
    let text = lesson_text(&step_text("{ measure = \"gates_passed\", min = 1 }", ""));
    let lesson = Lesson::from_toml(&text, "etherfpv.base").unwrap();
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    let made = Game::teach(lesson.into(), course(vec![]).into(), None, body, 0);
    assert!(matches!(made, Err(GameError::NoCourse)));
}

#[test]
fn leaving_the_map_fails_the_try() {
    let text = lesson_text(&step_text(NEVER, ""));
    let mut f = teach_in(&text, vec![], Some(ZONE_AROUND_HOME));
    f.take_off();
    f.fly([at(200.0, 0.0)]);
    assert_eq!(outcomes(&f), [Outcome::LeftMap]);
}

const ZONE_AROUND_HOME: Zone = Zone {
    min: [0.0, -50.0],
    max: [200.0, 150.0],
};
