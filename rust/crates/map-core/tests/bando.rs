use map_core::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Terrain, puis d'autres couches ; un portique posé en (100, 30).
fn map(terrain: Value, others: &[Value]) -> Value {
    let mut layers = vec![terrain];
    layers.extend_from_slice(others);
    json!({ "schema_version": 1, "id": "b", "name": "Bando", "seed": 7, "engine": ENGINE,
        "size_m": [130, 90], "profile": "standard", "layers": layers,
        "course": { "laps": 1, "target_lap_s": 20, "v_max_mps": 15,
            "start": { "xy_m": [10, 10], "yaw_deg": 0 },
            "elements": [{ "id": "g", "kind": "gate", "xy_m": [100, 30], "center_height_m": 0.762,
                "width_m": 1.524, "opening_height_m": 1.524, "yaw_deg": 35 }],
            "passes": [{ "use": "g" }], "finish": 0 } })
}

fn flat() -> Value {
    json!({ "id": "sol", "gen": "terrain.flat" })
}

fn hills() -> Value {
    json!({ "id": "sol", "gen": "terrain.noise", "params": { "height_m": 5, "amp_m": 4, "scale_m": 40 } })
}

fn hangar(params: Value) -> Value {
    let mut all = json!({ "xy_m": [40, 30], "yaw_deg": 20, "bays": [4, 3], "floors": 2 });
    all.as_object_mut()
        .unwrap()
        .extend(params.as_object().unwrap().clone());
    json!({ "id": "hangar", "gen": "building.bando", "params": all })
}

fn document(d: &Value) -> Result<Document, MapError> {
    Document::from_json(&d.to_string())
}

fn made(d: &Value) -> Build {
    build(&document(d).unwrap(), Quality::Final).unwrap()
}

type Triangle = [[f64; 3]; 3];

/// Triangles posés, par clé d'objet.
fn triangles(b: &Build) -> BTreeMap<&str, Vec<Triangle>> {
    let mut all = BTreeMap::new();
    for i in &b.scene.instances {
        let mesh = &b.scene.meshes[i.mesh as usize];
        let [w, x, y, z] = i.rotation_wxyz;
        let world = |v: u32| {
            let v = mesh.vertices[v as usize].map(f64::from);
            let t = [
                y * v[2] - z * v[1],
                z * v[0] - x * v[2],
                x * v[1] - y * v[0],
            ]
            .map(|c| 2.0 * c);
            let u = [
                y * t[2] - z * t[1],
                z * t[0] - x * t[2],
                x * t[1] - y * t[0],
            ];
            [0, 1, 2].map(|k| i.position[k] + v[k] + w * t[k] + u[k])
        };
        let list = mesh.triangles.iter().map(|t| t.map(world)).collect();
        all.insert(b.objects[&i.object_id].as_str(), list);
    }
    all
}

/// Altitude du dessus du sol à la verticale d'un point.
fn ground(b: &Build, x: f64, y: f64) -> f64 {
    let all = triangles(b);
    let soil = all
        .iter()
        .filter(|(k, _)| **k == "sol" || k.starts_with("sol/"));
    let heights = soil.flat_map(|(_, t)| t).filter_map(|[a, b, c]| {
        let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        let u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
        let v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
        let inside = det.abs() > 1e-9 && u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9;
        inside.then(|| u * a[2] + v * b[2] + (1.0 - u - v) * c[2])
    });
    heights.fold(f64::NEG_INFINITY, f64::max)
}

/// Point du bâtiment `hangar`, de son repère vers le monde. Le sol y est à `z`.
fn inside(x: f64, y: f64) -> [f64; 2] {
    let (s, c) = libm::sincos(20f64.to_radians());
    [40.0 + x * c - y * s, 30.0 + x * s + y * c]
}

/// Le segment touche-t-il l'objet ?
fn hit(list: &[Triangle], from: [f64; 3], to: [f64; 3]) -> bool {
    let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    list.iter().any(|&[a, b, c]| {
        let (ab, ac, ray) = (sub(b, a), sub(c, a), sub(to, from));
        let p = cross(ray, ac);
        let det = dot(ab, p);
        let s = sub(from, a);
        let q = cross(s, ab);
        let (u, v, t) = (dot(s, p) / det, dot(ray, q) / det, dot(ac, q) / det);
        det.abs() > 1e-12 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)
    })
}

#[test]
fn hills_are_repeatable_and_bounded() {
    let b = made(&map(hills(), &[]));
    assert_eq!(b, made(&map(hills(), &[])));
    let mut other = map(hills(), &[]);
    other["seed"] = json!(8);
    assert_ne!(b.scene, made(&other).scene);
    let all = triangles(&b);
    let heights: Vec<_> = all
        .iter()
        .filter(|(k, _)| k.starts_with("sol/"))
        .flat_map(|(_, t)| t)
        .flatten()
        .map(|p| p[2])
        .collect();
    let low = heights.iter().copied().fold(f64::MAX, f64::min);
    let high = heights.iter().copied().fold(f64::MIN, f64::max);
    assert!(
        low >= 1.0 && high <= 9.0 && high - low > 3.0,
        "{low} à {high}"
    );
    // Le sol couvre toute la carte et ses abords, d'une tuile à l'autre.
    for k in 0..400 {
        let (x, y) = (
            f64::from(k * 37 % 230) - 49.7,
            f64::from(k * 53 % 190) - 49.6,
        );
        assert!(ground(&b, x, y).is_finite(), "trou en {x}, {y}");
    }
}

#[test]
fn the_ground_is_flat_under_a_building_and_the_start() {
    let b = made(&map(hills(), &[hangar(json!({}))]));
    let [x, y] = inside(12.0, 9.0);
    let floor = ground(&b, x, y);
    for (u, v) in [
        (0.0, 0.0),
        (24.0, 0.0),
        (24.0, 18.0),
        (0.0, 18.0),
        (7.3, 15.1),
    ] {
        let [x, y] = inside(u, v);
        assert!((ground(&b, x, y) - floor).abs() < 1e-6, "{u}, {v}");
    }
    let lowest = triangles(&b)
        .iter()
        .filter(|(k, _)| k.starts_with("hangar/"))
        .flat_map(|(_, t)| t)
        .flatten()
        .map(|p| p[2])
        .fold(f64::MAX, f64::min);
    assert!((lowest - floor).abs() < 1e-6, "{lowest} et {floor}");
    let start = b.course.start.position_m;
    for (dx, dy) in [(0.0, 0.0), (1.9, 0.0), (0.0, -1.9)] {
        assert!((ground(&b, start[0] + dx, start[1] + dy) - start[2]).abs() < 1e-6);
    }
}

