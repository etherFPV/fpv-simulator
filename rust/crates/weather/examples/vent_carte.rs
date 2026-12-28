//! Durée du calcul du vent d'une carte et coût de sa lecture en cinq points.
//! `vent_carte DECOR.dscol...`
//!
//! Avec `TEMOIN=dossier` : garde les vents lus, ou les compare à ceux déjà gardés.
use glam::{DQuat, DVec3, dvec3};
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
        if let Ok(folder) = std::env::var("TEMOIN") {
            witness(
                &map,
                [low, high],
                scenario.roughness_m,
                &format!("{folder}/{}", bytes.len()),
            );
        }
        jumps(&map, &scene, [low, high], scenario.wind_mps);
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

/// Pire changement du vent en 1 cm, dans cette météo, sur 20 000 trajets droits de 10 m pris au
/// hasard. Un centimètre qui traverse une surface du décor, dans un mur ou hors du terrain, ne compte pas.
fn jumps(map: &WindMap, scene: &dscol::Scene, [low, high]: [[f64; 2]; 2], wind: f64) {
    let mut walls = vec![];
    for i in &scene.instances {
        let mesh = &scene.meshes[i.mesh as usize];
        let [w, x, y, z] = i.rotation_wxyz;
        let turn = DQuat::from_xyzw(x, y, z, w).normalize();
        let place = |v: u32| {
            let local = DVec3::from_array(mesh.vertices[v as usize].map(f64::from));
            DVec3::from_array(i.position) + turn * (local * i.scale)
        };
        walls.extend(mesh.triangles.iter().map(|t| t.map(place)));
    }
    // Surfaces que ce segment traverse.
    let hits = |from: DVec3, way: DVec3| {
        let hit = |[a, b, c]: &[DVec3; 3]| {
            let (u, v) = (*b - *a, *c - *a);
            let h = way.cross(v);
            let det = u.dot(h);
            if det.abs() < 1e-12 {
                return false;
            }
            let s = (from - *a) / det;
            let q = s.cross(u);
            let (x, y, t) = (s.dot(h), way.dot(q), v.dot(q));
            x >= 0.0 && y >= 0.0 && x + y <= 1.0 && (0.0..=1.0).contains(&t)
        };
        walls.iter().filter(|w| hit(w)).count()
    };
    // Dans un mur ou sous le sol : un nombre impair de surfaces au-dessus. Un drone n'y est pas.
    // Rien dessous : au-delà du bout du terrain, hors de la carte.
    let up = dvec3(1.3, 0.7, 200.0);
    let solid = |p: DVec3| hits(p, up) % 2 == 1 || hits(p, -up) == 0;
    // Un centimètre et un peu plus : la place d'un mur est connue à 8 mm près.
    let crossed =
        |p: DVec3, way: DVec3| hits(p - 1.5 * way, 4.0 * way) > 0 || solid(p) || solid(p + way);
    let mut seed = 1u64;
    let mut number = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut found = vec![];
    for n in 0..20_000 {
        let mut p = dvec3(
            low[0] + (high[0] - low[0]) * number(),
            low[1] + (high[1] - low[1]) * number(),
            50.0 * number(),
        );
        let way = 0.01 * [DVec3::X, DVec3::Y, DVec3::Z][n % 3];
        let mut before = map.at(p);
        for _ in 0..1_000 {
            let here = map.at(p + way);
            if let (Some(a), Some(b)) = (before, here) {
                let jump = wind * (a.0 - b.0).length();
                if jump > 0.05 && !crossed(p, way) {
                    found.push((jump, p, way));
                }
            }
            (before, p) = (here, p + way);
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let over = |limit: f64| found.iter().filter(|f| f.0 > limit).count();
    println!(
        "  sauts en 1 cm, sur 20 millions : {} au-dessus de 0,05 m/s, {} de 0,2, {} de 1",
        over(0.05),
        over(0.2),
        over(1.0)
    );
    for (jump, p, way) in found.iter().take(3) {
        println!("    {jump:.2} m/s en {p:.2}, vers {:.0}", way * 100.0);
    }
}
