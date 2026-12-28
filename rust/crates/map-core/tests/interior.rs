use map_core::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Rayon de contrôle d'un drone de 65 mm.
const DRONE_M: f64 = 0.06;
/// Sol fini au-dessus du terrain.
const FLOOR_M: f64 = 0.1;

type Block = [[f64; 3]; 2];

fn piece() -> Value {
    serde_json::from_str(include_str!("../../../../maps/tests/piece.json")).unwrap()
}

/// Carte réduite à une maison de même taille, départ au milieu de la première pièce.
fn house(size: [f64; 2], params: Value) -> Value {
    let mut all = json!({ "size_m": size, "rooms": [["living", "kitchen"]], "furniture": 1 });
    all.as_object_mut()
        .unwrap()
        .extend(params.as_object().unwrap().clone());
    json!({ "schema_version": 1, "id": "m", "name": "Maison", "seed": 7, "engine": ENGINE,
        "size_m": size, "profile": "standard",
        "layers": [{ "id": "sol", "gen": "terrain.flat" },
            { "id": "maison", "gen": "building.interior", "params": all }],
        "course": { "laps": 1, "target_lap_s": 20, "v_max_mps": 3,
            "start": { "xy_m": [1, 1], "yaw_deg": 0 },
            "elements": [], "passes": [], "finish": 0 } })
}

fn document(d: &Value) -> Result<Document, MapError> {
    Document::from_json(&d.to_string())
}

fn made(d: &Value) -> Build {
    build(&document(d).unwrap(), Quality::Final).unwrap()
}

/// Boîtes de chaque objet, dans son repère. Tout y est fait de pavés de huit sommets.
fn blocks(b: &Build, only: impl Fn(&str) -> bool) -> Vec<(&dscol::Instance, Vec<Block>)> {
    let list = b.scene.instances.iter();
    let list = list.filter(|i| only(&b.objects[&i.object_id]));
    list.map(|i| {
        let boxes = b.scene.meshes[i.mesh as usize].vertices.chunks(8);
        let bounds = |v: &[[f32; 3]]| [v[0].map(f64::from), v[7].map(f64::from)];
        (i, boxes.map(bounds).collect())
    })
    .collect()
}

/// Distance d'un point au solide le plus proche, nulle dedans.
fn gap(solids: &[(&dscol::Instance, Vec<Block>)], p: [f64; 3]) -> f64 {
    let each = solids.iter().flat_map(|(i, boxes)| {
        let [w, _, _, z] = i.rotation_wxyz;
        let (s, c) = (2.0 * w * z, w * w - z * z);
        let d = [0, 1, 2].map(|k| p[k] - i.position[k]);
        let local = [d[0] * c + d[1] * s, d[1] * c - d[0] * s, d[2]];
        boxes.iter().map(move |[low, high]| {
            let out = [0, 1, 2].map(|k| (low[k] - local[k]).max(local[k] - high[k]).max(0.0));
            (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt()
        })
    });
    each.fold(f64::MAX, f64::min)
}

/// Contour de chaque objet, par clé. Maison sans rotation seulement.
fn bounds(b: &Build) -> BTreeMap<&str, Block> {
    let all = blocks(b, |_| true).into_iter().map(|(i, boxes)| {
        let mut all = [[f64::MAX; 3], [f64::MIN; 3]];
        for v in boxes.iter().flatten() {
            let [w, _, _, z] = i.rotation_wxyz;
            let (s, c) = (2.0 * w * z, w * w - z * z);
            let world = [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]];
            for k in 0..3 {
                all[0][k] = all[0][k].min(i.position[k] + world[k]);
                all[1][k] = all[1][k].max(i.position[k] + world[k]);
            }
        }
        (b.objects[&i.object_id].as_str(), all)
    });
    all.collect()
}

fn overlap(a: &Block, b: &Block) -> bool {
    (0..3).all(|k| a[0][k] < b[1][k] - 1e-6 && b[0][k] < a[1][k] - 1e-6)
}

fn is_furniture(key: &str) -> bool {
    ["table", "chaise0", "chaise1", "etagere"]
        .iter()
        .any(|f| key.ends_with(f))
}

