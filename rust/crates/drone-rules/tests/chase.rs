//! Poursuite : l'écart se mesure le long du tracé, et un choc ne termine pas toujours la partie.
mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};
use std::sync::Arc;

const S: u64 = 1_000_000_000;

/// Va tout droit de `from` à `to`, à 10 m/s.
fn go(h: &mut Hunt, from: DVec3, to: DVec3) {
    let steps = (from.distance(to) / 0.01).ceil() as u32;
    for k in 1..=steps {
        h.step(true, from.lerp(to, f64::from(k) / f64::from(steps)));
    }
}

/// Suit à cet écart jusqu'à ce que `done` le dise, 95 s au plus.
fn follow_until(h: &mut Hunt, gap: f64, done: impl Fn(&ChaseView) -> bool) -> ChaseView {
    for _ in 0..95_000 {
        h.follow(gap, 0.0);
        let v = h.view();
        if v.end.is_some() || done(&v) {
            break;
        }
    }
    h.view()
}

#[test]
fn twenty_seconds_within_fifteen_metres_win() {
    let mut h = Hunt::new("facile");
    let v = follow_until(&mut h, 14.9, |_| false);
    assert_eq!((v.end, v.held_ns), (Some(ChaseEnd::Won), 20 * S));
    // Les premiers mètres ne donnent rien : 8 m/s demandent 2 s.
    let flown = 90 * S - v.left_ns;
    assert!((22 * S..23 * S).contains(&flown), "{flown}");

    let v = follow_until(&mut Hunt::new("facile"), 15.1, |_| false);
    assert_eq!((v.end, v.left_ns), (Some(ChaseEnd::TimeUp), 0));

    // 19,9 s, puis un instant trop loin : tout est à refaire.
    let mut h = Hunt::new("facile");
    let v = follow_until(&mut h, 14.9, |v| v.held_ns >= 19_900_000_000);
    assert_eq!((v.end, v.held_ns), (None, 19_900_000_000));
    for _ in 0..30 {
        let stay = h.at(h.place_m, 0.0);
        h.step(true, stay);
    }
    assert_eq!((h.view().end, h.view().held_ns), (None, 0));
}

#[test]
fn five_seconds_beyond_forty_metres_lose() {
    for (steps, expected) in [(4_900, None), (5_000, Some(ChaseEnd::Escaped))] {
        let mut h = Hunt::new("facile");
        follow_until(&mut h, 40.1, |v| v.gap_m > 40.0);
        h.follow_for(steps - 1, 40.1);
        assert_eq!(h.view().end, expected);
        // De nouveau assez près : les cinq secondes repartent de zéro.
        h.follow_for(4_900, 39.0);
        h.follow_for(4_900, 40.1);
        assert_eq!(h.view().end, expected);
    }
}

/// L'attendre au milieu, à moins de 15 m d'une partie de la boucle, ne sert à rien.
#[test]
fn waiting_in_the_middle_never_wins() {
    let mut h = Hunt::new("facile");
    h.follow_for(200, 10.0);
    let from = h.at(h.place_m, 0.0);
    let middle = dvec3(30.0, RADIUS, 2.0);
    go(&mut h, from, middle);
    for _ in 0..90_000 {
        h.step(true, middle);
        assert_eq!(h.view().held_ns, 0);
    }
    assert_eq!(h.view().end, Some(ChaseEnd::Escaped));
}

#[test]
fn cutting_the_loop_gains_nothing() {
    let mut h = Hunt::new("facile");
    follow_until(&mut h, 10.0, |v| v.go_ns.is_some() && v.held_ns > 3 * S);
    let from = h.place_m;
    let start = h.at(from, 0.0);
    // Par-dessus le milieu, jusqu'à l'autre droite.
    let there = dvec3(start.x, 2.0 * RADIUS, 2.0);
    go(&mut h, start, there);
    let v = h.view();
    let place = h.lead_m() - v.gap_m;
    assert!(
        v.off && (from - 0.1..from + 5.0).contains(&place),
        "{place}"
    );
    // Revenu près de l'endroit quitté, il repart.
    let back = h.at(place, 0.0);
    go(&mut h, there, back);
    assert!(!h.view().off);
}

