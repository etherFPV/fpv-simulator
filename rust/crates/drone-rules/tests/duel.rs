//! Règles d'un duel laser, avec deux drones posés à la main.
mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};

const MS: u64 = 1_000_000;

#[test]
fn a_touch_takes_three_hundred_milliseconds() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.run(299);
    assert!(m.news.is_empty());
    assert_eq!(m.duel.view().seats[0].gauge, 299.0 / 300.0);
    m.step();
    let [a, b] = m.duel.view().seats;
    assert_eq!((m.hits(1).len(), a.score, a.gauge), (1, 1, 0.0));
    assert_eq!(b.laser.iter().sum::<u8>(), 1);
    assert_eq!(b.shot_from, Some(DVec3::ZERO));
    // Recharge, puis de nouveau 300 ms.
    m.run(1_799);
    assert_eq!(m.hits(1).len(), 1);
    assert_eq!(m.duel.view().seats[1].shot_from, None);
    m.step();
    assert_eq!(m.hits(1).len(), 2);
}

/// Une secousse ne fait pas tout perdre : la jauge redescend aussi vite qu'elle monte.
#[test]
fn a_short_miss_costs_as_much_as_it_lasts() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.run(200);
    m.look_away(0);
    m.run(50);
    m.aim(0, 0.0);
    m.run(149);
    assert!(m.news.is_empty());
    m.step();
    assert_eq!(m.hits(1).len(), 1);
}

#[test]
fn cone_range_and_sight_limit_the_shot() {
    let touched = |change: &dyn Fn(&mut Match)| {
        let mut m = Match::flying(1);
        m.aim(0, 0.0);
        change(&mut m);
        m.run(400);
        !m.hits(1).is_empty()
    };
    assert!(touched(&|m| m.aim(0, 3.9)));
    assert!(!touched(&|m| m.aim(0, 4.1)));
    assert!(touched(&|m| m.put(1, DVec3::X * 29.9)));
    assert!(!touched(&|m| m.put(1, DVec3::X * 30.1)));
    assert!(!touched(&|m| m.clear = false));
    assert!(!touched(&|m| m.drones[0].armed = false));
    // Désarmer n'est jamais un abri pour la cible.
    assert!(touched(&|m| m.drones[1].armed = false));
}

#[test]
fn each_level_has_its_cone_and_the_camera_looks_up() {
    let mode = DuelMode::from_toml(DUEL, "essai").unwrap();
    let cones = ["debutant", "normal", "expert"].map(|n| mode.cone_deg(Cone::named(n).unwrap()));
    assert_eq!(cones, [6.0, 4.0, 3.0]);
    let flat = mode.axis(glam::DQuat::from_rotation_y(10f64.to_radians()));
    assert!((flat - DVec3::X).length() < 1e-12, "{flat}");
}

/// Les deux jauges se remplissent au même pas, cinq fois : la règle d'égalité décide.
#[test]
fn touches_of_the_same_step_both_count() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.aim(1, 0.0);
    m.run(5 * 1_800);
    assert_eq!(m.hits(0), m.hits(1));
    assert_eq!(m.hits(0).len(), 5);
    assert_eq!(m.duel.end(), Some(DuelEnd::Draw));
}

#[test]
fn fewer_respawns_break_a_tie() {
    let mut m = Match::flying(1);
    m.crash(0);
    assert!(m.duel.ask(0));
    m.run(5_000);
    m.put(0, dvec3(-25.0, 0.0, 0.0));
    m.run(10_000);
    m.fly(0);
    m.aim(0, 0.0);
    m.put(1, DVec3::X * -15.0);
    m.aim(0, 0.0);
    m.aim(1, 0.0);
    m.run(5 * 1_800);
    assert_eq!((m.hits(0).len(), m.hits(1).len()), (5, 5));
    assert_eq!(m.duel.end(), Some(DuelEnd::Won(1)));
}