/// 200 maisons de tailles diverses : pièces reliées, porte libre, meubles séparés, volume fermé.
#[test]
fn two_hundred_houses_are_sound() {
    let mut furniture = BTreeMap::<String, u32>::new();
    for seed in 0..200 {
        let size = [
            4.0 + f64::from(seed * 37 % 50) / 10.0,
            4.6 + f64::from(seed * 13 % 34) / 10.0,
        ];
        let ceiling = 2.2 + f64::from(seed % 5) / 10.0;
        let mut d = house(size, json!({ "ceiling_m": ceiling }));
        d["seed"] = json!(seed);
        let b = made(&d);
        let all = bounds(&b);
        let pieces: Vec<_> = all.iter().filter(|(k, _)| is_furniture(k)).collect();
        for (n, (key, one)) in pieces.iter().enumerate() {
            let kind = key.rsplit('/').next().unwrap();
            *furniture.entry(kind.into()).or_default() += 1;
            assert!(one[0][2] >= FLOOR_M - 1e-6, "{seed} : {key} sous le sol");
            for (other, there) in &pieces[n + 1..] {
                assert!(!overlap(one, there), "{seed} : {key} dans {other}");
            }
            for (other, there) in all.iter().filter(|(k, _)| k.contains("/mur_")) {
                assert!(!overlap(one, there), "{seed} : {key} dans {other}");
            }
        }

        // On entre et on sort de sous chaque table par ses grands côtés.
        for (key, table) in pieces.iter().filter(|(k, _)| k.ends_with("table")) {
            let long = usize::from(table[1][1] - table[0][1] > table[1][0] - table[0][0]);
            let mut way = **table;
            way[0][1 - long] -= 0.5;
            way[1][1 - long] += 0.5;
            for (other, there) in all.iter().filter(|(k, _)| k != key && !k.ends_with("sol")) {
                assert!(!overlap(&way, there), "{seed} : {other} devant {key}");
            }
        }

        // La porte, vue dans la cloison : 83 × 204 cm, et 1 m libre de chaque côté.
        let wall = &blocks(&b, |k| k == "maison/e0/cloison")[0];
        let (left, right) = (wall.1[0], wall.1[1]);
        assert!((right[0][0] - left[1][0] - 0.83).abs() < 1e-6);
        assert!((wall.1[2][0][2] - 2.04).abs() < 1e-6);
        let [x, y, z] = wall.0.position;
        let along_x = wall.0.rotation_wxyz[3] == 0.0;
        let half = if along_x { [0.4, 1.0] } else { [1.0, 0.4] };
        let free = [
            [x - half[0], y - half[1], z],
            [x + half[0], y + half[1], z + 2.0],
        ];
        let partition = all["maison/e0/cloison"];
        for (key, one) in &pieces {
            assert!(!overlap(one, &free), "{seed} : {key} devant la porte");
            assert!(!overlap(one, &partition), "{seed} : {key} dans la cloison");
        }

        // À 1,2 m du sol, tout point libre se rejoint depuis tout autre, par la porte.
        let solids = blocks(&b, |k| k.starts_with("maison/"));
        let count = size.map(|s| (s / 0.1) as usize);
        let clear = |i: usize, j: usize| {
            let p = [i as f64 * 0.1, j as f64 * 0.1, FLOOR_M + 1.2];
            gap(&solids, p) >= DRONE_M
        };
        let mut open: Vec<Vec<bool>> = (0..=count[0])
            .map(|i| (0..=count[1]).map(|j| clear(i, j)).collect())
            .collect();
        let inside =
            |i: usize, j: usize| (3..count[0] - 2).contains(&i) && (3..count[1] - 2).contains(&j);
        let first = (3..count[0])
            .flat_map(|i| (3..count[1]).map(move |j| (i, j)))
            .find(|&(i, j)| open[i][j]);
        let mut todo = vec![first.unwrap()];
        while let Some((i, j)) = todo.pop() {
            if !std::mem::take(&mut open[i][j]) {
                continue;
            }
            assert!(inside(i, j), "{seed} : fuite en {i}, {j}");
            todo.extend([(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)]);
        }
        for (i, line) in open.iter().enumerate() {
            for (j, left) in line.iter().enumerate() {
                assert!(!(*left && inside(i, j)), "{seed} : {i}, {j} inaccessible");
            }
        }

        // Une surface fermée, tracée dans l'épaisseur de l'enveloppe, reste dans le plein.
        let shell = blocks(&b, |k| {
            ["mur_", "/sol", "/plafond"].iter().any(|s| k.contains(s)) && k != "sol"
        });
        let low = [0.2, 0.2, 0.05];
        let high = [size[0] - 0.2, size[1] - 0.2, FLOOR_M + ceiling + 0.05];
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [low[axis], high[axis]] {
                for i in 0..=12 {
                    for j in 0..=12 {
                        let mut p = [side; 3];
                        p[u] = low[u] + (high[u] - low[u]) * f64::from(i) / 12.0;
                        p[v] = low[v] + (high[v] - low[v]) * f64::from(j) / 12.0;
                        assert!(gap(&shell, p) < 1e-6, "{seed} : trou en {p:?}");
                    }
                }
            }
        }
    }
    // Les règles de pose ne se contentent pas de tout retirer.
    for kind in ["table", "chaise0", "chaise1", "etagere"] {
        let n = furniture.get(kind).copied().unwrap_or(0);
        assert!(n > 200, "{kind} : {n} sur 400 pièces");
    }
}

