//! Le vent ne saute nulle part dans l'air des vraies cartes.
use glam::{DQuat, DVec3, dvec3};
use map_core::{Document, Quality, build};
use weather::{CELL_M, Scenario, WindMap};

/// Écart entre deux lignes : pas un multiple des cases, pour les couper à toutes les places.
const APART_M: f64 = 2.07;
const STRIDE_M: f64 = 0.05;
/// Reste connu : 0,42 m/s dans « Bando freestyle », à 5 cm d'un mur irrégulier, contre une poche
/// d'air fermée large d'une case. Ailleurs, rien au-dessus de 0,02.
const JUMP_MPS: f64 = 0.5;

/// Surfaces traversées par un segment : nombre, et sorties moins entrées.
fn crossed(walls: &[[DVec3; 3]], from: DVec3, way: DVec3) -> (i32, i32) {
    let hit = |[a, b, c]: &[DVec3; 3]| -> i32 {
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
fn worst(json: &str) -> (f64, DVec3) {
    let document = Document::from_json(json).unwrap();
    let scene = build(&document, Quality::Final).unwrap().scene;
    let weather = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
    let scenario = Scenario::from_toml(weather).unwrap();
    let map = WindMap::new(&scene, &scenario, 0.0, CELL_M).unwrap();
    let map = map.expect("des obstacles");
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
    // Un drone n'est ni dans un mur, ni au-delà du bout du terrain, et peut toucher une surface.
    let up = dvec3(1.3, 0.7, 200.0);
    let flown = |p: DVec3, way: DVec3| {
        crossed(&walls, p - 0.025 * way, 0.05 * way).0 == 0
            && crossed(&walls, p, up).1 <= 0
            && crossed(&walls, p, -up).0 > 0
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
        (
            "maison",
            include_str!("../../../../maps/interieur/maison.json"),
        ),
    ] {
        let (jump, at) = worst(json);
        println!("{name} : pire saut {jump:.2} m/s en {at:.2}");
        assert!(jump < JUMP_MPS, "{name} : {jump:.2} m/s en {at:.2}");
    }
}
