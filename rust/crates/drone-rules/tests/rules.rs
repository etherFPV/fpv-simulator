mod common;
use common::*;
use drone_course::{GateKind, Side};
use drone_rules::*;
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::PI;

/// Deux portiques vers l'est, à x = 10 et x = 20.
fn two() -> Game {
    let gates = vec![
        gate("a", DVec3::X * 10.0, 0.0),
        gate("b", DVec3::X * 20.0, 0.0),
    ];
    game(Kind::Race, course(gates), Some(ZONE))
}

/// Vers l'est, 10 m/s, de `from` à `to`, à la hauteur `z`.
fn east(from: f64, to: f64, z: f64) -> impl Iterator<Item = DVec3> {
    let steps = ((to - from) / 0.01).round() as u32;
    (0..=steps).map(move |k| dvec3(from + 0.01 * f64::from(k), 0.0, z))
}

/// Un tour, puis retour au début par au-dessus.
fn lap(f: &mut Flying) {
    f.fly(east(5.0, 25.0, 0.0));
    f.fly([dvec3(25.0, 0.0, 50.0), dvec3(5.0, 0.0, 50.0)]);
}

#[test]
fn respawn_never_validates() {
    let mut f = Flying::new(two());
    lap(&mut f);
    lap(&mut f);
    lap(&mut f);
    assert_eq!(f.laps().len(), 2);
    // Choc entre les deux portiques ; le départ est de l'autre côté du premier.
    f.fly(east(5.0, 15.0, 0.0));
    assert_eq!((f.passes().len(), f.laps().len()), (7, 3));
    f.respawn();
    f.fly([DVec3::X * 21.0]);
    // Choc avant la ligne, départ juste après : la ligne n'est pas franchie non plus.
    f.fly([DVec3::X * 21.0 + DVec3::Z * 50.0, DVec3::X * 9.0]);
    f.respawn();
    f.fly([DVec3::X * 11.0, DVec3::X * 5.0]);
    assert_eq!(f.passes().len(), 7);
    // La série repart de zéro : les deux premiers tours n'ont pas de temps sur trois.
    for _ in 0..4 {
        lap(&mut f);
    }
    let three: Vec<_> = f.laps().iter().map(|(_, t)| t.is_some()).collect();
    assert_eq!(three, [false, false, true, false, false, true]);
}

#[test]
fn slowdown_of_21_ms_is_unranked_19_is_not() {
    for (late_ns, expected) in [(19_000_000, 0), (21_000_000, Reasons::SLOWED.0)] {
        let mut f = Flying::new(two());
        // Avant la ligne : ne compte pas.
        f.game.lost(1_000_000_000);
        lap(&mut f);
        lap(&mut f);
        f.game.lost(late_ns - 1_000_000);
        f.game.lost(1_000_000);
        (0..4).for_each(|_| lap(&mut f));
        let laps = f.laps();
        let seen: Vec<_> = laps.iter().map(|(l, _)| l.unranked.0).collect();
        assert_eq!(seen, [0, expected, 0, 0, 0]);
        // Au milieu de la première série, au début de la suivante, puis plus du tout.
        let three: Vec<_> = laps.iter().map(|(_, t)| t.map(|t| t.unranked.0)).collect();
        let expected = Some(expected);
        assert_eq!(three, [None, None, expected, expected, Some(0)]);
    }
}

#[test]
fn conditions_unrank_and_a_change_cancels_the_lap() {
    let mut f = Flying::new(two());
    f.game.conditions(Reasons::WEATHER);
    f.pilot.device = Device::Other;
    lap(&mut f);
    lap(&mut f);
    let mut both = Reasons::WEATHER;
    both |= Reasons::DEVICE;
    assert_eq!(f.laps()[0].0.unranked, both);
    assert_eq!(f.game.view().unranked, both);
    // Changement en plein tour : le passage de la ligne qui suit est un départ.
    f.game.conditions(Reasons::default());
    lap(&mut f);
    assert_eq!(f.laps().len(), 1);
}