#[test]
fn a_tighter_turn_does_not_drift() {
    let mut h = Hunt::new("facile");
    while h.place_m < 20.0 + 3.0 * 192.0 && h.view().end.is_none() {
        // Assez loin pour ne pas gagner avant la fin.
        h.follow(16.0, 1.0);
        let place = h.lead_m() - h.view().gap_m;
        let far = h.at(place, 0.0).distance(h.at(h.place_m, 1.0));
        assert!(far < 1.5, "{} : {far}", h.place_m);
        assert!((place - h.place_m).abs() < 0.2, "{} : {place}", h.place_m);
    }
    assert!(
        h.place_m >= 20.0 + 3.0 * 192.0,
        "{} : {:?}",
        h.place_m,
        h.view()
    );
}

/// À 6 m du tracé, avancer le long de lui ne compte pas.
#[test]
fn far_from_the_line_the_place_waits() {
    let mut h = Hunt::new("facile");
    follow_until(&mut h, 10.0, |v| v.go_ns.is_some() && v.held_ns > S);
    let from = h.at(h.place_m, 0.0);
    let aside = from + DVec3::Y * 6.0;
    go(&mut h, from, aside);
    let left = h.lead_m() - h.view().gap_m;
    go(&mut h, aside, aside + DVec3::X * 30.0);
    let place = h.lead_m() - h.view().gap_m;
    assert!(
        h.view().off && (place - left).abs() < 1e-9,
        "{left} puis {place}"
    );
}

/// Tourner au centre d'un virage serré ferait défiler le tracé sans voler.
#[test]
fn spinning_inside_a_tight_turn_gains_little() {
    let radius = 4.0;
    let lap: Vec<_> = (0..=400)
        .map(|k| {
            let turn = std::f64::consts::TAU * f64::from(k % 400) / 400.0;
            let out = glam::DQuat::from_rotation_z(turn) * DVec3::X;
            Dot {
                at: radius * out + DVec3::Z * 2.0,
                direction: DVec3::Z.cross(out),
                curvature: -out / radius,
            }
        })
        .collect();
    let level = ChaseLevel::named("facile").unwrap();
    let start = Spot {
        ground: DVec3::X * radius,
        yaw: 0.0,
        along_m: 0.0,
    };
    let setup = Arc::new(ChaseSetup::new(level, &[], &lap, vec![0.0], vec![start]).unwrap());
    let course = Arc::new(course(vec![gate("a", lap[0].at, 90.0)]));
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    let game = Game::chase(setup.clone(), course, None, body, 0).unwrap();
    let mut h = Hunt {
        setup,
        game,
        ..Hunt::new("facile")
    };
    let spin = |k: u32| {
        let turn = 0.01 * f64::from(k);
        glam::DQuat::from_rotation_z(turn) * DVec3::X * 0.4 + DVec3::Z * 2.0
    };
    (0..5_000).for_each(|k| h.step(true, spin(k)));
    let place = h.lead_m() - h.view().gap_m;
    // 8 tours : 20 m volés, 200 m de tracé.
    assert!(place <= 3.0 * 0.4 * 0.01 * 5_000.0 + 1.0, "{place}");
    assert!(place > 10.0, "{place}");
}

/// Une boucle en huit, à plat : au croisement, la place reste sur la bonne branche.
#[test]
fn a_crossing_never_attracts() {
    let eight = |a: f64| {
        let (s, c) = libm::sincos(a);
        dvec3(30.0 * s, 30.0 * s * c, 2.0)
    };
    let n = 1_600;
    let lap: Vec<_> = (0..=n)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k % n) / f64::from(n);
            Dot {
                at: eight(a),
                direction: (eight(a + 1e-4) - eight(a - 1e-4)).normalize(),
                curvature: DVec3::ZERO,
            }
        })
        .collect();
    let level = ChaseLevel::named("facile").unwrap();
    let start = Spot {
        ground: DVec3::ZERO,
        yaw: 0.0,
        along_m: 0.0,
    };
    let setup = ChaseSetup::new(level, &[], &lap, vec![40.0], vec![start]).unwrap();
    let setup = Arc::new(setup);
    let route = setup.lead().route();
    let one = route.dot(40.0);
    let azimuth = libm::atan2(one.direction.y, one.direction.x).to_degrees();
    let course = Arc::new(course(vec![gate("a", one.at, azimuth)]));
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    let game = Game::chase(setup.clone(), course, None, body, 0).unwrap();
    let mut h = Hunt {
        setup: setup.clone(),
        game,
        ..Hunt::new("facile")
    };
    while h.place_m < 2.0 * route.lap_m() {
        h.follow(16.0, 0.0);
        let place = h.lead_m() - h.view().gap_m;
        assert!((place - h.place_m).abs() < 0.2, "{} : {place}", h.place_m);
        assert_eq!(h.view().end, None);
    }
}