/// Personne ne touche personne : trois minutes, puis match nul.
#[test]
fn three_minutes_end_the_game() {
    let mut m = Match::flying(1);
    let left = m.duel.view().left_ns / MS;
    m.run(left as u32 - 1);
    assert_eq!(m.duel.end(), None);
    m.step();
    assert_eq!(m.duel.end(), Some(DuelEnd::Draw));
    assert_eq!(m.news.len(), 1);
}

/// Le joueur mène, puis s'écrase sans cesse : protégé, il ne gagne pas de temps ; sorti de sa
/// protection, il est touché ; et la partie finit quand même.
#[test]
fn hiding_behind_crashes_does_not_pay() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.run(300);
    m.look_away(0);
    let left = m.duel.view().left_ns;
    m.crash(0);
    let unprotected = m.duel.view().left_ns;
    assert!(m.duel.ask(0));
    m.put(1, dvec3(-15.0, 0.0, 0.0));
    m.aim(1, 0.0);
    m.run(5_000);
    let start = match m.news.last().unwrap().1 {
        DuelEvent::Respawn { seat: 0, start } => start,
        e => panic!("{e:?}"),
    };
    // Le plus loin de l'adversaire, et non le sien.
    assert_eq!(start, 1);
    m.put(0, dvec3(25.0, 0.0, 0.0));
    m.put(1, dvec3(15.0, 0.0, 0.0));
    m.aim(1, 0.0);
    m.run(9_900);
    assert!(m.hits(0).is_empty());
    assert_eq!(m.duel.view().left_ns, unprotected);
    assert!(left - unprotected <= 2 * MS);
    m.run(500);
    assert_eq!(m.hits(0).len(), 1, "posé sans décoller, il reste touchable");

    while m.duel.end().is_none() {
        assert!(m.steps < 480_100, "jamais finie");
        m.look_away(1);
        m.put(1, DVec3::ZERO);
        let seat = m.duel.view().seats[0];
        if !seat.protected {
            m.crash(0);
            assert!(m.duel.ask(0));
        }
        m.put(0, dvec3(-25.0, 0.0, 0.0));
        let start = |e: &(u32, DuelEvent)| match e.1 {
            DuelEvent::Respawn { start, .. } => Some(start),
            _ => None,
        };
        let start = m.news.iter().rev().find_map(start).unwrap();
        m.put(0, m.duel.mode().starts[start].ground);
        m.step();
    }
    assert!(m.duel.view().left_ns > 0);
}

#[test]
fn a_respawn_needs_a_fall() {
    let mut m = Match::flying(1);
    assert!(!m.duel.ask(0), "en vol");
    m.drones[0].armed = false;
    m.run(10);
    assert!(!m.duel.ask(0), "désarmé sans choc");
    m.crash(0);
    assert!(m.duel.view().seats[0].fallen);
    assert!(m.duel.ask(0));
    assert!(!m.duel.ask(0), "déjà demandée");

    // Armé mais arrêté contre le décor : une seconde.
    let mut m = Match::flying(1);
    m.crash(0);
    m.drones[0].armed = true;
    m.fly(0);
    m.run(20);
    let d = &mut m.drones[0];
    (d.contact, d.speed_mps) = (true, 0.05);
    m.run(999);
    assert!(!m.duel.ask(0));
    m.step();
    assert!(m.duel.ask(0));

    let mut m = Match::flying(1);
    m.drones[0].empty_battery = true;
    m.step();
    assert!(m.duel.ask(0));
}

/// Deux secondes après le décollage, ni avant ni après ; toucher le sol ne la prolonge pas.
#[test]
fn the_shelter_ends_two_seconds_after_takeoff() {
    let mut m = Match::at_start(1);
    m.run(1_000);
    m.fly(0);
    m.fly(1);
    // En l'air au centième pas sans contact.
    m.run(1_500);
    m.drones[0].contact = true;
    m.step();
    m.drones[0].contact = false;
    m.run(598);
    assert!(m.duel.view().seats[0].protected);
    m.run(2);
    assert!(!m.duel.view().seats[0].protected);
}