/// Les montants descendent jusqu'au sol, même en pente.
#[test]
fn a_gate_on_a_slope_stands_on_the_ground() {
    let b = made(&map(hills(), &[]));
    let gate = &b.course.gates[0];
    let bars = &triangles(&b)["course/g"];
    let (s, c) = libm::sincos(gate.azimuth_deg.to_radians());
    for side in [-1.0, 1.0] {
        let left = side * (gate.width_m / 2.0 + 0.05);
        let (x, y) = (gate.center_m[0] - s * left, gate.center_m[1] + c * left);
        let soil = ground(&b, x, y);
        // Un rayon qui traverse le montant, juste au-dessus du sol.
        let at = |ahead: f64| [x + c * ahead, y + s * ahead, soil + 0.01];
        assert!(
            hit(bars, at(-0.3), at(0.3)),
            "montant flottant, côté {side}"
        );
    }
    let middle = ground(&b, gate.center_m[0], gate.center_m[1]);
    assert!((gate.center_m[2] - middle - 0.762).abs() < 0.002);
}

/// Un étage ou une travée de plus laisse tout le reste en place.
#[test]
fn growing_a_building_keeps_its_objects() {
    let list = |params| {
        let d = document(&map(flat(), &[hangar(params)])).unwrap();
        list_objects(&d)
            .unwrap()
            .into_iter()
            .map(|o| (o.key, o.fingerprint))
            .collect::<BTreeMap<_, _>>()
    };
    let small = list(json!({}));
    for key in [
        "hangar/e0/t0_0/sud",
        "hangar/e1/t3_2/dalle",
        "hangar/e1/p4_3",
        "hangar/e0/t0_0/escalier",
    ] {
        assert!(
            small.contains_key(key) || key.ends_with("dalle") || key.ends_with("sud"),
            "{key} absent"
        );
    }
    let taller = list(json!({ "floors": 3 }));
    for (key, print) in &small {
        assert_eq!(taller.get(key), Some(print), "{key}");
    }
    let wider = list(json!({ "bays": [5, 3] }));
    for (key, print) in &small {
        // L'ancienne façade est devient une cloison.
        if !key.contains("/t3_") {
            assert_eq!(wider.get(key), Some(print), "{key}");
        }
    }
}

/// Murs : plein, percé, absent. Ce qui paraît ouvert l'est assez pour le contrôle standard.
#[test]
fn openings_are_wide_enough_and_full_walls_stop() {
    let walls = |openings: f64| {
        made(&map(
            flat(),
            &[hangar(
                json!({ "openings": openings, "partitions": 0, "yaw_deg": 20 }),
            )],
        ))
    };
    // Du dehors vers le dedans, au milieu de la façade sud de chaque travée, à 1,7 m de haut.
    let ray = |bay: u32, side: f64, z: f64| {
        let x = 6.0 * f64::from(bay) + 3.0 + side;
        let ([a, b], [c, d]) = (inside(x, -1.0), inside(x, 1.0));
        ([a, b, z], [c, d, z])
    };
    let closed = walls(0.0);
    let all = triangles(&closed);
    for bay in 0..4 {
        let (from, to) = ray(bay, 0.0, 1.7);
        assert!(hit(
            &all[format!("hangar/e0/t{bay}_0/sud").as_str()],
            from,
            to
        ));
    }
    let open = walls(1.0);
    let all = triangles(&open);
    let mut pierced = 0;
    for floor in 0..2 {
        for bay in 0..4 {
            let Some(wall) = all.get(format!("hangar/e{floor}/t{bay}_0/sud").as_str()) else {
                continue;
            };
            pierced += 1;
            for side in [-0.75, 0.0, 0.75] {
                for z in [0.95, 1.7, 2.45 - 0.25] {
                    let (from, to) = ray(bay, side, 3.5 * f64::from(floor) + z);
                    assert!(
                        !hit(wall, from, to),
                        "étage {floor}, travée {bay}, {side}, {z}"
                    );
                }
            }
        }
    }
    assert!((1..8).contains(&pierced), "{pierced} murs percés sur 8");
}

#[test]
fn impossible_buildings_are_refused() {
    let second = |xy: [f64; 2]| json!({ "id": "autre", "gen": "building.bando", "params": { "xy_m": xy, "bays": [2, 2], "floors": 1 } });
    document(&map(hills(), &[hangar(json!({})), second([80.0, 60.0])])).unwrap();
    let refused = [
        map(flat(), &[hangar(json!({})), second([50.0, 40.0])]),
        // Trop proches pour deux hauteurs de sol.
        map(
            flat(),
            &[hangar(json!({ "yaw_deg": 0 })), second([66.0, 30.0])],
        ),
        map(flat(), &[hangar(json!({ "bays": [400, 400] }))]),
        map(flat(), &[hangar(json!({ "bay_m": 0.01 }))]),
        map(flat(), &[hangar(json!({ "bays": [12, 12] }))]),
        map(flat(), &[hangar(json!({ "floor": 3 }))]),
        map(flat(), &[flat()]),
        map(hangar(json!({})), &[flat()]),
    ];
    for d in refused {
        assert!(document(&d).is_err(), "{}", d["layers"]);
    }
}

fn line(params: Value) -> Value {
    let mut all = json!({ "points": [[20, 60, 6], [50, 70, 6], [80, 60, 8]], "sag_m": 1.5, "radius_m": 0.01 });
    all.as_object_mut()
        .unwrap()
        .extend(params.as_object().unwrap().clone());
    json!({ "id": "ligne", "gen": "cable.span", "params": all })
}

#[test]
fn a_cable_hangs_between_its_anchors() {
    let b = made(&map(hills(), &[line(json!({}))]));
    let named = |key: &str| {
        let list = b
            .scene
            .capsules
            .iter()
            .filter(|c| b.objects[&c.object_id] == key);
        list.collect::<Vec<_>>()
    };
    let span = named("ligne/c0");
    let (first, last) = (span[0].ends[0], span[span.len() - 1].ends[1]);
    assert!((first[2] - ground(&b, 20.0, 60.0) - 6.0).abs() < 0.002);
    assert!((last[2] - ground(&b, 50.0, 70.0) - 6.0).abs() < 0.002);
    // Au milieu, 1,5 m sous la corde ; ailleurs, jamais à plus de 1 cm de la courbe.
    for k in 0..=100 {
        let t = f64::from(k) / 100.0;
        let x = 20.0 + 30.0 * t;
        let curve = first[2] + (last[2] - first[2]) * t - 6.0 * t * (1.0 - t);
        let s = span.iter().find(|s| s.ends[1][0] >= x - 1e-9).unwrap();
        let u = (x - s.ends[0][0]) / (s.ends[1][0] - s.ends[0][0]);
        let z = s.ends[0][2] + u * (s.ends[1][2] - s.ends[0][2]);
        assert!((z - curve).abs() < 0.01, "{x} : {z} au lieu de {curve}");
    }
    assert_eq!(named("ligne/p1").len(), 1);
    assert!(named("ligne/p1")[0].radius > 0.05);
    let bare = made(&map(hills(), &[line(json!({ "poles": false }))]));
    assert_eq!(
        bare.objects
            .values()
            .filter(|k| k.starts_with("ligne/"))
            .count(),
        2
    );
}