/// Aucun mode livré n'est une course non classée, mais une extension peut en donner une.
#[test]
fn an_unranked_mode_says_so() {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
    let mode = Mode::from_toml(&text.replace("ranked = true", "ranked = false"), "a").unwrap();
    let gates = vec![
        gate("a", DVec3::X * 10.0, 0.0),
        gate("b", DVec3::X * 20.0, 0.0),
    ];
    let body = Body {
        mass_kg: 1.0,
        radius_m: 0.1,
    };
    let mut game = Game::new(mode.into(), course(gates).into(), None, body, 0).unwrap();
    game.conditions(Reasons::default());
    let mut f = Flying::new(game);
    lap(&mut f);
    lap(&mut f);
    assert_eq!(f.laps()[0].0.unranked, Reasons::MODE);
}

/// Avant la ligne aussi, le pilote sait que son appareil n'est pas classé.
#[test]
fn the_device_is_judged_before_the_line() {
    let mut f = Flying::new(two());
    f.fly([DVec3::ZERO]);
    assert_eq!(f.game.view().unranked, Reasons::default());
    f.pilot.device = Device::Other;
    f.fly([DVec3::ZERO]);
    assert_eq!(f.game.view().unranked, Reasons::DEVICE);
    // Le changement a lieu avant la ligne : le tour qui part ensuite est propre.
    f.pilot.device = Device::Gamepad;
    lap(&mut f);
    lap(&mut f);
    let lap = f.laps()[0].0;
    assert_eq!(
        (lap.device, lap.unranked),
        (Device::Gamepad, Reasons::default())
    );
}

#[test]
fn missed_gate() {
    let missed = |g: drone_course::Gate, y: f64| {
        let mut f = Flying::new(game(
            Kind::Race,
            course(vec![g, gate("loin", DVec3::Y * 500.0, 0.0)]),
            None,
        ));
        f.fly([dvec3(-0.1, y, 0.0), dvec3(0.1, y, 0.0)]);
        f.fly([dvec3(-0.1, y, 90.0), dvec3(-0.1, 0.0, 0.0)]);
        let found = f.seen.iter().find_map(|e| match e {
            GameEvent::GateMissed { left_m, .. } => Some(*left_m),
            _ => None,
        });
        // Il reste attendu : franchi ensuite, il compte.
        f.fly([dvec3(0.1, 0.0, 0.0)]);
        (found, f.passes().len())
    };
    let gate = || gate("a", DVec3::ZERO, 0.0); // 2 m de large
    assert_eq!(missed(gate(), 3.8), (Some(3.8), 1));
    assert_eq!(missed(gate(), 4.2), (None, 1));
    // À l'envers : ni franchi, ni manqué.
    let mut back = gate();
    back.azimuth_deg = 180.0;
    assert_eq!(missed(back, 3.8), (None, 0));
    let mut flag = gate();
    (flag.kind, flag.side) = (GateKind::Flag, Some(Side::Right));
    assert_eq!(missed(flag, 3.8), (None, 1));
    let mut hurdle = gate();
    (hurdle.kind, hurdle.center_m[2]) = (GateKind::Hurdle, -1.0);
    assert_eq!(missed(hurdle, 1.5), (None, 1));
}

#[test]
fn margin_is_measured_from_the_edge_of_the_drone() {
    let mut f = Flying::new(two());
    f.fly([dvec3(9.99, -0.7, 0.1), dvec3(10.01, -0.7, 0.1)]);
    let margin = f.seen.iter().find_map(|e| match e {
        GameEvent::Gate { margin_m, .. } => *margin_m,
        _ => None,
    });
    // 1 m de demi-largeur, 0,7 m de côté, 0,2 m de rayon.
    assert!((margin.unwrap() - 0.1).abs() < 1e-9);
}

/// Désarme, puis reste immobile une seconde.
fn lower(f: &mut Flying, at: DVec3) {
    (f.pilot.armed, f.pilot.switch_up) = (false, false);
    f.stay(1_000, at);
}

