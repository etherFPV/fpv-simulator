//! Drone de tête : il reste sur son tracé, dans ses limites, et ne dépend que du temps.
mod common;
use common::line;
use drone_rules::{Dot, Lead, Route};
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::{PI, TAU};

fn stadium(straight: f64, radius: f64) -> Route {
    let (approach, lap) = line(straight, radius);
    Route::new(&approach, &lap).unwrap()
}

/// Le long de trois tours, un instant toutes les 5 ms.
fn times(lead: &Lead) -> Vec<f64> {
    let far = 10.0 + lead.route().approach_m() + 3.0 * lead.route().lap_m();
    let all = (0..).map(|k| 0.005 * f64::from(k));
    all.take_while(|t| lead.motion(0, *t).along_m < far)
        .collect()
}

/// Vitesse la plus petite, une fois lancé.
fn slowest(lead: &Lead) -> f64 {
    let launched = |t: &f64| *t > lead.launch_s(0);
    let speeds = times(lead).into_iter().filter(launched);
    speeds
        .map(|t| lead.motion(0, t).speed_mps)
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn it_slows_to_seventy_percent_of_what_the_turn_allows() {
    // Rayons calculés par la conception : 14 m/s sous 2 g, puis sous 5 g.
    for (radius, felt_g) in [(11.5, 2.0), (4.1, 5.0)] {
        let lead = Lead::new(stadium(60.0, radius), 14.0, felt_g, &[10.0]).unwrap();
        let slow = slowest(&lead);
        assert!(
            (slow / (0.7 * 14.0) - 1.0).abs() < 0.01,
            "{radius} m : {slow}"
        );
    }
    // Le niveau facile, lui, ne ralentit pas.
    let lead = Lead::new(stadium(60.0, 11.5), 8.0, 2.0, &[10.0]).unwrap();
    assert!((slowest(&lead) - 8.0).abs() < 1e-9);
}

/// En haut d'une bosse, la gravité aide à tourner ; au fond d'un creux, elle s'ajoute.
#[test]
fn a_dip_is_slower_than_a_hump() {
    let slow = |up: f64| {
        let center = dvec3(0.0, 0.0, 2.0);
        let lap: Vec<_> = (0..=600)
            .map(|k| {
                let a = TAU * f64::from(k) / 600.0;
                let out = DQuat::from_rotation_z(a) * DVec3::X;
                Dot {
                    at: center + 20.0 * out,
                    direction: DVec3::Z.cross(out),
                    curvature: DVec3::Z * up / 20.0,
                }
            })
            .collect();
        let route = Route::new(&[], &lap).unwrap();
        slowest(&Lead::new(route, 40.0, 2.0, &[0.0]).unwrap())
    };
    // v² = r·g·(f − 1) au creux, r·g·(f + 1) sur la bosse.
    let expected = |k: f64| 0.7 * (20.0 * 9.80665 * k).sqrt();
    assert!((slow(1.0) - expected(1.0)).abs() < 1e-6, "{}", slow(1.0));
    assert!((slow(-1.0) - expected(3.0)).abs() < 1e-6, "{}", slow(-1.0));
}

#[test]
fn it_stays_on_the_line_and_never_jerks() {
    for speed in [8.0, 11.0, 14.0] {
        let lead = Lead::new(stadium(40.0, 6.0), speed, 2.0, &[10.0]).unwrap();
        let mut last = lead.motion(0, 0.0);
        assert_eq!((last.along_m, last.speed_mps), (10.0, 0.0));
        for t in times(&lead).into_iter().skip(1) {
            let m = lead.motion(0, t);
            assert!(m.speed_mps <= speed + 1e-9);
            assert!(
                m.change_mps2.abs() <= 4.0 + 1e-6,
                "{t} s : {}",
                m.change_mps2
            );
            // La vitesse annoncée est celle du mouvement, même d'un tour au suivant.
            let moved = (m.along_m - last.along_m) / 0.005;
            assert!(
                (moved - 0.5 * (m.speed_mps + last.speed_mps)).abs() < 0.03,
                "{t} s"
            );
            last = m;
            let (at, turn) = lead.pose(0, t);
            // Distance au vrai stade : droites, puis demi-cercles.
            let x = at.x.clamp(0.0, 40.0);
            let off = (at.truncate().distance(glam::dvec2(x, 6.0)) - 6.0).abs();
            let approach = m.along_m < lead.route().approach_m();
            assert!(
                if approach { at.y == 0.0 } else { off < 0.01 },
                "{t} s : {at}"
            );
            // Le nez va vers l'avant et le haut reste vers le haut.
            let ahead = lead.route().dot(m.along_m).direction;
            assert!((turn * DVec3::X).dot(ahead) > 0.7 && (turn * DVec3::Z).z > 0.4);
        }
    }
}

#[test]
fn it_leans_into_the_turn_as_the_force_asks() {
    let lead = Lead::new(stadium(60.0, 11.5), 9.0, 2.0, &[10.0]).unwrap();
    // Au milieu du premier virage, vitesse constante.
    let along = lead.route().approach_m() + 60.0 + 0.5 * PI * 11.5;
    let t = times(&lead);
    let t = t[t.partition_point(|t| lead.motion(0, *t).along_m < along)];
    let up = lead.pose(0, t).1 * DVec3::Z;
    let lean = up.truncate().length() / up.z;
    assert!((lean - 81.0 / 11.5 / 9.80665).abs() < 0.01, "{lean}");
    // Vers le centre, à gauche.
    assert!(up.x < 0.0, "{up}");
}

/// Images à 30, 60 et 144 par seconde : mêmes poses aux mêmes instants.
#[test]
fn the_frame_rate_changes_nothing() {
    let lead = Lead::new(stadium(40.0, 6.0), 11.0, 2.0, &[10.0]).unwrap();
    let play = |rate: u32| {
        let frames = (0..60 * rate).map(|k| lead.pose(0, f64::from(k) / f64::from(rate)));
        frames.step_by(rate as usize).collect::<Vec<_>>()
    };
    assert_eq!(play(30), play(60));
    assert_eq!(play(30), play(144));
}

/// Un départ au milieu de la boucle, puis au bout : il passe la ligne sans saut.
#[test]
fn every_start_leaves_from_its_place() {
    let route = stadium(40.0, 6.0);
    let end = route.approach_m() + route.lap_m();
    let lead = Lead::new(route, 11.0, 2.0, &[10.0, 50.0, end - 1.0, end + 3.0]).unwrap();
    for (k, from) in [10.0, 50.0, end - 1.0, end + 3.0].into_iter().enumerate() {
        let mut last = lead.motion(k, -3.0).along_m;
        assert!((last - from).abs() < 1e-9);
        for n in 1..6_000 {
            let along = lead.motion(k, 0.01 * f64::from(n)).along_m;
            assert!(
                (0.0..0.12).contains(&(along - last)),
                "{k} : {last} puis {along}"
            );
            last = along;
        }
        assert!(last > from + 300.0);
    }
}

#[test]
fn an_impossible_line_is_refused() {
    let dot = |x: f64| Dot {
        at: DVec3::X * x,
        direction: DVec3::X,
        curvature: DVec3::ZERO,
    };
    assert!(Route::new(&[], &[]).is_none());
    assert!(Route::new(&[], &[dot(0.0), dot(0.0), dot(0.0)]).is_none());
    assert!(Route::new(&[dot(f64::NAN)], &[dot(0.0), dot(1.0), dot(2.0), dot(0.0)]).is_none());
    let route = || stadium(40.0, 6.0);
    for (speed, felt) in [(0.0, 2.0), (f64::NAN, 2.0), (8.0, 1.0)] {
        assert!(Lead::new(route(), speed, felt, &[0.0]).is_none());
    }
    assert!(Lead::new(route(), 8.0, 2.0, &[f64::INFINITY]).is_none());
}