/// Un état d'avant la réapparition arrive encore : la protection ne commence pas à s'user.
#[test]
fn an_old_state_does_not_spend_the_shelter() {
    let mut m = Match::flying(1);
    m.crash(1);
    assert!(m.duel.ask(1));
    m.run(5_000);
    m.run(12_000);
    assert!(m.duel.view().seats[1].protected);
    let far = m.duel.mode().starts[1].ground;
    m.put(1, far);
    m.run(9_990);
    assert!(m.duel.view().seats[1].protected);
    m.run(20);
    assert!(!m.duel.view().seats[1].protected);
}

/// Tombé à côté de son nouveau départ, vu encore un instant avec son choc : le nouveau drone n'en garde
/// rien, et se pose au stand sans être dit tombé.
#[test]
fn the_crash_of_the_old_drone_is_not_kept() {
    let mut m = Match::flying(1);
    m.crash(1);
    let next = m.duel.mode().starts[1].ground;
    m.put(1, next);
    m.drones[1].crashed = true;
    assert!(m.duel.ask(1));
    m.run(5_000 + 14);
    m.drones[1].crashed = false;
    m.fly(1);
    m.run(3_000);
    let seat = |m: &Match| m.duel.view().seats[1];
    assert!(!seat(&m).protected);
    let d = &mut m.drones[1];
    (d.contact, d.speed_mps) = (true, 0.0);
    m.run(2_000);
    assert!(!seat(&m).fallen);
}

/// L'adversaire est lancé en retard : à sa première pose, l'autre vole déjà loin de son départ.
#[test]
fn a_drone_first_seen_far_from_its_start_still_plays() {
    for seat in [0, 1] {
        let mut m = Match::at_start(1);
        m.fly(0);
        m.fly(1);
        m.put(seat, dvec3(0.0, 5.0, 3.0));
        m.run(2_000);
        assert!(m.duel.view().seats[seat].protected);
        m.run(200);
        assert!(!m.duel.view().seats[seat].protected);
        let left = m.duel.view().left_ns;
        m.run(1_000);
        assert_eq!(m.duel.view().left_ns, left - 1_000 * MS);
    }
}

/// Son passage au départ n'a jamais été vu : la protection finit quand même.
#[test]
fn a_respawn_never_seen_at_its_start_does_not_protect_forever() {
    let mut m = Match::flying(1);
    m.crash(1);
    assert!(m.duel.ask(1));
    m.fly(1);
    m.run(5_000 + 19_000);
    assert!(m.duel.view().seats[1].protected);
    m.run(4_000);
    assert!(!m.duel.view().seats[1].protected);
}

/// Un duel ne peut pas servir de mode de course : aucun record ne peut le nommer.
#[test]
fn a_duel_is_not_a_mode_with_records() {
    assert!(Mode::from_toml(DUEL, "essai").is_err());
}

/// Pose cette place ailleurs qu'au stand.
fn settle(m: &mut Match, seat: usize) {
    let d = &mut m.drones[seat];
    (d.contact, d.speed_mps) = (true, 0.0);
}

/// Pas où cette place a donné un point.
fn idles(m: &Match, seat: usize) -> Vec<u32> {
    let idle = |(k, e): &(u32, DuelEvent)| (*e == DuelEvent::Idle { seat }).then_some(*k);
    m.news.iter().filter_map(idle).collect()
}