fn retouched(layer: Value, overrides: Value) -> Value {
    let mut d = map(hills(), &[layer]);
    d["overrides"] = overrides;
    d
}

fn confirmed(d: &Value) -> Document {
    let mut d = document(d).unwrap();
    confirm_overrides(&mut d).unwrap();
    d
}

#[test]
fn overrides_apply_and_follow_their_building() {
    let d = retouched(
        hangar(json!({ "openings": 0 })),
        json!([
            { "id": "a", "op": "remove", "target": "hangar/e0/t0_0/sud" },
            { "id": "b", "op": "move", "target": "hangar/e0/t1_0/sud", "offset_m": [0, -1, 0], "yaw_deg": 15 },
            { "id": "c", "op": "replace", "target": "hangar/e0/t2_0/sud", "size_m": [5.6, 0.2, 3],
                "opening": { "width_m": 3, "height_m": 2, "bottom_m": 0.5 } },
            { "id": "d", "op": "add", "target": "hangar/ajouts/bloc", "offset_m": [-3, 2, 0], "size_m": [1, 1, 1] }
        ]),
    );
    let mut d = confirmed(&d);
    let before = build(&d, Quality::Final).unwrap();
    assert_eq!(before.conflicts, []);
    let all = triangles(&before);
    assert!(!all.contains_key("hangar/e0/t0_0/sud"));
    let z = ground(&before, 40.0, 30.0);
    let through = |x: f64, y: f64, h: f64| {
        let ([a, b], [c, d]) = (inside(x, y - 0.4), inside(x, y + 0.4));
        ([a, b, z + h], [c, d, z + h])
    };
    let hits = |key: &str, (from, to)| hit(&all[key], from, to);
    assert!(!hits("hangar/e0/t1_0/sud", through(9.0, 0.0, 1.0)));
    assert!(hits("hangar/e0/t1_0/sud", through(9.0, -1.0, 1.0)));
    assert!(!hits("hangar/e0/t2_0/sud", through(15.0, 0.0, 1.0)));
    assert!(hits("hangar/e0/t2_0/sud", through(15.0, 0.0, 0.3)));
    assert!(hits("hangar/ajouts/bloc", through(-3.0, 1.5, 0.5)));

    // Déplacer le bâtiment entraîne ses retouches, sans conflit.
    if let LayerContent::Bando(p) = &mut d.layers[1].content {
        p.xy_m = [50.0, 35.0];
        p.yaw_deg = 0.0;
    }
    let after = build(&d, Quality::Final).unwrap();
    assert_eq!(after.conflicts, []);
    assert_eq!(after.objects, before.objects);
}

#[test]
fn a_changed_or_missing_target_is_reported_not_guessed() {
    let d = retouched(
        hangar(json!({ "openings": 0 })),
        json!([
            { "id": "a", "op": "remove", "target": "hangar/e0/t0_0/sud" },
            { "id": "b", "op": "remove", "target": "hangar/e1/t0_0/sud" }
        ]),
    );
    let mut d = confirmed(&d);
    if let LayerContent::Bando(p) = &mut d.layers[1].content {
        p.floors = 1;
        p.floor_height_m = 4.0;
    }
    let b = build(&d, Quality::Final).unwrap();
    let ids: Vec<_> = b.conflicts.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert!(
        b.objects.values().any(|k| k == "hangar/e0/t0_0/sud"),
        "retouche appliquée malgré tout"
    );
    // Confirmer la nouvelle base : l'objet absent reste en conflit.
    d.overrides.iter_mut().for_each(|o| o.expect = None);
    assert_eq!(build(&d, Quality::Final).unwrap().conflicts.len(), 2);
    confirm_overrides(&mut d).unwrap();
    assert_eq!(build(&d, Quality::Final).unwrap().conflicts.len(), 1);

    for bad in [
        json!({ "id": "x", "op": "remove", "target": "course/g" }),
        json!({ "id": "x", "op": "remove", "target": "sol/0_0" }),
        json!({ "id": "x", "op": "replace", "target": "hangar/e0/p0_0" }),
        json!({ "id": "x", "op": "remove", "target": "hangar/e0/p0_0", "size_m": [1, 1, 1] }),
        json!({ "id": "x", "op": "add", "target": "hangar/n", "offset_m": [0, 0, 0], "size_m": [1, 1, 1],
            "opening": { "width_m": 2, "height_m": 0.5, "bottom_m": 0 } }),
    ] {
        assert!(
            document(&retouched(hangar(json!({})), json!([bad]))).is_err(),
            "{bad}"
        );
    }
}

/// Une dalle trouée garde son bord : les murs du dessus ne flottent pas, et le trou se vole.
#[test]
fn a_pierced_slab_keeps_its_edges() {
    let b = made(&map(
        flat(),
        &[hangar(json!({ "holes": 1, "openings": 0 }))],
    ));
    let all = triangles(&b);
    for key in ["hangar/e0/t2_1/dalle", "hangar/e0/t0_0/dalle"] {
        let bay = if key.contains("t2_1") {
            [12.0, 6.0]
        } else {
            [0.0, 0.0]
        };
        let slab = &all[key];
        let drop = |x: f64, y: f64| {
            let [x, y] = inside(bay[0] + x, bay[1] + y);
            hit(slab, [x, y, 4.0], [x, y, 3.0])
        };
        for (x, y) in [(3.0, 0.2), (3.0, 5.8), (0.2, 3.0), (5.8, 3.0)] {
            assert!(drop(x, y), "{key} : bord absent en {x}, {y}");
        }
        for (x, y) in [(3.0, 3.0), (3.0, 1.0), (0.6, 3.0), (5.4, 5.4)] {
            assert!(!drop(x, y), "{key} : bouchée en {x}, {y}");
        }
    }
}