/// La carte d'essai : du départ, à travers la porte, puis sous la table, tout droit.
#[test]
fn a_small_drone_flies_the_test_map() {
    let b = made(&piece());
    let solids = blocks(&b, |_| true);
    let start = b.course.start.position_m;
    let [door, table] = [0, 1].map(|k| b.course.gates[k].center_m);
    let up = [start[0], start[1], door[2]];
    let before = [table[0] - 0.8, table[1], table[2]];
    let after = [table[0] + 0.6, table[1], table[2]];
    let path = [up, door, before, table, after];
    for pair in path.windows(2) {
        let d = [0, 1, 2].map(|k| pair[1][k] - pair[0][k]);
        for n in 0..=200 {
            let p = [0, 1, 2].map(|k| pair[0][k] + d[k] * f64::from(n) / 200.0);
            // Rayon du drone, et 10 cm de marge.
            let free = gap(&solids, p);
            assert!(free >= DRONE_M + 0.1, "{free} m en {p:?}");
        }
    }
    let crossed = |k: usize, from, to| {
        let c = b.course.gates[k].crossed(from, to);
        c.is_some_and(|c| c.forward)
    };
    assert!(crossed(0, up, before) && crossed(1, before, after));
    // Le départ est posé sur le parquet, avec 30 cm libres autour.
    let around = blocks(&b, |k| !k.ends_with("sol"));
    assert!(gap(&around, start) >= 0.3);
    let floor = blocks(&b, |k| k == "maison/e0/p0/sol");
    assert_eq!(gap(&floor, start), 0.0);
    assert!((gap(&floor, [start[0], start[1], start[2] + 0.01]) - 0.01).abs() < 1e-6);
    // Et c'est bien sous le plateau que l'on passe.
    let top = blocks(&b, |k| k == "maison/e0/p1/table");
    assert_eq!(gap(&top, [table[0], table[1], start[2] + 0.81]), 0.0);
}

/// La maison tourne d'un bloc, sur un relief comme sur un sol plat.
#[test]
fn a_turned_house_on_hills_keeps_its_shape() {
    let mut d = house([8.0, 5.0], json!({ "xy_m": [20, 20], "yaw_deg": 30 }));
    d["size_m"] = json!([60, 60]);
    d["layers"][0] =
        json!({ "id": "sol", "gen": "terrain.noise", "params": { "amp_m": 4, "scale_m": 40 } });
    d["course"]["start"]["xy_m"] = json!([21, 22]);
    let b = made(&d);
    let solids = blocks(&b, |k| k.starts_with("maison/"));
    let (s, c) = libm::sincos(30f64.to_radians());
    let floor = b.course.start.position_m[2];
    let world = |x: f64, y: f64, z: f64| [20.0 + x * c - y * s, 20.0 + x * s + y * c, floor + z];
    let door = solids
        .iter()
        .find(|(i, _)| b.objects[&i.object_id] == "maison/e0/cloison");
    let door = door.unwrap().0.position;
    for n in -10..=10 {
        let ahead = f64::from(n) * 0.05;
        let p = [door[0] + ahead * c, door[1] + ahead * s, floor + 1.0];
        assert!(gap(&solids, p) >= 0.4, "porte bouchée à {ahead}");
    }
    for p in [
        world(0.1, 2.5, 1.0),
        world(4.0, 0.1, 1.0),
        world(4.0, 4.9, 1.0),
    ] {
        assert_eq!(gap(&solids, p), 0.0);
    }
    assert_eq!(gap(&solids, world(1.0, 1.0, -0.01)), 0.0);
}