#[test]
fn flying_backwards_widens_the_gap() {
    let mut h = Hunt::new("facile");
    follow_until(&mut h, 10.0, |v| v.held_ns > 6 * S);
    let (gap, lead) = (h.view().gap_m, h.lead_m());
    for k in 0..2_000 {
        let at = h.at(h.place_m - 0.01 * f64::from(k), 0.0);
        h.step(true, at);
    }
    let grown = h.view().gap_m - gap - (h.lead_m() - lead);
    assert!((grown - 20.0).abs() < 0.1, "{grown}");
}

/// Devant le drone de tête, ou à côté du tracé, le compteur attend sans repartir de zéro.
#[test]
fn being_ahead_only_pauses_the_count() {
    let mut h = Hunt::new("facile");
    let held = follow_until(&mut h, 5.0, |v| v.held_ns >= 5 * S).held_ns;
    for _ in 0..1_000 {
        h.place_m = h.lead_m() + 3.0;
        let at = h.at(h.place_m, 0.0);
        h.step(true, at);
    }
    let v = h.view();
    assert!(v.gap_m < 0.0 && v.held_ns < held + 10_000_000, "{v:?}");
    assert!(v.held_ns >= held);
}

#[test]
fn a_missed_gate_holds_the_count() {
    let mut h = Hunt::new("facile");
    while h.place_m < GATES[0] + 3.0 {
        // Contourne le premier portique par la gauche.
        let left = if h.place_m > 30.0 { 3.0 } else { 0.0 };
        h.follow(8.0, left);
    }
    let v = h.view();
    assert!(v.missed && !v.off && v.held_ns > 0, "{v:?}");
    h.follow_for(500, 8.0);
    assert_eq!(h.view().held_ns, v.held_ns);
    // Il y retourne, par le côté, puis passe dedans.
    let (from, before) = (h.at(h.place_m, 0.0), h.at(GATES[0] - 3.0, 0.0));
    let aside = DVec3::Y * 3.0;
    go(&mut h, from, from + aside);
    go(&mut h, from + aside, before + aside);
    go(&mut h, before + aside, before);
    assert!(h.game.view().next == Some((0, true)));
    let after = h.at(GATES[0] + 3.0, 0.0);
    go(&mut h, before, after);
    assert!(!h.view().missed && h.game.view().next == Some((1, true)));
}

#[test]
fn a_graze_ends_nothing_and_a_fall_costs_one() {
    let mut h = Hunt::new("normal");
    h.follow_for(7_000, 8.0);
    h.impulse = 1.5;
    h.follow_for(1, 8.0);
    h.impulse = 0.0;
    h.follow_for(3_000, 8.0);
    assert!(h.asked.is_none() && h.view().end.is_none());

    h.crash();
    let spot = h.asked.expect("une reprise reste");
    // La dernière place franchie, jamais une place devant.
    assert!(SPOTS.contains(&spot.along_m) && spot.along_m <= h.place_m);
    assert!(
        h.place_m < spot.along_m + 60.0,
        "{} {}",
        h.place_m,
        spot.along_m
    );
    let left = h.view().left_ns;
    h.resume();
    h.place_m = spot.along_m;
    // Un journal commencé ici ne connaît pas le début de la partie.
    assert!(!h.game.is_fresh());
    let v = h.view();
    assert_eq!((v.again, v.held_ns, v.left_ns, v.go_ns), (0, 0, left, None));
    assert!((h.lead_m() - spot.along_m - 10.0).abs() < 1e-9);
    // Le temps attend le décollage ; le portique suivant est celui d'après la reprise.
    let wait = h.at(spot.along_m, 0.0);
    h.impulse = 0.01;
    (0..3_000).for_each(|_| h.step(true, wait));
    h.impulse = 0.0;
    assert_eq!(h.view().left_ns, left);
    h.follow_for(6_000, 8.0);
    let v = h.view();
    assert!(!v.missed && v.held_ns > 0 && v.end.is_none(), "{v:?}");
    // Plus de reprise : la seconde chute termine.
    h.crash();
    assert_eq!((h.asked, h.view().end), (None, Some(ChaseEnd::Fallen)));
}