/// Fûts, pneus et tuyaux tombés reposent sur un sol plein, sans entrer dans un mur ou un poteau.
#[test]
fn props_stand_on_a_floor_and_touch_no_wall() {
    let params = json!({ "props": 1, "holes": 0.4, "partitions": 0.5, "openings": 0.5, "floors": 3, "yaw_deg": 20 });
    let b = made(&map(flat(), &[hangar(params)]));
    let all = triangles(&b);
    let named = |part: &str| {
        let list = all.iter().filter(|(k, _)| k.contains(part));
        list.map(|(k, t)| (*k, t)).collect::<Vec<_>>()
    };
    let bounds = |t: &[Triangle]| {
        let on = |k: usize| t.iter().flatten().map(move |p| p[k]);
        [0, 1, 2].map(|k| {
            (
                on(k).fold(f64::MAX, f64::min),
                on(k).fold(f64::MIN, f64::max),
            )
        })
    };
    let (mut fallen, mut hung) = (0, 0);
    for part in ["/fut", "/pneu", "/tuyau"] {
        assert!(named(part).len() > 3, "{part} : {}", named(part).len());
        for (key, shape) in named(part) {
            let [x, y, z] = bounds(shape);
            let floor = f64::from(key.as_bytes()["hangar/e".len()] - b'0') * 3.5;
            if part == "/tuyau" && z.0 > floor + 1.0 {
                hung += 1;
                assert!(z.0 > floor + 2.5, "{key} barre une fenêtre");
                continue;
            }
            fallen += u32::from(part == "/tuyau");
            let middle = [(x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0];
            let [px, py] = middle;
            // Les pneus s'empilent : seul le premier touche le sol.
            assert!(z.0 >= floor - 1e-3 && z.0 < floor + 0.5, "{key} à {}", z.0);
            let under = |t: &Vec<Triangle>| hit(t, [px, py, floor + 0.05], [px, py, floor - 0.05]);
            let slabs = named("/dalle");
            let grounded = under(&all["sol"]) || slabs.iter().any(|(_, t)| under(t));
            assert!(grounded, "{key} au-dessus d'un trou");
        }
    }
    assert!(
        fallen > 0 && hung > fallen,
        "{fallen} tombés, {hung} en place"
    );
    // Contour de chaque objet posé contre murs, poteaux et escaliers, à mi-hauteur.
    let solid = |k: &str| {
        ["/p", "/sud", "/nord", "/est", "/ouest", "/escalier"]
            .iter()
            .any(|s| {
                if *s == "/p" {
                    k.rsplit('/').next().unwrap().starts_with('p') && !k.contains("/pneu")
                } else {
                    k.ends_with(s)
                }
            })
    };
    for part in ["/fut", "/pneu"] {
        for (key, shape) in named(part) {
            let [_, _, z] = bounds(shape);
            let height = (z.0 + z.1) / 2.0;
            for [a, b, _] in shape {
                let (from, to) = ([a[0], a[1], height], [b[0], b[1], height]);
                for (other, t) in all.iter().filter(|(k, _)| solid(k)) {
                    assert!(!hit(t, from, to), "{key} entre dans {other}");
                }
            }
        }
    }
    let bare = made(&map(flat(), &[hangar(json!({ "props": 0 }))]));
    assert!(
        !bare
            .objects
            .values()
            .any(|k| k.contains("/fut") || k.contains("/pneu") || k.contains("/tuyau"))
    );
}

/// Bâtiment de 14 × 9 travées et six étages, tourné : aussi serré que dans une grande carte.
fn tower(k: usize, step: f64) -> Value {
    let params = json!({
        "xy_m": [step * 2.0 / 3.0 + step * (k % 2) as f64, step * 2.0 / 3.0 + step * (k / 2) as f64],
        "bays": [14, 9], "floors": 6, "yaw_deg": 37.0,
    });
    json!({"id": format!("b{k}"), "gen": "building.bando", "params": params})
}

/// Le contrôle de finesse regarde autour de chaque point : un seul bâtiment suffit à l'éprouver.
#[test]
fn a_dense_turned_building_on_hills_is_accepted() {
    let mut d = map(hills(), &[tower(0, 150.0)]);
    d["size_m"] = json!([300.0, 300.0]);
    made(&d);
}

/// Un kilomètre de relief et quatre bâtiments : la taille totale est permise.
#[test]
#[ignore = "long"]
fn a_wide_ordinary_map_is_accepted() {
    let mut d = map(hills(), &[0, 1, 2, 3].map(|k| tower(k, 300.0)));
    d["size_m"] = json!([1000.0, 1000.0]);
    made(&d);
}

/// Un seul bâtiment immense, 50 000 objets : le nombre est permis.
#[test]
#[ignore = "long"]
fn a_huge_ordinary_building_is_accepted() {
    let params = json!({"xy_m": [20.0, 20.0], "bays": [30, 30], "bay_m": 6.0, "floors": 10});
    let mut d = map(
        flat(),
        &[json!({"id": "b", "gen": "building.bando", "params": params})],
    );
    d["size_m"] = json!([300.0, 300.0]);
    assert!(made(&d).objects.len() > 45_000);
}

/// Temps processeur de ce fil, en secondes : une machine chargée ne l'allonge presque pas.
fn cpu_s() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    let nanoseconds = stat.split_whitespace().next().unwrap();
    nanoseconds.parse::<f64>().unwrap() * 1e-9
}

/// Chaque champ est dans ses bornes, mais le tout ne tiendrait pas : refus rapide.
#[test]
fn a_huge_document_is_refused_quickly() {
    let building = |k: usize| {
        let at = [5.0 + 130.0 * (k % 7) as f64, 5.0 + 130.0 * (k / 7) as f64];
        let params = json!({"xy_m": at, "bays": [30, 30], "bay_m": 4.0, "floors": 10});
        json!({"id": format!("b{k}"), "gen": "building.bando", "params": params})
    };
    let mut d = map(flat(), &(0..49).map(building).collect::<Vec<_>>());
    d["size_m"] = json!([1000.0, 1000.0]);
    let d = document(&d).unwrap();
    let start = cpu_s();
    for e in [
        build(&d, Quality::Final).err().unwrap(),
        list_objects(&d).err().unwrap(),
    ] {
        assert_eq!(e.code, Code::LimitExceeded, "{e}");
    }
    let cpu = cpu_s() - start;
    println!("refus : processeur {cpu:.2} s");
    assert!(cpu < 4.0, "{cpu} s");
}

#[test]
fn a_start_between_two_heights_is_refused() {
    let near = |id: &str, x: f64| {
        let params = json!({"xy_m": [x, 30.0], "bays": [3, 3], "bay_m": 6.0});
        json!({"id": id, "gen": "building.bando", "params": params})
    };
    let steep =
        json!({"id": "sol", "gen": "terrain.noise", "params": {"amp_m": 6.0, "scale_m": 40.0}});
    let mut d = map(steep, &[near("a", 25.0), near("b", 50.0)]);
    d["size_m"] = json!([100.0, 100.0]);
    d["course"]["start"]["xy_m"] = json!([46.5, 39.0]);
    let e = build(&document(&d).unwrap(), Quality::Final).err().unwrap();
    assert!(e.path.contains("course.start"), "{e}");
    // Sur un sol plat, la même place convient.
    d["layers"][0] = flat();
    made(&d);
}