/// Aucun point d'une pièce à plus de 5 m d'une lampe, à plat, même dans la plus grande maison.
#[test]
fn every_corner_is_near_a_lamp() {
    for (size, count) in [([8.0, 5.0], 2), ([30.0, 20.0], 24)] {
        let b = made(&house(size, json!({ "furniture": 0 })));
        let lamps = blocks(&b, |k| k.contains("/plafonnier"));
        assert_eq!(lamps.len(), count, "{size:?}");
        for (lamp, boxes) in &lamps {
            let top = lamp.position[2] + boxes[0][1][2];
            assert!((top - (FLOOR_M + 2.5 + 0.01)).abs() < 1e-6, "{top}");
        }
        for x in 0..=(size[0] as u32) {
            for y in 0..=(size[1] as u32) {
                let near = lamps.iter().map(|(l, _)| {
                    let d = [l.position[0] - f64::from(x), l.position[1] - f64::from(y)];
                    (d[0] * d[0] + d[1] * d[1]).sqrt()
                });
                let near = near.fold(f64::MAX, f64::min);
                assert!(near < 5.0, "{size:?} {x} {y} {near}");
            }
        }
    }
}

/// Une chaise retirée, ou moins de meubles, ne déplace rien d'autre.
#[test]
fn removing_furniture_moves_nothing_else() {
    let d = piece();
    let list = |d: &Document| {
        let b = build(d, Quality::Final).unwrap();
        assert_eq!(b.conflicts, []);
        let of = |i: &dscol::Instance| {
            let mesh = b.scene.meshes[i.mesh as usize].clone();
            (
                b.objects[&i.object_id].clone(),
                (mesh, i.position, i.rotation_wxyz),
            )
        };
        b.scene.instances.iter().map(of).collect::<BTreeMap<_, _>>()
    };
    let full = list(&document(&d).unwrap());
    let mut less = d.clone();
    less["overrides"] = json!([{ "id": "o", "op": "remove", "target": "maison/e0/p1/chaise0" }]);
    let mut less = document(&less).unwrap();
    confirm_overrides(&mut less).unwrap();
    let mut expected = full.clone();
    expected.remove("maison/e0/p1/chaise0").unwrap();
    assert!(list(&less) == expected);

    let mut sparse = d;
    sparse["layers"][1]["params"]["furniture"] = json!(0.4);
    let sparse = list(&document(&sparse).unwrap());
    assert!(sparse.len() < full.len());
    assert!(sparse.iter().all(|(key, o)| full.get(key) == Some(o)));
}

/// Rien autour d'une maison fermée d'où l'on part. Un mur retiré, ou un départ dehors : le sol
/// continue, sinon le drone tomberait sans fin.
#[test]
fn the_ground_stops_at_the_map_only_when_closed_in() {
    let edge = |d: &Value| {
        let mut d = document(d).unwrap();
        confirm_overrides(&mut d).unwrap();
        let b = build(&d, Quality::Final).unwrap();
        assert_eq!(b.conflicts, []);
        bounds(&b)["sol"][0][0]
    };
    let retouched = |op: &str, target: &str| {
        let mut d = house([4.0, 5.0], json!({}));
        d["overrides"] = json!([{ "id": "o", "op": op, "target": target }]);
        d
    };
    assert_eq!(
        edge(&house([4.0, 4.0], json!({ "rooms": [["living"]] }))),
        0.0
    );
    assert_eq!(edge(&retouched("remove", "maison/e0/cloison")), 0.0);
    for part in ["mur_sud", "p0/sol", "p1/plafond"] {
        let d = retouched("remove", &format!("maison/e0/{part}"));
        assert_eq!(edge(&d), -50.0, "{part}");
    }
    // Une vitre ôtée ouvre aussi la maison.
    let (mut glazed, _, _) = hall(1, json!({ "furniture": 0 }));
    assert_eq!(edge(&glazed), 0.0);
    glazed["overrides"] = json!([{ "id": "o", "op": "remove", "target": "maison/e0/p0/vitre" }]);
    assert_eq!(edge(&glazed), -50.0);
    let mut outside = house([5.0, 5.0], json!({}));
    outside["size_m"] = json!([12, 12]);
    outside["course"]["start"]["xy_m"] = json!([8, 8]);
    assert_eq!(edge(&outside), -50.0);
}

