mod common;
use common::*;
use drone_rules::*;
use glam::{DVec3, dvec3};
use std::f64::consts::TAU;

/// Cercle de 20 m de rayon à vitesse constante, portique tous les quarts de tour.
const RADIUS: f64 = 20.0;

fn ring() -> Game {
    let gates = (0..4).map(|k| {
        let a = TAU / 4.0 * f64::from(k) + 0.3;
        let center = RADIUS * dvec3(a.cos(), a.sin(), 0.0);
        // Un azimut va de -360 à 360.
        gate(&format!("g{k}"), center, a.to_degrees() + 90.0 - 360.0)
    });
    game(Kind::Race, course(gates.collect()), None)
}

/// Position au pas `k`, à 10 m/s.
fn at(k: u32) -> DVec3 {
    let (sin, cos) = (0.01 * f64::from(k) / RADIUS).sin_cos();
    RADIUS * dvec3(cos, sin, 0.0)
}

#[test]
fn lap_time_is_exact() {
    let expected = TAU * RADIUS / 10.0 * 1e9;
    let mut f = Flying::new(ring());
    f.fly((0..66_000).map(at));
    let laps = f.laps();
    assert_eq!(laps.len(), 5);
    for (lap, _) in &laps {
        assert!((lap.ns as f64 - expected).abs() < 2_000.0, "{lap:?}");
        assert_eq!(lap.unranked, Reasons::default());
    }
    // Trois tours : la somme exacte des trois derniers, dès le troisième.
    let threes: Vec<_> = laps.iter().map(|(_, three)| three.map(|t| t.ns)).collect();
    let sum = |k: usize| Some(laps[k - 2..=k].iter().map(|(l, _)| l.ns).sum::<u64>());
    assert_eq!(threes, [None, None, sum(2), sum(3), sum(4)]);
}

/// Un défaut d'un tour reste dans la série, même si les suivants sont propres.
#[test]
fn a_series_keeps_the_faults_of_each_lap() {
    let mut f = Flying::new(ring());
    for k in 0..66_000 {
        // Un seul pas : aide au premier tour, manette au deuxième.
        f.pilot.assisted = k == 2_000;
        f.pilot.device = if k == 20_000 {
            Device::Gamepad
        } else {
            Device::Radio
        };
        f.step(true, at(k));
    }
    let state = |t: Timed| (t.flight == Flight::Assisted, t.unranked == Reasons::DEVICE);
    let seen: Vec<_> = f
        .laps()
        .iter()
        .map(|(lap, three)| (state(*lap), three.map(state)))
        .collect();
    assert_eq!(
        seen,
        [
            ((true, false), None),
            ((false, true), None),
            ((false, false), Some((true, true))),
            ((false, false), Some((false, true))),
            ((false, false), Some((false, false))),
        ]
    );
}

#[test]
fn pause_and_freeze_cost_nothing() {
    // Le pas `stop` franchit le troisième portique : la pause est juste avant.
    let stop = ((TAU / 2.0 + 0.3) * RADIUS / 0.01).ceil() as u32;
    let fly = |still: u32, frozen: bool| {
        let mut f = Flying::new(ring());
        f.fly((0..stop).map(at));
        assert_eq!(f.passes(), [0, 1]);
        if frozen {
            f.game.frozen();
        }
        for _ in 0..still {
            f.step(false, at(stop - 1));
        }
        f.fly([at(stop)]);
        assert_eq!(f.passes(), [0, 1, 2]);
        f.fly((stop + 1..20_000).map(at));
        f
    };
    let straight = fly(0, false);
    assert_eq!(fly(10_000, false).seen, straight.seen);
    let (frozen, clean) = (fly(3_000, true).laps()[0].0, straight.laps()[0].0);
    assert_eq!(frozen.ns, clean.ns);
    let reasons = (frozen.unranked, clean.unranked);
    assert_eq!(reasons, (Reasons::FROZEN, Reasons::default()));
}

/// Générateur simple, à graine fixe.
struct Dice(u64);
impl Dice {
    /// De 0 à `max`.
    fn next(&mut self, max: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * max
    }
}

/// De 1 à 80 m/s : un tiers dans l'ordre, un tiers à l'envers, un tiers hors de l'ordre.
#[test]
fn ten_thousand_crossings() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let gates: Vec<_> = (0..20)
        .map(|k| {
            let center = dvec3(20.0 * f64::from(k), dice.next(9.0), 5.0);
            gate(&format!("g{k}"), center, dice.next(360.0))
        })
        .collect();
    let mut f = Flying::new(game(Kind::Race, course(gates.clone()), None));
    let (mut next, mut expected) = (0, vec![]);
    for k in 0..10_000 {
        let which = match k % 3 {
            2 => (next + 1 + dice.next(18.9) as usize) % 20,
            _ => next,
        };
        let g = &gates[which];
        let azimuth = g.azimuth_deg.to_radians();
        let ahead = dvec3(azimuth.cos(), azimuth.sin(), 0.0);
        let left = DVec3::Z.cross(ahead);
        let aim = DVec3::from_array(g.center_m)
            + left * (dice.next(1.9) - 0.95)
            + DVec3::Z * (dice.next(1.9) - 0.95);
        let way = if k % 3 == 1 { -ahead } else { ahead };
        let pace = way * (1.0 + dice.next(79.0)) * 1e-3;
        let begin = aim - pace * (2.0 + dice.next(1.0));
        // Arrivée et départ à la verticale, 500 m plus haut : loin des ouvertures.
        f.fly([begin + DVec3::Z * 500.0]);
        f.fly((0..6).map(|n| begin + pace * f64::from(n)));
        f.fly([begin + pace * 5.0 + DVec3::Z * 500.0]);
        if k % 3 == 0 {
            expected.push(next as u32);
            next = (next + 1) % 20;
        }
        if k % 100 == 0 {
            assert_eq!(f.passes().len(), expected.len(), "passage {k}");
        }
    }
    assert_eq!(f.passes(), expected);
}

#[test]
fn two_gates_in_one_step() {
    // 80 m/s : 8 cm par pas ; portiques à 3 cm.
    let near = |first: f64, second: f64| {
        let gates = vec![
            gate("a", DVec3::X * first, 0.0),
            gate("b", DVec3::X * second, 0.0),
        ];
        let mut f = Flying::new(game(Kind::Race, course(gates), None));
        f.fly([DVec3::X * -0.05, DVec3::X * 0.03, DVec3::X * 0.11]);
        f
    };
    let f = near(-0.03, 0.0);
    assert_eq!(f.passes(), [0, 1]);
    let time = |e: &GameEvent| match e {
        GameEvent::Gate { lap_ns, .. } => Some(*lap_ns),
        _ => None,
    };
    let times: Vec<_> = f.seen.iter().filter_map(time).collect();
    assert_eq!(times, [0, 375_000]);
    // Dans l'autre ordre, le second est derrière quand il devient attendu.
    assert_eq!(near(0.0, -0.03).passes(), [0]);
}