#[test]
fn a_buried_cable_and_a_repeated_field_are_refused() {
    let points = json!([[10.0, 10.0, 2.0], [40.0, 10.0, 2.0]]);
    let d = map(flat(), &[line(json!({"points": points, "sag_m": 5.0}))]);
    let e = build(&document(&d).unwrap(), Quality::Final).err().unwrap();
    assert!(e.path.contains("sag_m"), "{e}");

    let text = map(flat(), &[hangar(json!({"floors": 2}))]).to_string();
    let twice = text.replace("\"floors\":2", "\"floors\":2,\"floors\":5");
    assert_ne!(text, twice);
    assert!(Document::from_json(&twice).is_err());
}

/// Une colline entre deux ancrages, câble tendu ou presque : l'endroit et la profondeur sont dits.
#[test]
fn a_cable_through_a_hill_is_refused() {
    let hills =
        json!({ "id": "sol", "gen": "terrain.noise", "params": { "amp_m": 8, "scale_m": 40 } });
    let (mut refused, mut accepted) = (0, 0);
    let b = made(&map(hills.clone(), &[]));
    for k in 0..12 {
        let y = 5.0 + f64::from(k) * 7.0;
        let sag = [0.0, 0.1][k as usize % 2];
        let line = |points: Value| line(json!({ "points": points, "sag_m": sag, "poles": false }));
        let far = json!([[2.0, y, 3.0], [118.0, y, 3.0]]);
        let ends = [2.0, 118.0].map(|x| ground(&b, x, y) + 3.0);
        // Tous les mètres, par le maillage affiché.
        let depth = (0..=116).map(|i| {
            let t = f64::from(i) / 116.0;
            let z = ends[0] + (ends[1] - ends[0]) * t - 4.0 * sag * t * (1.0 - t);
            ground(&b, 2.0 + 116.0 * t, y) - z
        });
        let depth = depth.fold(f64::MIN, f64::max);
        match build(
            &document(&map(hills.clone(), &[line(far)])).unwrap(),
            Quality::Final,
        ) {
            Ok(_) => {
                accepted += 1;
                assert!(depth < 0.15, "{y} : {depth} m sous le sol");
            }
            Err(e) => {
                refused += 1;
                assert!(depth > -0.02, "{y} : refusé à tort, {depth}");
                let field = if sag > 0.0 { "sag_m" } else { "points" };
                assert!(
                    e.path.ends_with(field) && e.message.contains("m sous le sol, en"),
                    "{e}"
                );
            }
        }
    }
    assert!(
        refused > 3 && accepted > 0,
        "{refused} refusés, {accepted} acceptés"
    );
}

/// Sinon une retouche faite pour l'objet d'origine agirait sur la pièce ajoutée.
#[test]
fn an_addition_cannot_take_the_name_of_a_removed_object() {
    let target = "hangar/e0/p0_0";
    let d = retouched(
        hangar(json!({})),
        json!([
            {"id": "a", "op": "remove", "target": target},
            {"id": "b", "op": "add", "target": target, "offset_m": [1.0, 1.0, 0.0], "size_m": [1.0, 0.2, 1.0]},
        ]),
    );
    let made = build(&confirmed(&d), Quality::Final).unwrap();
    assert_eq!(made.conflicts.len(), 1);
    assert_eq!(made.conflicts[0].id, "b");
}

/// Vol libre déclaré : aucun passage. Sans déclaration, une carte peut rester sans passage.
#[test]
fn free_flight_has_no_pass() {
    let with = |laps: u32, passes: Value| {
        let mut d = map(flat(), &[]);
        d["course"]["laps"] = laps.into();
        d["course"]["elements"] =
            json!([{ "id": "g", "kind": "waypoint", "xy_m": [5, 5], "center_height_m": 2 }]);
        d["course"]["passes"] = passes;
        document(&d)
    };
    let free = build(&with(0, json!([])).unwrap(), Quality::Final).unwrap();
    assert!(free.course.is_free_flight());
    let draft = build(&with(3, json!([])).unwrap(), Quality::Final).unwrap();
    assert!(!draft.course.is_free_flight());
    let e = with(0, json!([{ "use": "g" }])).unwrap_err();
    assert!(e.to_string().contains("course.laps"), "{e}");
}

/// Un câble compte autant d'objets que de segments : inutile de tous les calculer pour refuser.
#[test]
fn too_many_cable_segments_are_refused_at_the_layer_in_excess() {
    let cable = |k: usize| {
        let y = 5.0 + 10.0 * k as f64;
        let points: Vec<_> = (0..100)
            .map(|i| json!([3.0 + 9.9 * f64::from(i), y, 100.0]))
            .collect();
        let params = json!({"points": points, "sag_m": 20.0, "poles": false});
        json!({"id": format!("c{k}"), "gen": "cable.span", "params": params})
    };
    let mut d = map(flat(), &(0..99).map(cable).collect::<Vec<_>>());
    d["size_m"] = json!([1000.0, 1000.0]);
    let e = build(&document(&d).unwrap(), Quality::Final).unwrap_err();
    // 99 portées de 64 segments par couche.
    let expected = (Code::LimitExceeded, "layers[16]");
    assert_eq!((e.code, e.path.as_str()), expected, "{e}");
    d["layers"][1]["params"]["sag_m"] = json!(20.5);
    let e = document(&d).unwrap_err();
    assert_eq!(e.path, "layers[1].params.sag_m");
}

/// Sans les options, le document s'écrit comme avant : les paquets publiés gardent leur empreinte.
#[test]
fn unused_options_stay_out_of_the_document() {
    let text = serde_json::to_string(&document(&map(flat(), &[hangar(json!({}))])).unwrap());
    let text = text.unwrap();
    for option in [
        "windows",
        "shafts",
        "floor_heights_m",
        "collapses",
        "broken",
    ] {
        assert!(!text.contains(option), "{option}");
    }
}

/// Largeur du trou d'un mur de façade, à 1,7 m de son pied ; `None` s'il est plein ou percé d'une porte.
fn window_width(b: &Build, key: &str) -> Option<f64> {
    let o = b.objects.values().any(|k| k == key);
    assert!(o, "{key} absent");
    let i = b
        .scene
        .instances
        .iter()
        .find(|i| b.objects.get(&i.object_id).is_some_and(|k| k == key))?;
    let v = &b.scene.meshes[i.mesh as usize].vertices;
    // L'allège d'une fenêtre : le bloc le plus bas qui n'atteint aucun bout du mur.
    let edge = v.iter().map(|v| f64::from(v[0])).fold(0.0, f64::max);
    let xs = v
        .iter()
        .map(|v| f64::from(v[0]))
        .filter(|x| *x > 1e-3 && *x < edge - 1e-3);
    let half = xs.fold(f64::INFINITY, f64::min);
    let sill = v
        .iter()
        .any(|v| v[2] > 1e-3 && f64::from(v[2]) < 1.0 && f64::from(v[0]).abs() < half + 1e-3);
    (half.is_finite() && sill).then_some(2.0 * half)
}

