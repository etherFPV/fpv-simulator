//! Poursuivant : il tient l'écart malgré son retard, et l'allure ne change pas le vol à 100 %.
use drone_core::State;
use drone_params::DroneParams;
use drone_pilot::pursuit::Pursuit;
use drone_pilot::rates::Rates;
use drone_pilot::track::Track;
use glam::{DQuat, DVec3, dvec3};
use map_format::TracePoint;

/// Écart après une minute, et écart le plus grand des 40 dernières secondes. Le drone de tête va à
/// `lead`, le tracé permet `top`.
fn chase(lead: f64, top: f64, start: f64, reaction_s: f64) -> (f64, f64) {
    let mut pilot = Pursuit::new(lead / top, reaction_s);
    let (mut gap, mut speed, mut worst) = (start, 0.0, 0.0f64);
    for k in 0..6_000 {
        let time = 0.01 * f64::from(k);
        let wanted = top * pilot.pace(time, gap);
        // Le drone met un tiers de seconde à changer de vitesse.
        speed += 0.03 * (wanted - speed);
        gap += 0.01 * (lead - speed);
        if time > 20.0 {
            worst = worst.max(gap);
        }
    }
    (gap, worst)
}

#[test]
fn it_settles_behind_the_lead() {
    for (lead, top) in [(8.0, 14.0), (11.0, 16.0), (6.0, 20.0)] {
        for start in [10.0, 35.0] {
            // Du joueur le plus vif au plus lent.
            for reaction_s in [0.25, 0.6] {
                let (gap, worst) = chase(lead, top, start, reaction_s);
                assert!((gap - 8.0).abs() < 0.5, "{lead} sur {top} : {gap}");
                assert!(worst < 12.0, "{lead} sur {top} depuis {start} : {worst}");
            }
        }
    }
}

/// Un drone de tête aussi rapide que le tracé : parti de loin, il le rattrape quand même.
#[test]
fn it_catches_a_lead_as_fast_as_the_line() {
    let (gap, _) = chase(14.0, 14.0, 25.0, 0.4);
    assert!((gap - 8.0).abs() < 0.5, "{gap}");
}

/// Il ne réagit à rien de ce qui vient de se passer.
#[test]
fn it_sees_late() {
    let mut pilot = Pursuit::new(0.5, 0.35);
    let pace: Vec<_> = (0..200)
        .map(|k| pilot.pace(0.01 * f64::from(k), if k < 100 { 8.0 } else { 20.0 }))
        .collect();
    assert!(pace[..134].iter().all(|p| (p - 0.5).abs() < 1e-9));
    assert!(pace[137] > 0.8);
}

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base/data/drones/5inch-6s"
);

/// `speed` : vitesse prévue selon la distance.
fn line(
    count: u32,
    place: impl Fn(f64) -> [f64; 2],
    bend: f64,
    speed: impl Fn(f64) -> f64,
) -> Track {
    let points: Vec<_> = (0..count)
        .map(|k| {
            let along_m = 0.1 * f64::from(k);
            let [x, toward] = place(along_m);
            TracePoint {
                position_m: [x, 0.0, 5.0],
                direction: [toward, 0.0, 0.0],
                curvature: [0.0, if k < 500 { 0.0 } else { bend }, 0.0],
                along_m,
                speed_mps: speed(along_m),
                time_s: along_m,
            }
        })
        .collect();
    let settings = std::fs::read_to_string(format!("{ROOT}/betaflight.txt")).unwrap();
    let table = vec![[0.0, 0.0], [10.0, 0.25], [80.0, 1.0]];
    let pace = 0.8;
    Track::new(&points, pace, table, Rates::read(&settings).unwrap())
}

/// Ligne droite de 100 m, de plus en plus rapide, puis un virage.
fn track() -> Track {
    line(1_000, |x| [x, 1.0], 0.05, |x| 5.0 + 0.1 * x)
}

fn state(x: f64) -> State {
    let text = std::fs::read_to_string(format!("{ROOT}/physics.toml")).unwrap();
    let params = DroneParams::from_toml(&text).unwrap();
    let turn = DQuat::from_rotation_y(0.4);
    let mut s = State::new(&params, dvec3(x, 0.2, 4.9), turn);
    s.velocity = DVec3::X * 7.0;
    s.specific_force = DVec3::Z * 11.0;
    s
}

#[test]
fn full_pace_changes_nothing_and_a_lower_one_slows_down() {
    let (mut plain, mut paced, mut slow) = (track(), track(), track());
    paced.set_pace(1.0);
    slow.set_pace(0.5);
    let mut free = 0;
    for k in 0..900 {
        let s = state(0.1 * f64::from(k));
        let expected = plain.steer(&s);
        assert_eq!(paced.steer(&s), expected, "pas {k}");
        // Trop vite pour l'allure demandée : manche plus en arrière, sauf s'il est déjà au bout.
        let (slower, normal) = (slow.steer(&s).0[1], expected.0[1]);
        assert!(slower < normal || normal == -1.0, "pas {k}");
        free += u32::from(normal > -1.0);
    }
    assert!(free > 600, "{free}");
}

/// À la moitié de l'allure, la moitié de la vitesse prévue est la bonne vitesse.
#[test]
fn the_paced_speed_is_the_wanted_one() {
    let steer = |pace: f64, speed: f64| {
        let mut t = line(1_000, |x| [x, 1.0], 0.0, |_| 10.0);
        t.set_pace(pace);
        let mut s = state(20.0);
        s.velocity = DVec3::X * speed;
        t.steer(&s)
    };
    assert_eq!(steer(0.5, 4.0), steer(1.0, 8.0));
    assert_ne!(steer(0.5, 4.0), steer(0.5, 8.0));
}

/// Aller puis retour par le même chemin : la distance dit de quel passage il s'agit.
#[test]
fn a_restart_takes_the_right_way_of_the_line() {
    let there_and_back = |along: f64| {
        if along < 100.0 {
            [along, 1.0]
        } else {
            [200.0 - along, -1.0]
        }
    };
    let go = |along: f64| {
        let mut t = line(2_000, there_and_back, 0.0, |_| 5.0);
        t.seek(along);
        let mut s = state(80.0);
        s.attitude = DQuat::IDENTITY;
        s.velocity = DVec3::ZERO;
        t.steer(&s).0[1]
    };
    assert!(
        go(80.0) > 0.1 && go(120.0) < -0.1,
        "{} {}",
        go(80.0),
        go(120.0)
    );
    // Au-delà du bout : le dernier point.
    assert!(go(1e9) < 0.0);
}
