//! Le vent ne saute nulle part dans l'air des vraies cartes.
use dscol::Scene;
use glam::{DQuat, DVec3, dvec3};
use map_core::{Document, Quality, build};
use weather::{CELL_M, Scenario, WindMap};

/// Écart entre deux lignes : pas un multiple des cases, pour les couper à toutes les places.
const APART_M: f64 = 2.07;
const STRIDE_M: f64 = 0.05;
/// Ce que la turbulence ordinaire de la même météo change, en écart type, d'un bout à l'autre d'un
/// 5 pouces : un saut plus petit s'y perd. Avec les échelles de Dryden, à 3 m du sol :
/// 1,25 × 0,413 m/s × √(3 × 0,25 m / 3,05 m) = 0,25 [supposé : un tel saut ne se sent pas].
const JUMP_MPS: f64 = 0.25;

type Triangle = [DVec3; 3];

const MAISON: &str = include_str!("../../../../maps/interieur/maison.json");

/// Décor d'une carte, et ses triangles dans le monde.
fn decor(json: &str) -> (Scene, Vec<Triangle>) {
    let document = Document::from_json(json).unwrap();
    let scene = build(&document, Quality::Final).unwrap().scene;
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
    (scene, walls)
}

fn windy(from_deg: f64) -> Scenario {
    let weather = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
    let scenario = Scenario::from_toml(weather).unwrap();
    Scenario {
        wind_from_deg: from_deg,
        ..scenario
    }
}

/// Surfaces traversées par un segment : nombre, et sorties moins entrées.
fn crossed(walls: &[Triangle], from: DVec3, way: DVec3) -> (i32, i32) {
    let hit = |[a, b, c]: &Triangle| -> i32 {
        let (u, v) = (*b - *a, *c - *a);
        let h = way.cross(v);
        let det = u.dot(h);
        if det.abs() < 1e-12 {
            return 0;
        }
        let s = (from - *a) / det;
        let q = s.cross(u);
        let (x, y, t) = (s.dot(h), way.dot(q), v.dot(q));
        let inside = x >= 0.0 && y >= 0.0 && x + y <= 1.0 && (0.0..=1.0).contains(&t);
        match (inside, u.cross(v).dot(way) > 0.0) {
            (false, _) => 0,
            (true, true) => 1,
            (true, false) => -1,
        }
    };
    let hits = walls.iter().map(hit);
    hits.fold((0, 0), |(n, sum), h| (n + h.abs(), sum + h))
}

/// Cherche les sauts tous les deux mètres environ, dans les trois sens. Rend le pire et sa place.
fn worst(scene: &Scene, walls: &[Triangle], from_deg: f64) -> (f64, DVec3) {
    let scenario = windy(from_deg);
    let map = WindMap::new(scene, &scenario, 0.0, CELL_M).unwrap();
    let map = map.expect("des obstacles");
    // Un drone n'est ni dans un mur, ni au-delà du bout du terrain, et peut toucher une surface.
    let up = dvec3(1.3, 0.7, 200.0);
    let flown = |p: DVec3, way: DVec3| {
        crossed(walls, p - 0.025 * way, 0.05 * way).0 == 0
            && crossed(walls, p, up).1 <= 0
            && crossed(walls, p, -up).0 > 0
    };
    let [low, high] = scene.footprint().unwrap();
    let low = [low[0], low[1], -1.0];
    let size = [high[0] - low[0], high[1] - low[1], 50.0];
    let read = |p: DVec3| map.at(p).map(|w| scenario.wind_mps * w.0);
    let mut worst = (0.0f64, DVec3::ZERO);
    for axis in 0..3 {
        let way = DVec3::AXES[axis];
        let [one, two] = [(axis + 1) % 3, (axis + 2) % 3];
        let lines = |a: usize| 0..(size[a] / APART_M) as u32;
        for (i, j) in lines(one).flat_map(|i| lines(two).map(move |j| (i, j))) {
            let mut from = low;
            from[one] += 0.013 + APART_M * f64::from(i);
            from[two] += 0.017 + APART_M * f64::from(j);
            let from = DVec3::from_array(from);
            let mut before = read(from);
            for k in 1..(size[axis] / STRIDE_M) as u32 {
                let p = from + STRIDE_M * f64::from(k) * way;
                let here = read(p);
                if let (Some(a), Some(b)) = (before, here) {
                    // Resserre sur la moitié qui change le plus : un saut y reste entier.
                    let (mut near, mut far) = ((p - STRIDE_M * way, a), (p, b));
                    while (far.1 - near.1).length() > worst.0.max(0.02)
                        && far.0.distance(near.0) > 0.0005
                    {
                        let middle = 0.5 * (near.0 + far.0);
                        let middle = (middle, read(middle).unwrap());
                        if (middle.1 - near.1).length() > (far.1 - middle.1).length() {
                            far = middle;
                        } else {
                            near = middle;
                        }
                    }
                    let jump = (far.1 - near.1).length();
                    if jump > worst.0.max(0.02) && flown(near.0, way) {
                        worst = (jump, near.0);
                    }
                }
                before = here;
            }
        }
    }
    worst
}