/// Les tailles demandées, et elles seules, à peu près dans les parts demandées.
#[test]
fn windows_follow_their_shares() {
    let sizes = json!([
        { "width_m": 1.8, "height_m": 1.5, "bottom_m": 0.8, "share": 3 },
        { "width_m": 1.25, "height_m": 1.25, "bottom_m": 0.9, "share": 1 }
    ]);
    let params = json!({ "xy_m": [5, 5], "yaw_deg": 0, "bays": [14, 10], "floors": 4, "openings": 1, "partitions": 0, "props": 0, "holes": 0, "windows": sizes });
    let mut d = map(flat(), &[hangar(params)]);
    // Loin du bâtiment, qui couvre 84 × 60 m.
    d["course"]["start"]["xy_m"] = json!([110, 70]);
    let b = made(&d);
    let mut seen = [0, 0];
    for key in b
        .objects
        .values()
        .filter(|k| k.ends_with("/sud") || k.ends_with("/nord"))
    {
        match window_width(&b, key) {
            Some(w) if (w - 1.8).abs() < 1e-3 => seen[0] += 1,
            Some(w) if (w - 1.25).abs() < 1e-3 => seen[1] += 1,
            Some(w) => panic!("{key} : {w} m"),
            None => {}
        }
    }
    let share = f64::from(seen[1]) / f64::from(seen[0] + seen[1]);
    assert!(seen[0] + seen[1] > 30, "{seen:?}");
    assert!((0.1..0.4).contains(&share), "{seen:?}");
}

/// Un puits se traverse de haut en bas ; la dalle qui n'en fait pas partie arrête.
#[test]
fn a_shaft_goes_through_its_slabs_only() {
    let params = json!({ "floors": 4, "holes": 0, "props": 0, "stairs": null,
        "shafts": [{ "bay": [1, 1], "slabs": [1, 3] }] });
    let b = made(&map(flat(), &[hangar(params)]));
    let all = triangles(&b);
    let [x, y] = inside(9.0, 9.0);
    for (floor, open) in [(0, false), (1, true), (2, true), (3, true)] {
        let slab = &all[format!("hangar/e{floor}/t1_1/dalle").as_str()];
        assert_eq!(
            !hit(slab, [x, y, 20.0], [x, y, -1.0]),
            open,
            "dalle {floor}"
        );
    }
    let beside = &all["hangar/e2/t2_1/dalle"];
    let [x, y] = inside(15.0, 9.0);
    assert!(hit(beside, [x, y, 20.0], [x, y, -1.0]));
}

/// Chaque étage commence où finit celui du dessous, et un étage de plus ne déplace rien.
#[test]
fn floors_of_different_heights_stack_up() {
    let with = |heights: Value| {
        let floors = heights.as_array().unwrap().len();
        made(&map(
            flat(),
            &[hangar(
                json!({ "floors": floors, "floor_heights_m": heights }),
            )],
        ))
    };
    let b = with(json!([6.75, 3.5, 4.2]));
    let all = triangles(&b);
    let span = |key: &str| {
        let z = all[key].iter().flatten().map(|v| v[2]);
        [
            z.clone().fold(f64::INFINITY, f64::min),
            z.fold(f64::NEG_INFINITY, f64::max),
        ]
    };
    for (floor, [low, high]) in [[0.0, 6.75], [6.75, 10.25], [10.25, 14.45]]
        .iter()
        .enumerate()
    {
        let [a, b] = span(&format!("hangar/e{floor}/p0_0"));
        assert!(
            (a - low).abs() < 1e-3 && (b - high).abs() < 1e-3,
            "étage {floor} : {a} à {b}"
        );
        let [a, b] = span(&format!("hangar/e{floor}/t2_1/dalle"));
        assert!(
            (a - high + 0.25).abs() < 1e-3 && (b - high).abs() < 1e-3,
            "dalle {floor}"
        );
    }
    let taller = with(json!([6.75, 3.5, 4.2, 3.0]));
    let above = triangles(&taller);
    for (key, mesh) in &all {
        assert_eq!(above.get(key), Some(mesh), "{key}");
    }
}

#[test]
fn impossible_options_are_refused_at_their_place() {
    let window = |w: f64, h: f64, bottom: f64, share: f64| json!({ "windows": [{ "width_m": w, "height_m": h, "bottom_m": bottom, "share": share }] });
    let cases = [
        (window(5.6, 1.5, 0.8, 1.0), "windows[0].width_m"),
        (window(0.5, 1.5, 0.8, 1.0), "windows[0].width_m"),
        // 3,5 m d'étage moins 25 cm de dalle : pas de place pour un linteau.
        (window(1.5, 2.4, 0.9, 1.0), "windows[0].height_m"),
        (window(1.5, 1.5, 0.8, 0.0), "windows[0].share"),
        // Trop haut pour toute fenêtre : c'est le bord bas qui est en cause.
        (window(1.5, 1.5, 6.0, 1.0), "windows[0].bottom_m"),
        (
            json!({ "shafts": [{ "bay": [4, 0], "slabs": [0, 1] }] }),
            "shafts[0].bay",
        ),
        (
            json!({ "shafts": [{ "bay": [0, 0], "slabs": [1, 0] }] }),
            "shafts[0].slabs",
        ),
        (
            json!({ "shafts": [{ "bay": [0, 0], "slabs": [0, 2] }] }),
            "shafts[0].slabs",
        ),
        (json!({ "floor_heights_m": [3.5] }), "floor_heights_m"),
        (
            json!({ "collapses": [{ "corner": "south_west", "bays": [5, 1], "floor": 1 }] }),
            "collapses[0].bays",
        ),
        (
            json!({ "collapses": [{ "corner": "south_west", "bays": [0, 1], "floor": 1 }] }),
            "collapses[0].bays",
        ),
        (
            json!({ "collapses": [{ "corner": "south_west", "bays": [1, 1], "floor": 2 }] }),
            "collapses[0].floor",
        ),
        (json!({ "broken": 1.5 }), "broken"),
        (
            json!({ "floor_heights_m": [3.5, 2.0] }),
            "floor_heights_m[1]",
        ),
    ];
    for (params, place) in cases {
        let e = document(&map(flat(), &[hangar(params)])).unwrap_err();
        assert!(
            e.to_string().contains(&format!("layers[1].params.{place}")),
            "{place} : {e}"
        );
    }
}

/// Rien ne flotte dans un puits, à aucun de ses étages.
#[test]
fn nothing_stands_over_a_shaft() {
    let params = json!({ "floors": 4, "holes": 0, "props": 1, "stairs": null,
        "shafts": [{ "bay": [1, 1], "slabs": [0, 2] }] });
    let b = made(&map(flat(), &[hangar(params)]));
    let props = |bay: &str| {
        let on = |k: &&String| {
            ["fut", "pneu", "tuyau"]
                .iter()
                .any(|p| k.contains(&format!("{bay}/{p}")))
        };
        b.objects.values().filter(on).count()
    };
    assert!(props("e0/t1_1") > 0, "le sol du puits porte des objets");
    for floor in 1..4 {
        assert_eq!(props(&format!("e{floor}/t1_1")), 0, "étage {floor}");
        assert!(
            props(&format!("e{floor}/t2_1")) > 0,
            "étage {floor}, à côté"
        );
    }
}

