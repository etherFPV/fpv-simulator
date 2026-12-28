//! Durée du calcul du vent d'une carte et coût de sa lecture en cinq points.
//! `vent_carte DECOR.dscol...`
//!
//! Avec `TEMOIN=dossier` : garde les vents lus, ou les compare à ceux déjà gardés.
use glam::{DVec3, dvec3};
use std::hint::black_box;
use std::time::Instant;
use weather::{CELL_M, Scenario, WindMap};

fn main() {
    let text = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
    let scenario = Scenario::from_toml(text).expect("météo du jeu");
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("décor lisible");
        let scene = dscol::Scene::from_bytes(&bytes).expect("décor valide");
        let Some([low, high]) = scene.footprint() else {
            continue;
        };
        let start = Instant::now();
        let map = WindMap::new(&scene, &scenario, 0.0, CELL_M);
        let spent = 1e3 * start.elapsed().as_secs_f64();
        let sides = [high[0] - low[0], high[1] - low[1]];
        println!(
            "{:.0} × {:.0} m : {map:?}, {spent:.0} ms",
            sides[0], sides[1]
        );
        let start = Instant::now();
        let needed = WindMap::is_needed(&scene, &scenario, 0.0, CELL_M);
        println!(
            "  obstacles : {needed}, trouvé en {:.0} ms",
            1e3 * start.elapsed().as_secs_f64()
        );
        let Ok(Some(map)) = map else { continue };
        if let Ok(folder) = std::env::var("TEMOIN") {
            witness(
                &map,
                [low, high],
                scenario.roughness_m,
                &format!("{folder}/{}", bytes.len()),
            );
        }
        let middle = dvec3(0.5 * (low[0] + high[0]), 0.5 * (low[1] + high[1]), 2.0);
        let mut times: Vec<f64> = (0..100_000)
            .map(|n| {
                let turn = f64::from(n) * 1e-3;
                let away = dvec3(turn.sin() * sides[0], turn.cos() * sides[1], 1.0) * 0.4;
                let start = Instant::now();
                for hub in [DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::X, -DVec3::Y] {
                    black_box(map.at(black_box(middle + away + 0.1 * hub)));
                }
                1e6 * start.elapsed().as_secs_f64()
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "  cinq points : médiane {:.2} µs, p99 {:.2} µs",
            times[50_000], times[99_000]
        );
    }
}

/// Vents tous les 3 m environ, écrits s'il n'y a rien à comparer.
fn witness(map: &WindMap, [low, high]: [[f64; 2]; 2], roughness: f64, path: &str) {
    let steps = |from: f64, to: f64| {
        let count = ((to - from) / 3.1) as u32;
        (0..count).map(move |n| from + 3.1 * f64::from(n))
    };
    let (mut old, mut gaps, mut lost) = (std::fs::read(path).ok(), vec![], 0);
    let (mut out, mut n) = (vec![], 0);
    for z in steps(-9.7, 110.0) {
        for y in steps(low[1] - 80.0, high[1] + 80.0) {
            for x in steps(low[0] - 80.0, high[0] + 80.0) {
                let here = map.at(dvec3(x, y, z)).map(|w| w.0);
                if let Some(old) = &mut old {
                    let axis = |a: usize| {
                        let at = 24 * n + 8 * a;
                        f64::from_le_bytes(old[at..at + 8].try_into().expect("huit octets"))
                    };
                    let before = dvec3(axis(0), axis(1), axis(2));
                    if !before.is_nan() {
                        lost += u32::from(here.is_none());
                        // Hors de la grille : le vent libre du scénario venteux.
                        let free = (z.max(1.0) / roughness).ln() / (10.0 / roughness).ln();
                        let free = free * weather::wind_vector(1.0, 240.0);
                        gaps.push((here.unwrap_or(free) - before).length());
                    }
                } else {
                    let kept = here.unwrap_or(DVec3::NAN);
                    out.extend(kept.to_array().into_iter().flat_map(f64::to_le_bytes));
                }
                n += 1;
            }
        }
    }
    if old.is_none() {
        std::fs::write(path, out).expect("témoin écrit");
        return;
    }
    gaps.sort_by(f64::total_cmp);
    let (most, worst) = (gaps[gaps.len() * 999 / 1000], gaps[gaps.len() - 1]);
    println!(
        "  témoin : {} points, 99,9 % sous {most:.4}, pire {worst:.4} ; {lost} hors de la grille",
        gaps.len()
    );
}