#[test]
#[ignore = "plus de 5 s"]
fn the_wind_never_jumps_on_the_maps() {
    for (name, json) in [
        (
            "bando-freestyle",
            include_str!("../../../../maps/freestyle/bando-freestyle.json"),
        ),
        (
            "grand-bando",
            include_str!("../../../../maps/tests/grand-bando.json"),
        ),
        (
            "boucle-du-club",
            include_str!("../../../../maps/foret/boucle-du-club.json"),
        ),
        ("club, hauts d'arbres durs", &solid_club()),
        ("maison", MAISON),
    ] {
        let (scene, walls) = decor(json);
        let found = std::thread::scope(|s| {
            let sweep = |from| (from, worst(&scene, &walls, from));
            let all = [240.0, 85.0, 310.0].map(|from| s.spawn(move || sweep(from)));
            all.map(|t| t.join().unwrap())
        });
        for (from, (jump, at)) in found {
            println!("{name}, {from}° : pire saut {jump:.2} m/s en {at:.2}");
        }
        let (from, (jump, at)) = found
            .into_iter()
            .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .unwrap();
        assert!(
            jump < JUMP_MPS,
            "{name}, {from}° : {jump:.2} m/s en {at:.2}"
        );
    }
}

/// Fenêtres vitrées : le vent n'entre nulle part, d'où qu'il vienne.
#[test]
fn no_wind_enters_the_closed_house() {
    let (scene, walls) = decor(MAISON);
    let up = dvec3(0.013, 0.007, 30.0);
    // Entre les murs, du sol au plafond, hors des meubles et des cloisons.
    let steps = |low: f64, high: f64| {
        let count = ((high - low) / 0.19) as u32;
        (0..=count).map(move |n| low + (high - low) * f64::from(n) / f64::from(count))
    };
    let mut inside = vec![];
    for x in steps(0.27, 11.73) {
        for (y, z) in steps(0.27, 8.33).flat_map(|y| steps(0.12, 2.68).map(move |z| (y, z))) {
            let p = dvec3(x, y, z);
            let (roofs, solid) = crossed(&walls, p, up);
            if roofs > 0 && solid == 0 {
                inside.push(p);
            }
        }
    }
    assert!(inside.len() > 10_000, "{}", inside.len());
    for from in (0..360).step_by(15) {
        let map = WindMap::new(&scene, &windy(f64::from(from)), 0.0, CELL_M).unwrap();
        let map = map.expect("des obstacles");
        for p in &inside {
            let wind = map.at(*p);
            assert_eq!(wind, Some((DVec3::ZERO, DVec3::ZERO)), "{from}° {p:.2}");
        }
    }
}

/// La carte du club, avec ses hauts d'arbres durs.
fn solid_club() -> String {
    let club = include_str!("../../../../maps/foret/boucle-du-club.json");
    let open = "\"clear_trunk_m\": 7";
    assert_eq!(club.matches(open).count(), 1);
    club.replace(open, "\"clear_trunk_m\": 7, \"solid_branches\": \"trunk\"")
}