/// Prévenu à 5 s, un point à l'autre à 10 s puis toutes les 10 s, sans hélice bridée, et le temps
/// continue. Cinq points finissent le duel, pour les deux places de la même façon.
#[test]
fn staying_down_gives_points_to_the_other() {
    for seat in [0, 1] {
        let mut m = Match::flying(1);
        settle(&mut m, seat);
        let (from, left) = (m.steps, m.duel.view().left_ns);
        m.run(4_999);
        assert_eq!(m.duel.view().seats[seat].idle_left_ns, None);
        m.step();
        assert_eq!(m.duel.view().seats[seat].idle_left_ns, Some(5_000 * MS));
        m.run(4_999);
        assert!(idles(&m, seat).is_empty());
        m.step();
        let v = m.duel.view();
        assert_eq!(
            (v.seats[1 - seat].idle_points, v.seats[1 - seat].score),
            (1, 0)
        );
        assert_eq!(
            (v.seats[seat].laser, v.left_ns),
            ([0; 4], left - 10_000 * MS)
        );
        assert!(!v.seats[seat].protected);
        m.run(60_000);
        assert_eq!(idles(&m, seat), [1, 2, 3, 4, 5].map(|k| from + 10_000 * k));
        assert!(idles(&m, 1 - seat).is_empty());
        assert_eq!(m.duel.end(), Some(DuelEnd::Won(1 - seat)));
    }
}

/// Posé : contact, ou un sol, un toit ou un obstacle à moins de 0,5 m dessous ; et moins de 0,5 m/s.
#[test]
fn down_means_slow_and_on_or_near_anything() {
    let counted = |contact, height: f64, speed| {
        let mut m = Match::flying(1);
        m.roof_m = 6.0;
        m.put(0, dvec3(0.0, 0.0, 6.0 + height));
        m.put(1, dvec3(10.0, 0.0, 9.0));
        (m.drones[0].contact, m.drones[0].speed_mps) = (contact, speed);
        m.run(10_000);
        !idles(&m, 0).is_empty()
    };
    assert!(counted(true, 2.0, 0.0), "contre un obstacle");
    assert!(counted(false, 0.49, 0.49), "au ras d'un toit");
    assert!(!counted(false, 0.51, 0.0), "vol sur place");
    assert!(!counted(true, 0.0, 0.51), "il glisse");
}

/// Un petit saut arrête le compte sans l'effacer ; une seconde en vol l'efface.
#[test]
fn a_short_hop_does_not_clear_the_count() {
    for (hop, wait) in [(999, 1_000), (1_000, 10_000)] {
        let mut m = Match::flying(1);
        settle(&mut m, 0);
        m.run(9_000);
        m.fly(0);
        m.run(hop);
        assert!(idles(&m, 0).is_empty(), "puni en vol");
        settle(&mut m, 0);
        m.run(wait - 1);
        assert!(idles(&m, 0).is_empty(), "saut de {hop} ms");
        m.step();
        assert_eq!(idles(&m, 0).len(), 1, "saut de {hop} ms");
    }
}

/// Ni la protection, ni un silence de Betaflight, ni un adversaire muet ne font avancer le compte.
#[test]
fn a_shelter_or_a_silence_does_not_count() {
    let mut m = Match::at_start(1);
    m.fly(1);
    m.run(10_000);
    assert!(!m.duel.view().seats[0].protected);
    m.run(9_990);
    assert!(idles(&m, 0).is_empty(), "protection comptée");
    m.run(20);
    assert_eq!(idles(&m, 0).len(), 1);

    let mut m = Match::flying(1);
    settle(&mut m, 0);
    m.run(9_000);
    m.drones[0].ready = false;
    m.run(5_000);
    m.drones[0].ready = true;
    m.age_ns = 200 * MS + 1;
    m.run(5_000);
    m.age_ns = 0;
    m.run(999);
    assert!(idles(&m, 0).is_empty());
    m.step();
    assert_eq!(idles(&m, 0).len(), 1);
}