#[test]
fn lowering_the_switch_respawns_once() {
    let at = DVec3::X;
    let mut f = Flying::new(two());
    f.fly([at]);
    // Armé et immobile : rien.
    f.stay(1_000, at);
    assert_eq!(f.requests, 0);
    lower(&mut f, at);
    assert_eq!(f.requests, 1);
    // Au départ, encore jamais armé : rien à refaire.
    f.respawn();
    lower(&mut f, at);
    assert_eq!(f.requests, 1);
    // Désarmé par Betaflight, interrupteur levé : attendre. Baissé, mais en mouvement : aussi.
    let mut f = Flying::new(two());
    f.fly([at]);
    f.pilot.armed = false;
    f.stay(1_000, at);
    f.pilot.switch_up = false;
    f.fly(std::iter::repeat_n(at, 1_000));
    assert_eq!(f.requests, 0);
}

#[test]
fn free_flight_respawns_only_after_a_crash() {
    let at = DVec3::X;
    let start = || {
        let mut f = Flying::new(game(Kind::Free, course(vec![]), Some(ZONE)));
        f.fly([at]);
        f
    };
    let crash = |f: &mut Flying| {
        f.impulse = 1.1; // 2,2 m/s pour 0,5 kg
        f.fly([at, at, at]);
        f.impulse = 0.0;
    };
    let mut f = start();
    lower(&mut f, at);
    assert_eq!(f.requests, 0);

    let mut f = start();
    crash(&mut f);
    let crashes = f.count(GameEvent::Crash { speed_mps: 2.2 });
    assert_eq!((crashes, f.game.view().crashes), (1, 1));
    lower(&mut f, at);
    assert_eq!(f.requests, 1);
    // Réarmé après un choc : il en faut un nouveau.
    let mut f = start();
    crash(&mut f);
    f.pilot.armed = false;
    f.fly([at]);
    f.pilot.armed = true;
    f.fly([at]);
    lower(&mut f, at);
    assert_eq!(f.requests, 0);
}

/// 5 cm de rayon, sur le même parcours que `two`.
fn small() -> Flying {
    let gates = vec![
        gate("a", DVec3::X * 10.0, 0.0),
        gate("b", DVec3::X * 20.0, 0.0),
    ];
    Flying::new(sized(Kind::Race, course(gates), Some(ZONE), 0.05))
}

#[test]
fn a_small_drone_bounces_at_a_speed_that_counts_for_a_big_one() {
    for (mut f, mps, crashes) in [
        (Flying::new(two()), 3.0, 1),
        (small(), 3.0, 0),
        (small(), 4.5, 1),
    ] {
        f.impulse = 0.5 * mps;
        f.fly([DVec3::X]);
        assert_eq!(f.game.view().crashes, crashes, "{mps} m/s");
    }
}

/// Un tour, avec un arrêt sur le dos entre les deux portiques. `helped` : le jeu le redresse.
fn overturned_lap(helped: bool) -> Flying {
    let mut f = small();
    f.fly(east(5.0, 15.0, 0.0));
    f.attitude = DQuat::from_rotation_x(PI);
    lower(&mut f, DVec3::X * 15.0);
    assert_eq!((f.requests, f.last_request), (1, Some(Request::Upright)));
    f.attitude = DQuat::IDENTITY;
    if helped {
        let mut out = Events::new();
        f.game.uprighted(DVec3::X * 15.0, &mut out);
        f.seen.extend(out);
        // Posé et désarmé, il attend le pilote.
        lower(&mut f, DVec3::X * 15.0);
        assert_eq!(f.requests, 1);
    } else {
        f.stay(1_000, DVec3::X * 15.0);
    }
    (f.pilot.armed, f.pilot.switch_up) = (true, true);
    f.fly(east(15.0, 25.0, 0.0));
    f.fly([dvec3(25.0, 0.0, 50.0), dvec3(5.0, 0.0, 50.0)]);
    f.fly(east(5.0, 15.0, 0.0));
    f
}