#[test]
fn impossible_houses_are_refused_with_their_place() {
    let params = "layers[1].params";
    let ok = [8.0, 5.0];
    let mut two = house(ok, json!({}));
    two["size_m"] = json!([30, 30]);
    let mut second = two["layers"][1].clone();
    second["id"] = json!("autre");
    second["params"]["xy_m"] = json!([6, 3]);
    two["layers"].as_array_mut().unwrap().push(second);
    let mut bando = two.clone();
    bando["layers"][2] = json!({ "id": "hangar", "gen": "building.bando",
        "params": { "xy_m": [6, 3], "bays": [2, 2] } });
    let mut outside = house(ok, json!({ "xy_m": [0.5, 0] }));
    outside["size_m"] = json!(ok);
    let mut tiny = house([4.0, 4.0], json!({ "rooms": [["living"]] }));
    tiny["size_m"] = json!([3.9, 4]);
    for (d, path, why) in [
        (
            house(ok, json!({ "ceiling_m": 2.1 })),
            format!("{params}.ceiling_m"),
            "2.2",
        ),
        (
            house([4.0, 4.0], json!({})),
            format!("{params}.rooms"),
            "trop petite",
        ),
        (
            house([4.0, 3.9], json!({ "rooms": [["living"]] })),
            "size_m[1]".into(),
            "4",
        ),
        (
            house(ok, json!({ "rooms": [["living"], ["living"]] })),
            format!("{params}.rooms"),
            "niveau",
        ),
        (
            house(ok, json!({ "rooms": [[]] })),
            format!("{params}.rooms[0]"),
            "1",
        ),
        (
            house(ok, json!({ "rooms": [["living", "living", "living"]] })),
            format!("{params}.rooms[0]"),
            "2",
        ),
        (
            house(ok, json!({ "furniture": 1.1 })),
            format!("{params}.furniture"),
            "1",
        ),
        (outside, format!("{params}.xy_m"), "sort de la carte"),
        (tiny, "size_m[0]".into(), "4"),
        (two, "layers[2].params.xy_m".into(), "maison"),
        (bando, "layers[2].params.xy_m".into(), "maison"),
        // Pas encore fait : refusé plutôt qu'ignoré.
        (
            house(ok, json!({ "windows": "open" })),
            String::new(),
            "open",
        ),
        (
            house(ok, json!({ "rooms": [["garage"]] })),
            String::new(),
            "garage",
        ),
    ] {
        let e = document(&d).unwrap_err();
        assert_eq!(
            (e.code, e.path.as_str()),
            (Code::InvalidOp, path.as_str()),
            "{e}"
        );
        assert!(e.message.contains(why), "{e}");
    }
}

const ROOMS: [&str; 8] = [
    "living", "kitchen", "bedroom", "bath", "bedroom", "living", "kitchen", "bath",
];

/// Maison à couloir, de 3 à 8 pièces, dans un sens ou dans l'autre.
fn hall(seed: u32, params: Value) -> (Value, [f64; 2], usize) {
    let count = 3 + (seed % 6) as usize;
    let long = 2.2 * count.div_ceil(2) as f64 + 0.6 + f64::from(seed * 7 % 40) / 10.0;
    let wide = 5.9 + f64::from(seed * 3 % 25) / 10.0;
    let long = long.max(wide);
    let size = if seed % 4 < 2 {
        [long, wide]
    } else {
        [wide, long]
    };
    let corridor = 0.9 + f64::from(seed % 4) / 10.0;
    let mut all = json!({ "rooms": [&ROOMS[..count]], "corridor_m": corridor, "windows": "glass" });
    all.as_object_mut()
        .unwrap()
        .extend(params.as_object().unwrap().clone());
    let mut d = house(size, all);
    d["seed"] = json!(seed);
    (d, size, count)
}