/// Attendre un adversaire pas encore prêt n'est pas de l'inactivité ; le compte part quand il entre en jeu.
#[test]
fn waiting_for_the_other_to_be_ready_does_not_count() {
    for seat in [0, 1] {
        let mut m = Match::at_start(1);
        m.drones[1 - seat].ready = false;
        m.run(60_000);
        let v = m.duel.view().seats;
        assert!(!v[seat].protected && v[1 - seat].protected);
        assert_eq!((v[seat].idle_left_ns, v[1 - seat].idle_points), (None, 0));
        m.fly(1 - seat);
        m.drones[1 - seat].ready = true;
        while m.duel.view().seats[1 - seat].protected {
            m.step();
        }
        let from = m.steps;
        m.run(9_990);
        assert!(idles(&m, seat).is_empty());
        m.run(20);
        assert_eq!(idles(&m, seat).len(), 1, "compte parti du pas {from}");
    }
}

/// Le temps d'une réparation n'est pas de l'inactivité ; un stand qui ne répare rien n'est pas un abri.
#[test]
fn only_a_repair_excuses_staying_down() {
    let stand = dvec3(15.0, -10.0, 0.0);
    let first = |mut m: Match| {
        m.put(0, stand);
        settle(&mut m, 0);
        let from = m.steps;
        m.run(16_000);
        idles(&m, 0)[0] - from
    };
    assert_eq!(first(Match::flying(1)), 10_000);
    let repaired = first(hurt(0));
    assert!((14_990..=15_010).contains(&repaired), "{repaired}");
}

/// À points égaux, les vraies touches décident ; un duel à 4 et 1 finit comme à 5.
#[test]
fn a_real_touch_weighs_more_than_an_idle_point() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.run(300);
    m.look_away(0);
    settle(&mut m, 0);
    m.run(10_000);
    m.fly(0);
    let points = |m: &Match| m.duel.view().seats.map(|s| (s.score, s.idle_points));
    assert_eq!(points(&m), [(1, 0), (0, 1)]);
    let mut fifth = m.clone();
    while m.duel.end().is_none() {
        m.step();
    }
    assert_eq!(m.duel.end(), Some(DuelEnd::Won(0)));
    fifth.aim(1, 0.0);
    fifth.run(4 * 1_800);
    assert_eq!(points(&fifth), [(1, 0), (4, 1)]);
    assert_eq!(fifth.duel.end(), Some(DuelEnd::Won(1)));
}

fn hurt(seat: usize) -> Match {
    let mut m = Match::flying(1);
    m.aim(1 - seat, 0.0);
    m.run(300);
    m.look_away(1 - seat);
    m
}

#[test]
fn a_stand_repairs_after_five_seconds_at_rest() {
    let mut m = hurt(0);
    let stand = dvec3(15.0, -10.0, 0.0);
    m.put(0, stand + DVec3::X * 0.9);
    let d = &mut m.drones[0];
    (d.contact, d.speed_mps) = (true, 0.0);
    m.run(3_000);
    // Touché pendant la réparation : tout recommence.
    m.put(1, stand + DVec3::X * 10.0);
    m.aim(1, 0.0);
    while m.hits(0).len() < 2 {
        m.step();
    }
    m.look_away(1);
    // Le pas de la touche compte déjà.
    m.run(4_998);
    assert_eq!(m.duel.view().seats[0].laser.iter().sum::<u8>(), 2);
    m.step();
    assert_eq!(m.duel.view().seats[0].laser, [0; 4]);
    let repaired = DuelEvent::Repaired { seat: 0, stand: 1 };
    assert_eq!(m.news.last().unwrap().1, repaired);
    // Vingt secondes de repos, pour les deux places.
    m.aim(1, 0.0);
    m.run(1_800);
    m.look_away(1);
    assert_eq!(m.hits(0).len(), 3);
    // Il attend en vol, et revient se poser.
    m.fly(0);
    m.run(18_000 - 1_800);
    let d = &mut m.drones[0];
    (d.contact, d.speed_mps) = (true, 0.0);
    m.run(2_000 + 4_998);
    assert_ne!(m.duel.view().seats[0].laser, [0; 4]);
    m.run(2);
    assert_eq!(m.duel.view().seats[0].laser, [0; 4]);
}