#[test]
fn putting_a_small_drone_upright_costs_two_seconds_and_keeps_the_lap() {
    let (helped, alone) = (overturned_lap(true), overturned_lap(false));
    let ns = |f: &Flying| f.laps().iter().map(|l| l.0.ns).collect::<Vec<_>>();
    assert_eq!(ns(&helped).len(), 1);
    assert_eq!(ns(&helped)[0], ns(&alone)[0] + 2_000_000_000);
    let told = GameEvent::Upright {
        added_ns: 2_000_000_000,
    };
    assert_eq!(helped.count(told), 1);
}

/// Armé, ou interrupteur encore levé : le pilote garde la main.
#[test]
fn an_armed_drone_is_never_put_upright() {
    for (armed, switch_up) in [(true, true), (false, true), (true, false)] {
        let mut f = small();
        f.fly([DVec3::X]);
        f.attitude = DQuat::from_rotation_x(PI);
        (f.pilot.armed, f.pilot.switch_up) = (armed, switch_up);
        f.stay(2_000, DVec3::X);
        assert_eq!(f.requests, 0, "armé {armed}, interrupteur levé {switch_up}");
    }
}

/// Il roule encore : attendre qu'il s'arrête, une demi-seconde.
#[test]
fn a_moving_drone_is_not_put_upright_yet() {
    let mut f = small();
    f.fly([DVec3::X]);
    f.attitude = DQuat::from_rotation_x(PI);
    (f.pilot.armed, f.pilot.switch_up) = (false, false);
    f.fly([DVec3::X; 1_000]);
    f.stay(499, DVec3::X);
    assert_eq!(f.requests, 0);
    f.stay(1, DVec3::X);
    assert_eq!(f.last_request, Some(Request::Upright));
}

/// Leçon, poursuite, course contre l'ordinateur : leur horloge ne connaît pas la pénalité.
#[test]
fn no_help_where_the_clock_is_not_the_lap_alone() {
    let body = Body {
        mass_kg: 0.025,
        radius_m: 0.05,
    };
    let gates = || {
        vec![
            gate("a", DVec3::X * 10.0, 0.0),
            gate("b", DVec3::X * 20.0, 0.0),
        ]
    };
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/modes/course-ordinateur.toml");
    let versus = Mode::from_toml(text, "etherfpv.base").unwrap();
    let versus = Game::new(versus.into(), course(gates()).into(), None, body, 0).unwrap();
    let text = lesson_text(&step_text("{ measure = \"height_m\", min = 900 }", ""));
    let lesson = Lesson::from_toml(&text, "etherfpv.base").unwrap();
    let lesson = Game::teach(lesson.into(), course(gates()).into(), None, body, 0).unwrap();
    let setup = std::sync::Arc::new(chase_setup(ChaseLevel::named("normal").unwrap()));
    let path = chase_course(|m| setup.lead().route().dot(m));
    let chase = Game::chase(setup, path.into(), None, body, 0).unwrap();
    for (name, game) in [("versus", versus), ("leçon", lesson), ("poursuite", chase)] {
        let mut f = Flying::new(game);
        f.fly([DVec3::X]);
        // Une poursuite en cours a ses propres reprises : seule sa fin compte ici.
        let running = |f: &Flying| f.game.view().chase.is_some_and(|c| c.end.is_none());
        for _ in 0..1_000 {
            if running(&f) {
                f.stay(1_000, DVec3::X);
            }
        }
        assert!(!running(&f), "{name}");
        f.attitude = DQuat::from_rotation_x(PI);
        lower(&mut f, DVec3::X);
        assert_ne!(f.last_request, Some(Request::Upright), "{name}");
    }
}