/// Escaliers et objets suivent la hauteur choisie pour leur étage.
#[test]
fn stairs_and_props_follow_the_chosen_heights() {
    let heights = [5.0, 3.2, 4.4];
    let params = json!({ "floors": 3, "holes": 0, "props": 1, "floor_heights_m": heights });
    let b = made(&map(flat(), &[hangar(params)]));
    let all = triangles(&b);
    let mut foot = 0.0;
    for (floor, height) in heights.into_iter().enumerate() {
        let near = |got: f64, wanted: f64, what: &str| {
            assert!(
                (got - wanted).abs() < 2e-3,
                "{what}, étage {floor} : {got} au lieu de {wanted}"
            );
        };
        let span = |key: String| {
            let z = all[key.as_str()].iter().flatten().map(|v| v[2]);
            [
                z.clone().fold(f64::MAX, f64::min),
                z.fold(f64::MIN, f64::max),
            ]
        };
        let [low, high] = span(format!("hangar/e{floor}/t0_0/escalier"));
        near(low, foot, "pied de l'escalier");
        near(high, foot + height, "haut de l'escalier");
        near(span(format!("hangar/e{floor}/t2_1/fut0"))[0], foot, "fût");
        // La conduite pend 5 cm sous la dalle.
        let line = format!("hangar/e{floor}/conduite");
        let mut hung = all.keys().filter(|k| k.starts_with(&line)).peekable();
        assert!(hung.peek().is_some(), "aucune conduite à l'étage {floor}");
        for key in hung {
            near(span((*key).into())[1], foot + height - 0.25 - 0.05, key);
        }
        foot += height;
    }
}

/// Angle nord-est effondré : [travée, premier étage perdu].
const FALLEN: [([u32; 2], u32); 4] = [([3, 2], 1), ([2, 2], 2), ([3, 1], 2), ([2, 1], 2)];

fn ruin(collapses: Value) -> Build {
    let params = json!({ "yaw_deg": 0, "floors": 4, "holes": 0, "props": 1, "partitions": 1,
        "openings": 0.5, "collapses": collapses });
    made(&map(flat(), &[hangar(params)]))
}

/// La travée d'angle tombe la première ; rien ne reste en l'air, et le reste ne bouge pas.
#[test]
fn a_collapsed_corner_leaves_nothing_floating() {
    let whole = ruin(json!([]));
    let b = ruin(json!([{ "corner": "north_east", "bays": [2, 2], "floor": 1 }]));
    let (before, after) = (triangles(&whole), triangles(&b));
    for ([x, y], lost) in FALLEN {
        let low = [40.0 + 6.0 * f64::from(x), 30.0 + 6.0 * f64::from(y)];
        let terrace = 3.5 * f64::from(lost);
        for (key, mesh) in &after {
            if key.ends_with("/pan") {
                continue;
            }
            // À 30 cm des bords : les poteaux et murs des travées voisines restent.
            let over = mesh.iter().flatten().any(|p| {
                (0..2).all(|k| p[k] > low[k] + 0.3 && p[k] < low[k] + 5.7) && p[2] > terrace + 1e-3
            });
            assert!(!over, "{key} au-dessus de la travée {x}, {y}");
        }
        let [cx, cy] = low.map(|c| c + 0.6);
        let slab = &after[format!("hangar/e{}/t{x}_{y}/dalle", lost - 1).as_str()];
        assert!(
            hit(slab, [cx, cy, terrace + 1.0], [cx, cy, terrace - 0.1]),
            "terrasse {x}, {y}"
        );
    }
    // Poteau d'angle : tombé avec sa travée ; celui que partage une travée debout reste.
    assert!(!after.contains_key("hangar/e1/p4_3") && after.contains_key("hangar/e0/p4_3"));
    assert!(after.contains_key("hangar/e3/p2_2"));
    for (key, mesh) in &after {
        if !key.ends_with("/pan") {
            assert_eq!(before.get(key), Some(mesh), "{key}");
        }
    }
}

/// Un pan par travée tombée, posé sur sa terrasse, incliné, sans dépasser de la travée.
#[test]
fn a_fallen_panel_rests_on_its_floor() {
    let b = ruin(json!([{ "corner": "north_east", "bays": [2, 2], "floor": 1 }]));
    let all = triangles(&b);
    for ([x, y], lost) in FALLEN {
        let panel = &all[format!("hangar/e{lost}/t{x}_{y}/pan").as_str()];
        let on = |k: usize| {
            let list = panel.iter().flatten().map(move |p| p[k]);
            [
                list.clone().fold(f64::MAX, f64::min),
                list.fold(f64::MIN, f64::max),
            ]
        };
        let [low, high] = on(2);
        assert!(
            (low - 3.5 * f64::from(lost)).abs() < 2e-3,
            "{x}, {y} : pied à {low}"
        );
        assert!(
            (0.6..2.5).contains(&(high - low)),
            "{x}, {y} : {} m de haut",
            high - low
        );
        for (k, bay) in [x, y].into_iter().enumerate() {
            let corner = [40.0, 30.0][k] + 6.0 * f64::from(bay);
            let [a, b] = on(k);
            assert!(a > corner + 0.3 && b < corner + 5.7, "{x}, {y} déborde");
        }
    }
    assert_eq!(
        all.keys().filter(|k| k.ends_with("/pan")).count(),
        FALLEN.len()
    );
    // Terrasse trouée par l'escalier : rien pour porter un pan.
    let params = json!({ "floors": 4, "holes": 0, "stairs": [3, 2],
        "collapses": [{ "corner": "north_east", "bays": [1, 1], "floor": 1 }] });
    let b = made(&map(flat(), &[hangar(params)]));
    assert!(!b.objects.values().any(|k| k.ends_with("/pan")));
}