/// Les hauts d'arbres ne sont pas des murs : la forêt garde un vent de forêt, sans poche.
#[test]
fn solid_tops_do_not_wall_the_forest() {
    let scene = decor(&solid_club()).0;
    let scenario = windy(240.0);
    let begin = std::time::Instant::now();
    let map = WindMap::new(&scene, &scenario, 0.0, CELL_M).unwrap();
    println!("{map:?} en {:.2?}", begin.elapsed());
    let map = map.expect("une forêt");
    let ahead = weather::wind_vector(1.0, 240.0);
    for z in [2.0, 5.0, 9.0, 15.0] {
        let points = (0..116).flat_map(|x| (0..76).map(move |y| (x, y)));
        let speeds = points.map(|(x, y)| {
            let p = dvec3(2.0 + f64::from(x), 2.0 + f64::from(y), z);
            map.at(p).unwrap().0.dot(ahead)
        });
        let speeds: Vec<f64> = speeds.collect();
        let least = speeds.iter().copied().fold(f64::INFINITY, f64::min);
        let mean = speeds.iter().sum::<f64>() / speeds.len() as f64;
        let free = (z / scenario.roughness_m).ln() / (10.0 / scenario.roughness_m).ln();
        println!("{z} m : moyenne {mean:.2}, au moins {least:.2}, libre {free:.2}");
        // Plancher de Lee et Black : 0,40 fois le vent au-dessus des arbres.
        assert!(least > 0.35, "{z} m : {least:.2}");
    }
}

/// Le long d'un mur et au-dessus du toit, de biais : autant de vent qu'avec des cases de 0,5 m.
#[test]
fn a_house_does_not_shelter_the_air_beside_it() {
    let (scene, _) = decor(MAISON);
    let read = |cell: f64, p: DVec3| {
        let map = WindMap::new(&scene, &windy(15.0), 0.0, cell).unwrap();
        map.expect("des obstacles").at(p).unwrap().0.length()
    };
    // Murs jusqu'à x = 12 m, toit à 2,9 m. Près du sol, la terre n'est pas un mur de la maison.
    for p in [
        dvec3(13.5, 4.3, 1.5),
        dvec3(13.5, 4.3, 1.1),
        dvec3(6.0, 4.3, 3.4),
    ] {
        let (coarse, fine) = (read(CELL_M, p), read(0.5, p));
        println!("{p} : {coarse:.2} contre {fine:.2}");
        assert!((coarse - fine).abs() < 0.25 * fine, "{p}");
    }
}

/// Plus haut que les troncs de 7 m, l'air est libre au-dessus d'eux seuls, et ralenti dès que leurs
/// hauts sont durs. Mesuré à 9 m par vent de 240° : au moins 0,97 du vent à 10 m, puis 0,48.
#[test]
fn solid_tree_tops_slow_the_wind_above_the_trunks() {
    let solid = decor(&solid_club()).0;
    let mut bare = solid.clone();
    let top = |mesh: u32| {
        let rank = solid.meshes[mesh as usize].triangle_materials[0];
        (21..27).contains(&solid.materials[rank as usize].id)
    };
    bare.instances.retain(|i| !top(i.mesh));
    assert!(bare.instances.len() < solid.instances.len());
    let ahead = weather::wind_vector(1.0, 240.0);
    let [with, without] = [&solid, &bare].map(|scene| {
        let map = WindMap::new(scene, &windy(240.0), 0.0, CELL_M).unwrap();
        let map = map.expect("une forêt");
        let points = (0..116).flat_map(|x| (0..76).map(move |y| (x, y)));
        let speeds = points.map(|(x, y)| {
            let p = dvec3(2.0 + f64::from(x), 2.0 + f64::from(y), 9.0);
            map.at(p).unwrap().0.dot(ahead)
        });
        speeds.fold(f64::INFINITY, f64::min)
    });
    println!("à 9 m : au moins {without:.2} sans les hauts, {with:.2} avec");
    assert!(without > 0.9 && with < 0.6, "{without:.2}, {with:.2}");
}