#[test]
fn flying_or_standing_elsewhere_repairs_nothing() {
    for (at, contact) in [(15.0, false), (16.1, true)] {
        let mut m = hurt(0);
        m.put(0, dvec3(at, -10.0, 0.0));
        let d = &mut m.drones[0];
        (d.contact, d.speed_mps) = (contact, 0.0);
        m.run(6_000);
        assert_ne!(m.duel.view().seats[0].laser, [0; 4]);
    }
}

#[test]
fn the_propeller_is_drawn_from_the_seed() {
    let first = |seed: u64| {
        let mut m = Match::flying(seed);
        m.aim(0, 0.0);
        m.run(300);
        match m.news[0].1 {
            DuelEvent::Hit { rotor, .. } => rotor.unwrap(),
            e => panic!("{e:?}"),
        }
    };
    let mut count = [0; 4];
    for seed in 0..1_000 {
        count[usize::from(first(seed).0)] += 1;
    }
    assert!(count.iter().all(|n| (200..=300).contains(n)), "{count:?}");
    let again: Vec<_> = (0..20).map(first).collect();
    assert_eq!(again, (0..20).map(first).collect::<Vec<_>>());
}

#[test]
fn an_old_enemy_state_stops_the_gauge_then_the_game() {
    let mut m = Match::flying(1);
    m.aim(0, 0.0);
    m.run(299);
    let mut late = m.clone();
    m.age_ns = 50 * MS;
    m.step();
    assert_eq!(m.hits(1).len(), 1);
    late.age_ns = 50 * MS + 1;
    late.step();
    assert_eq!(late.duel.view().seats[0].gauge, 298.0 / 300.0);
    late.age_ns = 200 * MS + 1;
    let before = late.duel.view();
    late.run(1_000);
    assert_eq!(late.duel.view(), before);
    late.age_ns = 5_000 * MS - 1;
    late.step();
    assert_eq!(late.duel.end(), None);
    late.age_ns += 1;
    late.step();
    assert_eq!(late.duel.end(), Some(DuelEnd::Lost));
    assert_eq!(late.news, [(late.steps, DuelEvent::End(DuelEnd::Lost))]);
}

/// L'adversaire meurt en attendant sa réapparition : sans résultat, et il ne repart pas.
#[test]
fn an_enemy_lost_while_waiting_never_comes_back() {
    let mut m = Match::flying(1);
    m.crash(1);
    assert!(m.duel.ask(1));
    m.run(2_500);
    let mut out = drone_rules::DuelEvents::new();
    m.duel.lose(&mut out);
    m.duel.lose(&mut out);
    assert_eq!(out[..], [DuelEvent::End(DuelEnd::Lost)]);
    m.run(5_000);
    assert!(m.news.is_empty(), "{:?}", m.news);
    assert_eq!(m.duel.view().seats[1].score, 0);
}

/// Drones qui tournent, se visent par moments, s'écrasent, réapparaissent et réparent.
fn wild(m: &mut Match, swapped: bool, steps: u32) {
    let of = |seat: usize| if swapped { 1 - seat } else { seat };
    let mut placed = m.news.len();
    for _ in 0..steps {
        let t = f64::from(m.steps) * 1e-3;
        for role in [0, 1] {
            let seat = of(role);
            let turn = 0.2 * t + 3.0 * role as f64;
            if !m.duel.view().seats[seat].protected && m.drones[seat].armed {
                m.put(seat, dvec3(9.0 * turn.cos(), 9.0 * turn.sin(), 3.0));
            }
        }
        for role in [0, 1] {
            let seat = of(role);
            let rate = 0.7 + 0.2 * role as f64;
            m.aim(seat, 8.0 * (rate * t).sin());
            if m.steps % (40_000 + 9_000 * role as u32) == 39_000 {
                m.crash(seat);
                m.duel.ask(seat);
            }
        }
        m.step();
        while let Some((_, e)) = m.news.get(placed).copied() {
            placed += 1;
            if let DuelEvent::Respawn { seat, start } = e {
                m.put(seat, m.duel.mode().starts[start].ground);
                m.fly(seat);
            }
        }
    }
}