/// Posé sur le dos et armé, il l'apprend une fois par chute ; en vol sur le dos, jamais.
#[test]
fn a_pilot_on_his_back_is_told_what_to_do_once() {
    let mut f = small();
    f.fly(east(0.0, 5.0, 5.0));
    f.attitude = DQuat::from_rotation_x(PI);
    f.stay(2_000, DVec3::X);
    assert_eq!(f.count(GameEvent::OnBack), 0, "rien ne touche");
    f.impulse = 0.005;
    f.stay(499, DVec3::X);
    assert_eq!(f.count(GameEvent::OnBack), 0);
    f.stay(3_000, DVec3::X);
    assert_eq!(f.count(GameEvent::OnBack), 1);
    f.attitude = DQuat::IDENTITY;
    f.stay(1_000, DVec3::X);
    f.attitude = DQuat::from_rotation_x(PI);
    f.stay(1_000, DVec3::X);
    assert_eq!(f.count(GameEvent::OnBack), 2, "une autre chute");
    // Un gros drone n'est jamais remis à l'endroit : ne rien promettre.
    let mut big = Flying::new(two());
    (big.attitude, big.impulse) = (f.attitude, 0.005);
    big.stay(3_000, DVec3::X);
    assert_eq!(big.count(GameEvent::OnBack), 0);
}

#[test]
fn a_big_drone_on_its_back_goes_home() {
    let mut f = Flying::new(two());
    f.fly([DVec3::X]);
    f.attitude = DQuat::from_rotation_x(PI);
    lower(&mut f, DVec3::X);
    assert_eq!(f.last_request, Some(Request::Respawn));
}

#[test]
fn a_soft_landing_is_not_a_crash_and_flight_is_measured() {
    let mut f = Flying::new(game(Kind::Free, course(vec![]), None));
    f.pilot.armed = false;
    f.impulse = 0.005; // posé
    f.stay(200, DVec3::ZERO);
    f.pilot.armed = true;
    f.stay(200, DVec3::ZERO);
    let taken_off = (f.game.view().flight_ns, f.count(GameEvent::Takeoff));
    assert_eq!(taken_off, (0, 0));
    f.impulse = 0.0;
    f.fly(east(0.0, 20.0, 1.0)); // 2 s
    f.impulse = 0.9; // 1,8 m/s
    f.fly([DVec3::X * 20.0]);
    let v = f.game.view();
    assert_eq!((v.crashes, f.count(GameEvent::Takeoff)), (0, 1));
    // Moins le dixième de seconde qui prouve le décollage.
    assert!(v.flight_ns.abs_diff(1_900_000_000) < 5_000_000, "{v:?}");
    let shown = (v.max_speed_mps, v.lap_start_ns, v.next);
    assert_eq!(shown, (10.0, None, None));
}

#[test]
fn ready_and_blocked_follow_the_switch() {
    let mut f = Flying::new(two());
    f.pilot = Pilot {
        device: Device::Radio,
        blocks: 1 << 7,
        ..Pilot::default()
    };
    let at = DVec3::ZERO;
    assert!(!f.fly([at]).game.view().ready);
    f.pilot.switch_up = true;
    f.fly([at, at]);
    assert_eq!(f.count(GameEvent::ArmBlocked(1 << 7)), 1);
    f.pilot.switch_up = false;
    assert!(!f.fly([at]).game.view().ready);
    f.pilot.blocks = 0;
    assert!(f.fly([at]).game.view().ready);
    assert!(!f.step(false, at).game.view().ready);
    f.pilot.switch_up = true;
    assert!(!f.fly([at]).game.view().ready);
    assert_eq!(f.count(GameEvent::ArmBlocked(1 << 7)), 1);
}

#[test]
fn leaving_the_map_warns_then_cancels() {
    let mut f = Flying::new(two());
    lap(&mut f);
    // La bande de bord fait 50 m : x de 50 à 100.
    let place = |f: &mut Flying, x: f64| f.fly([dvec3(x, 0.0, 5.0)]).game.view().place;
    assert_eq!(place(&mut f, 49.9), Place::Inside);
    assert_eq!(place(&mut f, 50.1), Place::NearEdge);
    assert_eq!(place(&mut f, 99.9), Place::NearEdge);
    assert!(f.game.view().lap_start_ns.is_some() && f.count(GameEvent::LeftMap) == 0);
    assert_eq!(place(&mut f, 100.1), Place::Outside);
    assert_eq!(place(&mut f, 100.2), Place::Outside);
    assert_eq!(f.count(GameEvent::LeftMap), 1);
    assert_eq!((f.game.view().lap_start_ns, f.requests), (None, 0));
    // Revenu : la ligne donne un départ, pas un tour.
    assert_eq!(place(&mut f, 60.0), Place::NearEdge);
    f.fly([dvec3(5.0, 0.0, 50.0)]);
    lap(&mut f);
    assert_eq!(f.laps().len(), 0);
}