/// Dalles et murs cassés : bord irrégulier, passage libre au milieu, attaches gardées.
#[test]
fn broken_pieces_are_uneven_and_leave_room() {
    let params = json!({ "yaw_deg": 0, "bay_m": 4, "floors": 3, "holes": 1, "openings": 0, "partitions": 0,
        "props": 0, "stairs": [0, 0], "shafts": [{ "bay": [1, 1], "slabs": [0, 0] }], "broken": 1 });
    let b = made(&map(flat(), &[hangar(params)]));
    let all = triangles(&b);
    let depth = |key: &str, mesh: &Vec<Triangle>, z: f64, side: f64| {
        let bay = |c: char, end: char| -> f64 {
            let part = key.split(c).nth(1).unwrap();
            part.split(end).next().unwrap().parse().unwrap()
        };
        let [x, y] = [40.0 + 4.0 * bay('t', '_'), 30.0 + 4.0 * bay('_', '/')];
        // Jusqu'où avance le bord sud, à `side` du milieu.
        (0..200).map(|k| 0.01 * f64::from(k)).find(|d| {
            let at = [x + 2.0 + side, y + d];
            !hit(mesh, [at[0], at[1], z + 1.0], [at[0], at[1], z - 1.0])
        })
    };
    let mut uneven = 0;
    for (key, mesh) in all.iter().filter(|(k, _)| k.ends_with("/dalle")) {
        let floor = f64::from(key.as_bytes()["hangar/e".len()] - b'0');
        let z = 3.5 * (floor + 1.0) - 0.125;
        let edge = [-0.85, -0.3, 0.3, 0.85].map(|s| depth(key, mesh, z, s).unwrap());
        assert!(
            edge.iter().all(|d| (0.39..=1.11).contains(d)),
            "{key} : {edge:?}"
        );
        let clean = edge.iter().all(|d| (d - edge[0]).abs() < 0.02);
        if key.contains("/t0_0/") || *key == "hangar/e0/t1_1/dalle" {
            assert!(clean && edge[0] < 0.42, "{key} doit rester net : {edge:?}");
        } else {
            uneven += u32::from(!clean);
        }
    }
    assert!(uneven > 25, "{uneven} dalles irrégulières");
    // Mur sud d'une travée : plein aux deux bouts, ouvert en haut au milieu, un reste en bas.
    let wall = &all["hangar/e0/t1_0/sud"];
    let through = |x: f64, z: f64| hit(wall, [x, 29.0, z], [x, 31.0, z]);
    assert!(through(44.25, 2.9) && through(47.75, 2.9), "attaches");
    assert!(!through(46.0, 2.0), "passage");
    assert!(through(46.0, 0.05), "pied");
}

/// Une matière ajoutée à la fin de la table n'entre que dans les cartes qui s'en servent.
#[test]
fn new_materials_are_written_only_when_used() {
    let ranks = |params: Value| {
        let scene = made(&map(flat(), &[hangar(params)])).scene;
        let ids = scene.materials.iter().map(|m| m.id).collect::<Vec<_>>();
        assert!(
            ids.iter().enumerate().all(|(k, id)| *id == k as u32),
            "{ids:?}"
        );
        let of = |rank: u32| {
            scene
                .meshes
                .iter()
                .filter(move |m| m.triangle_materials.contains(&rank))
                .count()
        };
        (ids.len(), of(3), of(15))
    };
    let (count, plaster, brick) = ranks(json!({ "broken": 0.5 }));
    assert!(count == 15 && plaster > 0 && brick == 0, "{count}");
    let (count, plaster, brick) = ranks(json!({ "broken": 0.5, "walls": "brick" }));
    assert!(count == 16 && plaster == 0 && brick > 0, "{count}");
}

/// Une carte en brique s'écrit, se relit, et le mur garde son frottement.
#[test]
fn a_brick_wall_keeps_its_friction_in_the_file() {
    let b = made(&map(flat(), &[hangar(json!({ "walls": "brick" }))]));
    let read = dscol::Scene::from_bytes(&b.scene.to_bytes()).unwrap();
    let (id, _) = b.objects.iter().find(|(_, k)| k.ends_with("/sud")).unwrap();
    let wall = read.instances.iter().find(|i| i.object_id == *id).unwrap();
    let rank = read.meshes[wall.mesh as usize].triangle_materials[0];
    let material = &read.materials[rank as usize];
    assert_eq!((rank, material.id), (15, 15));
    assert!((material.friction - 0.6).abs() < 1e-6);
}

/// La carte livrée dans le jeu, refaite aujourd'hui : les mêmes obstacles, à l'octet près.
#[test]
fn a_published_map_keeps_its_bytes() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../");
    let text = std::fs::read_to_string(format!("{root}maps/base/bando.json")).unwrap();
    let package = "extensions/etherfpv.base/data/maps/bando/1.1.0.dsmap/decor.dscol";
    let published = std::fs::read(format!("{root}{package}")).unwrap();
    let b = build(&Document::from_json(&text).unwrap(), Quality::Final).unwrap();
    assert!(b.scene.to_bytes() == published, "les octets ont changé");
}

/// Dalle de rez-de-chaussée : du béton sous toute l'emprise, et le bâtiment entier posé dessus.
#[test]
fn a_ground_slab_carries_the_whole_building() {
    const HIGH: f64 = 0.02;
    let hangar = |slab: bool| {
        let collapses = json!([{ "corner": "south_west", "bays": [2, 2], "floor": 0 }]);
        let mut d = map(
            hills(),
            &[hangar(
                json!({ "collapses": collapses, "ground_slab": slab }),
            )],
        );
        // Au milieu du bâtiment, tourné de 20 degrés.
        d["course"]["start"]["xy_m"] = json!([47, 42]);
        made(&d)
    };
    let (bare, paved) = (hangar(false), hangar(true));
    let (before, mut after) = (triangles(&bare), triangles(&paved));
    let slab = after.remove("hangar/sol").expect("une dalle");
    assert!(before.keys().eq(after.keys()));
    for (key, old) in &before {
        let raised = if key.starts_with("hangar/") {
            HIGH
        } else {
            0.0
        };
        for (a, b) in old.iter().flatten().zip(after[key].iter().flatten()) {
            let gap = [b[0] - a[0], b[1] - a[1], b[2] - a[2] - raised];
            assert!(gap.iter().all(|g| g.abs() < 1e-3), "{key} {gap:?}");
        }
    }
    let grass = bare.course.start.position_m[2];
    assert!((paved.course.start.position_m[2] - grass - HIGH).abs() < 1e-3);
    let mut area = 0.0;
    for t in &slab {
        for p in t {
            let (top, foot) = (grass + HIGH, grass - 0.5);
            assert!((p[2] - top).abs() < 1e-3 || p[2] < foot, "{p:?}");
        }
        let [a, b, c] = t;
        if t.iter().all(|p| p[2] > grass) {
            area += ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
        }
    }
    // Quatre travées sur trois, de 6 m, et l'épaisseur des poteaux du bord.
    assert!((area - 24.4 * 18.4).abs() < 0.1, "{area}");
    for i in &paved.scene.instances {
        if paved.objects[&i.object_id] == "hangar/sol" {
            let materials = &paved.scene.meshes[i.mesh as usize].triangle_materials;
            assert!(materials.iter().all(|m| *m == 2));
        }
    }
}

/// Sans l'option, le document et la carte restent ceux d'avant.
#[test]
fn no_ground_slab_by_default() {
    let text = document(&map(flat(), &[hangar(json!({}))])).unwrap();
    let text = text.to_json().unwrap();
    assert!(!text.contains("ground_slab"));
}