#[test]
fn a_copy_taken_in_the_middle_of_a_gauge_plays_the_same_game() {
    let mut m = Match::flying(3);
    while m.duel.view().seats[0].gauge < 0.5 {
        wild(&mut m, false, 1);
    }
    let mut copy = m.clone();
    for m in [&mut m, &mut copy] {
        wild(m, false, 120_000);
    }
    assert!(m.news.len() > 4, "{:?}", m.news);
    assert_eq!(m.news, copy.news);
    assert_eq!(m.duel.view(), copy.duel.view());
}

/// Les places échangées, tout s'échange. L'hélice, elle, est tirée d'après la place.
#[test]
fn no_seat_is_favoured() {
    let mirrored = |e: DuelEvent, swapped: bool| {
        let to = |seat: usize| if swapped { 1 - seat } else { seat };
        match e {
            DuelEvent::Hit { seat, .. } => (0, to(seat)),
            DuelEvent::Respawn { seat, start } => (1 + start, to(seat)),
            DuelEvent::Repaired { seat, stand } => (10 + stand, to(seat)),
            DuelEvent::Idle { seat } => (15, to(seat)),
            DuelEvent::End(DuelEnd::Won(seat)) => (20, to(seat)),
            DuelEvent::End(_) => (21, 0),
        }
    };
    let play = |swapped: bool| {
        let mut m = Match::flying(5);
        wild(&mut m, swapped, 200_000);
        let mut all: Vec<_> = m
            .news
            .iter()
            .map(|(k, e)| (*k, mirrored(*e, swapped)))
            .collect();
        all.sort_unstable();
        all
    };
    let normal = play(false);
    assert!(normal.iter().any(|(_, e)| *e == (0, 0)), "{normal:?}");
    assert!(normal.iter().any(|(_, e)| *e == (0, 1)), "{normal:?}");
    assert_eq!(normal, play(true));
}

#[test]
fn an_impossible_file_is_refused() {
    let refused = |from: &str, to: &str| {
        let text = DUEL.replacen(from, to, 1);
        assert_ne!(text, DUEL);
        assert!(DuelMode::from_toml(&text, "essai").is_err(), "{to}");
    };
    refused("camera_deg = 10.0", "camera_deg = 10.1");
    refused("camera_deg = 10.0", "camera_deg = nan");
    refused("normal = 4.0", "normal = 0.0");
    refused("duration_s = 180", "duration_s = 5");
    refused("[25.0, 0.0, 0.0]", "[-24.0, 0.0, 0.0]");
    refused("[25.0, 0.0, 0.0]", "[inf, 0.0, 0.0]");
    refused("radius_m = 1.0", "radius_m = 0.0");
    refused("warn_s = 5.0", "warn_s = 10.1");
    refused("point_s = 10.0", "point_s = 0.0");
    refused("hop_s = 1.0", "hop_s = nan");
    refused("height_m = 0.5", "height_m = -0.1");
    refused("speed_mps = 0.5", "speed_mps = inf");
    refused("[idle]", "[autre]");
    refused("kind = \"duel\"", "kind = \"free\"");
    refused("kind = \"duel\"", "kind = \"duel\"\nautre = 1");
    refused("schema = 1", "schema = 0");
}

/// Une hélice au plus bas sort du tirage : cinq touches ne tombent jamais toutes sur la même.
#[test]
fn a_propeller_is_never_hit_more_than_three_times() {
    let mut full = 0;
    for seed in 0..300 {
        let mut m = Match::flying(seed);
        m.aim(0, 0.0);
        m.run(5 * 1_800);
        let laser = m.duel.view().seats[1].laser;
        assert_eq!(laser.iter().sum::<u8>(), 5);
        assert!(laser.iter().all(|n| *n <= 3), "{laser:?}");
        full += u32::from(laser.contains(&3));
    }
    assert!(full > 20, "{full}");
}