/// Cases de 10 cm où tient le drone à 1,2 m du sol, puis celles jointes à la première.
fn reached(solids: &[(&dscol::Instance, Vec<Block>)], size: [f64; 2]) -> [usize; 2] {
    let [w, h] = size.map(|s| (s / 0.1) as usize);
    let clear = |i: usize, j: usize| {
        gap(solids, [i as f64 * 0.1, j as f64 * 0.1, FLOOR_M + 1.2]) >= DRONE_M
    };
    let mut open: Vec<Vec<bool>> = (0..=w)
        .map(|i| (0..=h).map(|j| clear(i, j)).collect())
        .collect();
    // Côté dehors, l'embrasure d'une fenêtre ne compte pas.
    let inside = |i: usize, j: usize| (3..w - 1).contains(&i) && (3..h - 1).contains(&j);
    let cells = (0..=w).flat_map(|i| (0..=h).map(move |j| (i, j)));
    let all = cells.filter(|&(i, j)| open[i][j] && inside(i, j)).count();
    let first = (0..=w).flat_map(|i| (0..=h).map(move |j| (i, j)));
    let mut todo: Vec<_> = first
        .filter(|&(i, j)| open[i][j] && inside(i, j))
        .take(1)
        .collect();
    let mut seen = 0;
    while let Some((i, j)) = todo.pop() {
        if !std::mem::take(&mut open[i][j]) {
            continue;
        }
        assert!(
            (1..w).contains(&i) && (1..h).contains(&j),
            "fuite en {i}, {j}"
        );
        seen += usize::from(inside(i, j));
        todo.extend([(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)]);
    }
    [seen, all]
}

/// Pièces toutes reliées, une boucle, meubles séparés et hors des portes, volume fermé.
#[test]
fn houses_with_a_corridor_are_sound() {
    let mut kinds = BTreeMap::<String, u32>::new();
    for seed in 0..200 {
        let (d, size, count) = hall(seed, json!({}));
        let b = made(&d);
        let all = bounds(&b);
        let part = |key: &str| key.rsplit('/').next().unwrap().to_owned();
        let structure = |k: &str| {
            let p = part(k);
            ["sol", "plafond", "vitre"].contains(&p.as_str())
                || ["mur_", "cloison", "plafonnier"]
                    .iter()
                    .any(|s| p.starts_with(s))
        };
        let pieces: Vec<_> = all.iter().filter(|(k, _)| !structure(k)).collect();
        for (n, (key, one)) in pieces.iter().enumerate() {
            *kinds.entry(part(key)).or_default() += 1;
            let walls = all
                .iter()
                .filter(|(k, _)| k.contains("mur_") || k.contains("cloison"));
            for (other, there) in pieces[n + 1..].iter().copied().chain(walls) {
                assert!(!overlap(one, there), "{seed} : {key} dans {other}");
            }
        }
        // Rien de haut devant une fenêtre.
        for (key, pane) in all.iter().filter(|(k, _)| k.ends_with("/vitre")) {
            let thin = |a: usize| pane[1][a] - pane[0][a] < 0.1;
            // La vitre entre de 5 cm dans le mur de chaque côté.
            let more = |a: usize| if thin(a) { 0.3 } else { -0.05 };
            let front = [0, 1, 2].map(|a| [pane[0][a] - more(a), pane[1][a] + more(a)]);
            let mut front = [front.map(|f| f[0]), front.map(|f| f[1])];
            // Un dossier de chaise peut dépasser l'appui de quelques centimètres.
            front[0][2] = FLOOR_M + 1.0;
            for (other, there) in &pieces {
                assert!(!overlap(&front, there), "{seed} : {other} devant {key}");
            }
        }
        // Chaque porte est relevée dans sa cloison : le vide entre les deux premiers pavés.
        let doors: Vec<_> = blocks(&b, |k| k.contains("cloison"))
            .into_iter()
            .filter(|(_, boxes)| boxes.len() == 3)
            .collect();
        assert_eq!(
            doors.len(),
            count + 1,
            "{seed} : une porte par pièce et une de plus"
        );
        for (wall, boxes) in &doors {
            assert!((boxes[1][0][0] - boxes[0][1][0] - 0.83).abs() < 1e-6);
            let [x, y, z] = wall.position;
            let half = if wall.rotation_wxyz[3] == 0.0 {
                [0.4, 1.0]
            } else {
                [1.0, 0.4]
            };
            let free = [
                [x - half[0], y - half[1], z],
                [x + half[0], y + half[1], z + 2.0],
            ];
            for (key, one) in &pieces {
                assert!(!overlap(one, &free), "{seed} : {key} devant une porte");
            }
        }
        // Les meubles ne coupent rien ; et la première pièce garde un accès, porte close.
        let mut solids = blocks(&b, |k| k.starts_with("maison/"));
        let [seen, open] = reached(&solids, size);
        assert_eq!(seen, open, "{seed} : endroit inaccessible");
        let shut = solids
            .iter_mut()
            .find(|(i, _)| b.objects[&i.object_id] == "maison/e0/p0/cloison");
        shut.unwrap().1.push([[-0.5, -0.03, 0.0], [0.5, 0.03, 2.1]]);
        let [seen, open] = reached(&solids, size);
        assert_eq!(seen, open, "{seed} : pas de boucle");

        // Dans le milieu des murs, tout est plein, vitres comprises.
        let shell = blocks(&b, |k| {
            ["mur_", "/sol", "/plafond", "/vitre"]
                .iter()
                .any(|s| k.contains(s))
        });
        let (low, high) = (
            [0.125, 0.125, 0.05],
            [size[0] - 0.125, size[1] - 0.125, 2.65],
        );
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [low[axis], high[axis]] {
                for i in 0..=30 {
                    for j in 0..=12 {
                        let mut p = [side; 3];
                        p[u] = low[u] + (high[u] - low[u]) * f64::from(i) / 30.0;
                        p[v] = low[v] + (high[v] - low[v]) * f64::from(j) / 12.0;
                        assert!(gap(&shell, p) < 1e-6, "{seed} : trou en {p:?}");
                    }
                }
            }
        }
        let panes = all.keys().filter(|k| k.ends_with("/vitre")).count();
        assert_eq!(panes, count, "{seed}");
    }
    for kind in [
        "table", "chaise0", "etagere", "lit", "canape", "armoire", "plan", "tabouret",
    ] {
        let n = kinds.get(kind).copied().unwrap_or(0);
        assert!(n > 40, "{kind} : {n} en 200 maisons");
    }
}