/// Dégâts actifs, vol libre : après un choc, le drone reste où il est tombé, abîmé. Recommencer
/// devient le choix du pilote. En course, et hors de la carte, rien ne change.
#[test]
fn with_damage_a_crashed_drone_stays_where_it_fell() {
    let at = DVec3::X;
    let crashed = |kind: Kind, fragile: bool| {
        let gates = vec![
            gate("a", DVec3::X * 10.0, 0.0),
            gate("b", DVec3::X * 20.0, 0.0),
        ];
        let mut f = Flying::new(game(kind, course(gates), Some(ZONE)));
        f.fragile = fragile;
        f.fly([at]);
        f.impulse = 1.1;
        f.fly([at, at, at]);
        f.impulse = 0.0;
        lower(&mut f, at);
        f.fly(std::iter::repeat_n(at, 2_000));
        f.requests
    };
    assert_eq!(crashed(Kind::Free, true), 0);
    assert_eq!(crashed(Kind::Free, false), 1);
    assert_eq!(crashed(Kind::Race, true), 1);
    // Tombé hors de la carte : il ne s'arrêtera jamais, le retour reste dû.
    let fall = |from: u32| (from..from + 200).map(|k| dvec3(0.0, -101.0, -f64::from(k)));
    let mut f = Flying::new(game(Kind::Free, course(vec![]), Some(ZONE)));
    f.fragile = true;
    f.fly(fall(0));
    (f.pilot.armed, f.pilot.switch_up) = (false, false);
    f.fly(fall(200));
    assert_eq!(f.requests, 1);
}

/// Hors du sol, un drone désarmé tombe sans fin : il n'est jamais immobile.
#[test]
fn a_drone_falling_outside_respawns_when_the_switch_goes_down() {
    let fall = |from: u32| (from..from + 200).map(|k| dvec3(0.0, -101.0, -f64::from(k)));
    for kind in [Kind::Race, Kind::Free] {
        let gates = vec![
            gate("a", DVec3::X * 10.0, 0.0),
            gate("b", DVec3::X * 20.0, 0.0),
        ];
        let mut f = Flying::new(game(kind, course(gates), Some(ZONE)));
        f.fly(fall(0));
        assert_eq!(f.requests, 0, "{kind:?} : au pilote de le demander");
        (f.pilot.armed, f.pilot.switch_up) = (false, false);
        f.fly(fall(200));
        assert_eq!(f.requests, 1, "{kind:?}");
    }
}

/// Une pièce fermée n'a pas de bande de bord : rien ne prévient en permanence.
#[test]
fn a_closed_room_never_warns() {
    let room = Zone {
        min: [0.0, 0.0],
        max: [8.0, 5.0],
    };
    assert_eq!(room.place(0.1, 0.1), Place::Inside);
    assert_eq!(room.place(-0.1, 0.1), Place::Outside);
}

#[test]
fn a_race_needs_a_course() {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
    let mode = Mode::from_toml(text, "a").unwrap();
    let body = Body {
        mass_kg: 1.0,
        radius_m: 0.1,
    };
    let made = Game::new(mode.clone().into(), course(vec![]).into(), None, body, 0);
    assert!(matches!(made, Err(GameError::NoCourse)));
    // Un seul passage : osciller dans le portique donnerait des tours de 2 ms.
    let one = course(vec![gate("a", DVec3::ZERO, 0.0)]);
    let made = Game::new(mode.into(), one.clone().into(), None, body, 0);
    let refused = made.err().expect("refus").to_string();
    assert!(refused.contains("un seul passage"), "{refused}");
    game(Kind::Free, one, None);
}