/// Coincé moteurs tournants, une seconde ; posé sans choc, ce n'est pas une chute.
#[test]
fn stuck_for_a_second_is_a_fall() {
    for (shock, expected) in [(true, true), (false, false)] {
        let mut h = Hunt::new("normal");
        h.follow_for(5_000, 8.0);
        let at = h.at(h.place_m, 0.0);
        h.speed = 0.0;
        h.impulse = if shock { 1.5 } else { 0.01 };
        h.step(true, at);
        h.impulse = 0.01;
        (0..990).for_each(|_| h.step(true, at));
        assert!(h.asked.is_none());
        (0..20).for_each(|_| h.step(true, at));
        assert_eq!(h.asked.is_some(), expected);
    }
}

#[test]
fn winning_beats_crashing_at_the_same_step() {
    let mut h = Hunt::new("expert");
    let v = follow_until(&mut h, 8.0, |v| v.held_ns == 20 * S - 1_000_000);
    assert_eq!(v.end, None);
    (h.impulse, h.armed) = (1.5, false);
    h.follow(8.0, 0.0);
    assert_eq!(h.view().end, Some(ChaseEnd::Won));
}

#[test]
fn a_pause_stops_everything() {
    let mut h = Hunt::new("facile");
    h.follow_for(6_000, 8.0);
    let (view, lead) = (h.view(), h.lead_m());
    let at = h.at(h.place_m, 0.0);
    (0..10_000).for_each(|_| h.step(false, at));
    assert_eq!((h.view(), h.lead_m()), (view, lead));
}

/// Le joueur demande lui-même : une reprise en moins, puis une nouvelle partie.
#[test]
fn the_player_may_ask() {
    let mut h = Hunt::new("normal");
    assert_eq!(h.game.again(), None);
    while h.place_m < 100.0 {
        h.follow(8.0, 0.0);
    }
    assert_eq!(h.game.again().map(|s| s.along_m), Some(70.0));
    h.resume();
    // Le premier portique est derrière la reprise, même quand les conditions du vol sont relues.
    h.game.conditions(Reasons::default());
    assert_eq!(h.game.view().next, Some((1, true)));
    h.place_m = 0.0;
    assert_eq!((h.view().again, h.game.again()), (0, None));
    h.game.respawned(Return::Asked, &mut Events::new());
    let v = h.view();
    assert_eq!((v.again, v.left_ns, v.start), (1, 90 * S, 0));
}

#[test]
fn a_line_that_does_not_fit_is_refused() {
    let level = ChaseLevel::named("facile").unwrap();
    let (approach, lap) = line(STRAIGHT, RADIUS);
    let spot = |along_m| Spot {
        ground: DVec3::ZERO,
        yaw: 0.0,
        along_m,
    };
    let make = |gates: &[f64], spots: &[f64]| {
        let spots = spots.iter().map(|m| spot(*m)).collect();
        ChaseSetup::new(level, &approach, &lap, gates.to_vec(), spots)
    };
    assert!(make(&GATES, &SPOTS).is_ok());
    let bad: [(&[f64], &[f64]); 6] = [
        (&[], &SPOTS),
        (&[60.0, 50.0], &SPOTS),
        (&[5.0, 50.0], &SPOTS),
        (&GATES, &[]),
        (&GATES, &[3.0]),
        (&GATES, &[0.0, 500.0]),
    ];
    for (gates, spots) in bad {
        assert!(make(gates, spots).is_err(), "{gates:?} {spots:?}");
    }
    // Un passage de plus que le parcours.
    let one = make(&GATES[..1], &SPOTS).unwrap();
    let course = chase_course(|m| Route::new(&approach, &lap).unwrap().dot(m));
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    let game = Game::chase(Arc::new(one), Arc::new(course), None, body, 0);
    assert_eq!(game.err(), Some(GameError::OtherLine));
}