/// Les cloisons vont d'un mur à l'autre : on ne passe que par les portes. Les meubles tournent le
/// dos à un mur.
#[test]
fn partitions_leave_no_gap_and_furniture_faces_the_room() {
    let mut backs = 0;
    for seed in 0..60 {
        let (d, size, _) = hall(seed, json!({}));
        let b = made(&d);
        let long = usize::from(size[1] > size[0]);
        let partitions = blocks(&b, |k| k.contains("cloison"));
        let doors: Vec<_> = partitions.iter().filter(|(_, l)| l.len() == 3).collect();
        for (wall, _) in &partitions {
            // Le long de cette cloison : celles du couloir, ou celle entre deux pièces.
            let key = &b.objects[&wall.object_id];
            let hall_side = key.ends_with("/cloison");
            let (axis, at) = if hall_side {
                (long, 1 - long)
            } else {
                (1 - long, long)
            };
            let line = wall.position[at];
            let (mut low, mut high) = (0.2, size[axis] - 0.2);
            if !hall_side {
                // Du mur extérieur jusqu'au couloir, du côté de cette cloison.
                let middle = size[axis] / 2.0;
                if wall.position[axis] < middle {
                    high = middle - 0.7;
                } else {
                    low = middle + 0.7;
                }
            }
            let steps = ((high - low) / 0.05) as u32;
            for k in 0..=steps {
                let along = low + 0.05 * f64::from(k);
                for z in [1.2, 2.3] {
                    let mut p = [line, line, FLOOR_M + z];
                    p[axis] = along;
                    let in_door = doors.iter().any(|(d, _)| {
                        (d.position[at] - line).abs() < 1e-6
                            && (d.position[axis] - along).abs() < 0.415 + 1e-6
                    });
                    if z < 2.0 && in_door {
                        continue;
                    }
                    assert!(gap(&partitions, p) < 1e-6, "{seed} : {key} ouvert en {p:?}");
                }
            }
        }

        let walls = blocks(&b, |k| k.contains("/mur_") || k.contains("cloison"));
        for (name, depth) in [
            ("lit", 2.0),
            ("canape", 0.9),
            ("armoire", 0.6),
            ("plan", 0.6),
        ] {
            for (one, _) in blocks(&b, |k| k.ends_with(&format!("/{name}"))) {
                let [w, _, _, z] = one.rotation_wxyz;
                let (s, c) = (2.0 * w * z, w * w - z * z);
                let back = depth / 2.0 + 0.05;
                let [x, y, floor] = one.position;
                let behind = [x + s * back, y - c * back, floor + 0.6];
                assert!(gap(&walls, behind) < 1e-6, "{seed} : {name} dos à la pièce");
                backs += 1;
            }
        }
    }
    assert!(backs > 100, "{backs}");
}

