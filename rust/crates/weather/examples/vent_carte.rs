//! Durée du calcul du vent d'une carte et coût de sa lecture en cinq points.
//! `vent_carte DECOR.dscol...`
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
        let Ok(Some(map)) = map else { continue };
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