/// Décollé, il prend son temps : le drone de tête attend la ligne, et rien ne compte.
#[test]
fn a_slow_start_costs_nothing() {
    let start = |wait: u32, from: f64| {
        let mut h = Hunt::new("expert");
        let (begin, still) = (h.at(0.0, 0.0), h.at(from, 0.0));
        go(&mut h, begin, still);
        while h.ns < u64::from(wait) * 1_000_000 {
            h.step(true, still);
        }
        h
    };
    let h = start(9_000, 1.9);
    assert_eq!((h.view().go_ns, h.view().left_ns), (None, 90 * S));
    assert_eq!((h.view().held_ns, h.lead_m()), (0, 10.0));
    // Le départ est donné : une demande serait une reprise, et la partie n'est plus neuve.
    assert!(!h.game.is_fresh());
    let mut h = start(3_000, 1.9);
    let line = h.at(2.1, 0.0);
    h.step(true, line);
    assert_eq!(h.view().go_ns, Some(h.ns));
    // Décollage reconnu après 100 pas, puis dix secondes.
    assert_eq!(start(10_099, 0.5).view().go_ns, None);
    let h = start(10_100, 0.5);
    assert!(h.view().go_ns.is_some(), "{:?}", h.view());
}

/// Tombé avant la ligne : une vraie chute, et le drone de tête attend encore.
#[test]
fn a_fall_before_the_line_is_a_fall() {
    let mut h = Hunt::new("normal");
    let still = h.at(0.5, 0.0);
    (0..500).for_each(|_| h.step(true, still));
    h.crash();
    assert_eq!(h.asked.map(|s| s.along_m), Some(0.0));
    h.resume();
    assert!(!h.game.is_fresh(), "une reprise est déjà partie");
    assert_eq!((h.view().again, h.view().go_ns), (0, None));
}

/// Une place 1 m après un portique, un portique contourné : la reprise ne le compte pas passé.
#[test]
fn a_place_just_after_a_missed_gate_is_not_reached() {
    let resume = |spots: [f64; 3], left_m: f64| {
        let (approach, lap) = line(STRAIGHT, RADIUS);
        let spot = |along_m: f64| Spot {
            ground: DVec3::ZERO,
            yaw: 0.0,
            along_m,
        };
        let level = ChaseLevel::named("facile").unwrap();
        let spots = spots.map(spot).to_vec();
        let setup = ChaseSetup::new(level, &approach, &lap, GATES.to_vec(), spots).unwrap();
        let setup = Arc::new(setup);
        let course = Arc::new(chase_course(|m| setup.lead().route().dot(m)));
        let body = Body {
            mass_kg: 0.5,
            radius_m: 0.2,
        };
        let mut h = Hunt {
            game: Game::chase(setup.clone(), course, None, body, 0).unwrap(),
            setup,
            ..Hunt::new("facile")
        };
        while h.place_m < GATES[0] + 1.5 {
            let left = if h.place_m > 30.0 { left_m } else { 0.0 };
            h.follow(8.0, left);
        }
        assert!(!h.view().missed, "trop tôt pour le savoir");
        let spot = h.game.again().unwrap().along_m;
        h.resume();
        (spot, h.game.view().next)
    };
    // Après le portique, puis juste avant : dans les deux cas la place le compte comme passé.
    for place in [GATES[0] + 1.0, GATES[0] - 0.5] {
        assert_eq!(resume([0.0, 20.0, place], 3.0), (20.0, Some((0, true))));
        assert_eq!(resume([0.0, 20.0, place], 0.0), (place, Some((1, true))));
    }
}