/// On voit dehors : le mur est percé devant chaque vitre, et nulle part ailleurs.
#[test]
fn a_pane_fills_a_real_hole() {
    let (d, size, _) = hall(1, json!({ "furniture": 0 }));
    let b = made(&d);
    let walls = blocks(&b, |k| k.contains("/mur_"));
    for (pane, _) in blocks(&b, |k| k.ends_with("/vitre")) {
        let [x, y, z] = pane.position;
        assert!(
            gap(&walls, [x, y, z + 0.65]) > 0.5,
            "mur plein derrière la vitre"
        );
    }
    let mut plain = d.clone();
    plain["layers"][1]["params"]["windows"] = json!("none");
    let plain = made(&plain);
    assert!(plain.objects.values().all(|k| !k.ends_with("/vitre")));
    let walls = blocks(&plain, |k| k.contains("/mur_"));
    assert!(walls.iter().all(|(_, boxes)| boxes.len() == 1), "{size:?}");
}

/// Un cadre fin tient dans une porte, sans changer le passage compté.
#[test]
fn a_thin_gate_keeps_its_opening() {
    let with = |bar: Value| {
        let mut d = house([8.0, 5.0], json!({}));
        let mut gate = json!({ "id": "p", "kind": "gate", "xy_m": [2, 2], "center_height_m": 1.2,
            "width_m": 0.6, "opening_height_m": 0.6, "yaw_deg": 0 });
        if bar != Value::Null {
            gate["bar_m"] = bar;
        }
        d["course"]["elements"] = json!([gate]);
        d["course"]["passes"] = json!([{ "use": "p" }]);
        d
    };
    let made = |bar| made(&with(bar));
    let (thick, thin) = (made(json!(null)), made(json!(0.02)));
    assert_eq!(thick.course.gates, thin.course.gates);
    let frame = |b: &Build| bounds(b)["course/p"];
    let near =
        |a: Block, b: Block| (0..6).all(|k| (a[k / 3][k % 3] - b[k / 3][k % 3]).abs() < 1e-6);
    let around = |b: f64| {
        [
            [2.0 - b / 2.0, 1.7 - b, 1.0 - b],
            [2.0 + b / 2.0, 2.3 + b, 1.6 + b],
        ]
    };
    assert!(near(frame(&thick), around(0.1)), "{:?}", frame(&thick));
    assert!(near(frame(&thin), around(0.02)), "{:?}", frame(&thin));
    for bar in [0.019, 0.21] {
        let e = document(&with(json!(bar))).unwrap_err();
        assert_eq!(e.path, "course.elements[0].bar_m", "{e}");
    }
    let mut flag = with(json!(0.05));
    flag["course"]["elements"][0]["kind"] = json!("flag");
    flag["course"]["elements"][0]["side"] = json!("left");
    let e = document(&flag).unwrap_err();
    assert_eq!(e.path, "course.elements[0].bar_m", "{e}");
}

#[test]
fn removing_one_piece_of_a_corridor_house_moves_nothing_else() {
    let (d, _, _) = hall(5, json!({}));
    let full = made(&d);
    let full = bounds(&full);
    let mut sparse = d;
    sparse["layers"][1]["params"]["furniture"] = json!(0.5);
    let sparse = made(&sparse);
    let sparse = bounds(&sparse);
    assert!(sparse.len() < full.len());
    assert!(
        sparse
            .iter()
            .all(|(k, o)| k == &"sol" || full.get(k) == Some(o))
    );
}

#[test]
fn impossible_corridors_are_refused_with_their_place() {
    let rooms = |n: usize| json!([&ROOMS[..n]]);
    for (size, params, path, why) in [
        (
            [11.0, 8.0],
            json!({ "rooms": rooms(5), "corridor_m": 0.8 }),
            "corridor_m",
            "0.9",
        ),
        (
            [11.0, 8.0],
            json!({ "rooms": rooms(2), "corridor_m": 1.0 }),
            "rooms[0]",
            "3",
        ),
        (
            [11.0, 8.0],
            json!({ "rooms": rooms(5) }),
            "rooms[0]",
            "corridor_m",
        ),
        (
            [11.0, 5.0],
            json!({ "rooms": rooms(5), "corridor_m": 1.0 }),
            "rooms",
            "trop petite",
        ),
        (
            [8.0, 8.0],
            json!({ "rooms": rooms(8), "corridor_m": 1.0 }),
            "rooms",
            "trop petite",
        ),
    ] {
        let e = document(&house(size, params)).unwrap_err().to_string();
        assert!(
            e.contains(&format!("layers[1].params.{path}")) && e.contains(why),
            "{e}"
        );
    }
}
