use drone_course::{Direction, Gate};
use map_core::*;
use serde_json::{Value, json};

fn ring() -> Value {
    serde_json::from_str(include_str!("../../../../maps/tests/anneau-10.json")).unwrap()
}

/// L'anneau, avec d'autres objets et passages.
fn with(elements: Value, passes: Value, finish: usize) -> Value {
    let mut d = ring();
    d["layers"][0]["params"] = json!({ "height_m": 12.5 });
    d["course"]["elements"] = elements;
    d["course"]["passes"] = passes;
    d["course"]["finish"] = json!(finish);
    d
}

fn made(d: &Value) -> Result<Build, MapError> {
    build(&Document::from_json(&d.to_string())?, Quality::Final)
}

/// Le segment touche-t-il un objet du parcours ? Le sol est la première instance.
fn hits(b: &Build, from: [f64; 3], to: [f64; 3]) -> bool {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    b.scene.instances[1..].iter().any(|i| {
        let mesh = &b.scene.meshes[i.mesh as usize];
        let [w, x, y, z] = i.rotation_wxyz;
        let world = |v: u32| {
            let v = mesh.vertices[v as usize].map(f64::from);
            let t = cross([x, y, z], v).map(|c| 2.0 * c);
            let u = cross([x, y, z], t);
            [0, 1, 2].map(|k| i.position[k] + v[k] + w * t[k] + u[k])
        };
        mesh.triangles.iter().any(|t| {
            let [a, b, c] = t.map(world);
            let (ab, ac, ray) = (sub(b, a), sub(c, a), sub(to, from));
            let p = cross(ray, ac);
            let det = dot(ab, p);
            let s = sub(from, a);
            let q = cross(s, ab);
            let (u, v, t) = (dot(s, p) / det, dot(ray, q) / det, dot(ac, q) / det);
            det.abs() > 1e-12 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)
        })
    })
}

/// Point du plan de l'objet, décalé de `ahead` : formules de la documentation de `Gate`.
fn at(g: &Gate, ahead: f64, left: f64, up: f64) -> [f64; 3] {
    let ((sa, ca), (st, ct)) = (
        libm::sincos(g.azimuth_deg.to_radians()),
        libm::sincos(g.tilt_deg.to_radians()),
    );
    let axes = [
        [ca * ct, sa * ct, st],
        [-sa, ca, 0.0],
        [-ca * st, -sa * st, ct],
    ];
    [0, 1, 2].map(|k| g.center_m[k] + ahead * axes[0][k] + left * axes[1][k] + up * axes[2][k])
}

/// Ce que l'on voit et ce qui compte coïncident : on passe là où rien n'arrête.
#[test]
fn what_is_visible_is_what_counts() {
    let object = |kind: &str, yaw: f64, pitch: f64, side: Option<&str>| {
        let mut e = json!({ "id": "x", "kind": kind, "xy_m": [30, 20], "center_height_m": 5,
            "width_m": 2, "opening_height_m": 1.2, "yaw_deg": yaw, "pitch_deg": pitch });
        if let Some(side) = side {
            e["side"] = json!(side);
        }
        e
    };
    let mut objects = vec![];
    for yaw in [0.0, 37.0, 90.0, -120.0] {
        for pitch in [0.0, 30.0, -55.0, -90.0] {
            objects.push(object("gate", yaw, pitch, None));
        }
        objects.push(object("flag", yaw, 0.0, Some("left")));
        objects.push(object("flag", yaw, 0.0, Some("right")));
        objects.push(object("hurdle", yaw, 0.0, None));
    }
    for e in objects {
        let b = made(&with(json!([e]), json!([{ "use": "x" }]), 0)).unwrap();
        let gate = &b.course.gates[0];
        let flag = e["kind"] == "flag";
        let (mut open, mut closed) = (0, 0);
        // Un peu au-delà des bords, sans dépasser l'épaisseur des barres.
        for i in -13..=13 {
            for j in -8..=8 {
                let (left, up) = (f64::from(i) * 0.0803, f64::from(j) * 0.0803);
                let outside_the_flag = left.abs() < 0.03 || left.abs() > 1.99 || up.abs() > 0.59;
                let outside_the_hurdle = left.abs() > 0.99 || up < -0.59;
                if flag && outside_the_flag || e["kind"] == "hurdle" && outside_the_hurdle {
                    continue;
                }
                let (from, to) = (at(gate, -0.5, left, up), at(gate, 0.5, left, up));
                let counted = gate.crossed(from, to).is_some_and(|c| c.forward);
                assert_ne!(
                    counted,
                    hits(&b, from, to),
                    "{e} : gauche {left}, haut {up}"
                );
                if counted { open += 1 } else { closed += 1 }
            }
        }
        assert!(
            open > 20 && closed > 20,
            "{e} : {open} ouverts, {closed} fermés"
        );
    }
}

#[test]
fn the_course_keeps_counted_passes_only() {
    let g = |id: &str| {
        json!({ "id": id, "kind": "gate", "xy_m": [30, 20], "center_height_m": 0.762,
            "width_m": 1.524, "opening_height_m": 1.524, "yaw_deg": 90 })
    };
    let d = with(
        json!([g("a"), { "id": "w", "kind": "waypoint", "xy_m": [3, 4], "center_height_m": 2 }, g("b")]),
        json!([{ "use": "w" }, { "use": "a" }, { "use": "w" }, { "use": "b" },
            { "use": "a", "direction": "backward" }]),
        3,
    );
    let b = made(&d).unwrap();
    let passes: Vec<_> = b
        .course
        .passes
        .iter()
        .map(|p| (p.gate.as_str(), p.direction))
        .collect();
    assert_eq!(
        passes,
        [
            ("a", Direction::Forward),
            ("b", Direction::Forward),
            ("a", Direction::Backward)
        ]
    );
    assert_eq!((b.course.finish, b.course.default_laps), (1, 3));
    // Le sol est à 12,5 m.
    assert_eq!(b.course.gates[0].center_m, [30.0, 20.0, 13.262]);
    assert_eq!(b.course.start.position_m, [32.0, 10.0, 12.5]);
    let keys: Vec<_> = b.objects.values().map(String::as_str).collect();
    assert_eq!(keys.len(), 3);
    assert!(keys.contains(&"sol") && keys.contains(&"course/a"));
}

#[test]
fn bad_documents_are_refused_with_their_place() {
    let set = |path: &str, value: Value| {
        let mut d = ring();
        *d.pointer_mut(path).unwrap() = value;
        d
    };
    let first = "/course/elements/0";
    let cases = [
        (
            set("/engine", json!("0.9.0")),
            Code::EngineMismatch,
            "engine",
        ),
        (
            set("/schema_version", json!(2)),
            Code::InvalidOp,
            "schema_version",
        ),
        (set("/id", json!("../x")), Code::InvalidOp, "id"),
        (set("/name", json!("a\u{1b}[31m")), Code::InvalidOp, "name"),
        (
            set("/size_m/0", json!(1_000.5)),
            Code::InvalidOp,
            "size_m[0]",
        ),
        (set("/layers", json!([])), Code::InvalidOp, "layers"),
        (
            set("/course/finish", json!(10)),
            Code::InvalidOp,
            "course.finish",
        ),
        (
            set("/course/passes/2/use", json!("zz")),
            Code::InvalidOp,
            "course.passes[2].use",
        ),
        (
            set(&format!("{first}/id"), json!("g02")),
            Code::InvalidOp,
            "course.elements[1].id",
        ),
        (
            set(&format!("{first}/xy_m/0"), json!(80.5)),
            Code::InvalidOp,
            "course.elements[0].xy_m[0]",
        ),
        (
            set(&format!("{first}/kind"), json!("hurdle/")),
            Code::InvalidOp,
            "",
        ),
        (
            set(&format!("{first}/kind"), json!("flag")),
            Code::InvalidOp,
            "course.elements[0].side",
        ),
        (
            set(
                "/layers/0",
                json!({ "id": "s", "gen": "terrain.flat", "oubli": 1 }),
            ),
            Code::InvalidOp,
            "",
        ),
    ];
    for (d, code, path) in cases {
        let e = made(&d).unwrap_err();
        assert_eq!((e.code, e.path.as_str()), (code, path), "{e}");
    }
    let too_many = [
        ("/layers", "layers", 101),
        ("/overrides", "overrides", 10_001),
        ("/course/elements", "course.elements", 1_001),
        ("/course/passes", "course.passes", 10_001),
    ];
    for (at, path, count) in too_many {
        let mut d = ring();
        d["overrides"] = json!([{ "id": "o", "op": "remove", "target": "a/b" }]);
        let list = d.pointer_mut(at).unwrap();
        *list = vec![list[0].clone(); count].into();
        let e = made(&d).unwrap_err();
        let expected = (Code::LimitExceeded, path);
        assert_eq!((e.code, e.path.as_str()), expected, "{e}");
    }
    let waypoint = json!([{ "id": "w", "kind": "waypoint", "xy_m": [3, 4], "center_height_m": 2 }]);
    let e = made(&with(waypoint, json!([{ "use": "w" }]), 0)).unwrap_err();
    assert_eq!(e.path, "course.finish");
}

/// Si cet essai échoue sans que ce soit voulu, une carte publiée ne serait plus reproductible.
/// Si c'est voulu, augmenter `ENGINE` puis changer l'empreinte.
#[test]
fn reference_map_never_changes() {
    let room = include_str!("../../../../maps/tests/piece.json");
    let room: Value = serde_json::from_str(room).unwrap();
    for (d, expected) in [(ring(), "cfa3db3f15c65713"), (room, "f31f4cbbb0ca702e")] {
        let b = made(&d).unwrap();
        assert_eq!(b, made(&d).unwrap());
        let course = b.course.to_json().unwrap();
        let hash = drone_course::map_hash(&b.scene.to_bytes(), course.as_bytes());
        let hash: String = hash[..8].iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(hash, expected, "{}", d["id"]);
    }
    let b = made(&ring()).unwrap();
    let preview = build(
        &Document::from_json(&ring().to_string()).unwrap(),
        Quality::Preview,
    );
    assert_ne!(preview.unwrap().id, b.id);
}

#[test]
fn an_added_piece_wears_the_chosen_material() {
    let with = |op: Value| {
        let mut d = ring();
        d["layers"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "fil", "gen": "cable.span",
            "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
        d["overrides"] = json!([op]);
        Document::from_json(&d.to_string())
    };
    let piece = |material: Option<&str>| {
        let mut op = json!({ "id": "p", "op": "add", "target": "fil/p", "offset_m": [1, 0, 3], "size_m": [1, 1, 1] });
        if let Some(m) = material {
            op["material"] = m.into();
        }
        build(&with(op).unwrap(), Quality::Final).unwrap()
    };
    // Rebond et frottement, puis longueur de la table : elle s'arrête à la dernière matière utile.
    for (name, touch, table) in [
        ("plaster", [0.2, 0.6], 15),
        ("concrete", [0.2, 0.7], 15),
        ("steel", [0.3, 0.4], 15),
        ("lamp", [0.2, 0.4], 15),
        ("brick", [0.2, 0.6], 16),
        ("net", [0.1, 0.8], 21),
    ] {
        let b = piece(Some(name));
        let id = *b.objects.iter().find(|(_, key)| *key == "fil/p").unwrap().0;
        let at = b
            .scene
            .instances
            .iter()
            .find(|i| i.object_id == id)
            .unwrap();
        let rank = b.scene.meshes[at.mesh as usize].triangle_materials[0];
        let m = &b.scene.materials[rank as usize];
        assert_eq!([m.restitution, m.friction], touch, "{name}");
        assert_eq!(b.scene.materials.len(), table, "{name}");
    }
    assert_eq!(piece(None).scene, piece(Some("plaster")).scene);
    let odd = json!({ "id": "p", "op": "remove", "target": "fil/c0", "material": "net" });
    assert!(with(odd).unwrap_err().to_string().contains("material"));
}

#[test]
fn a_map_holds_64_added_lamps() {
    let with = |lamps: usize| {
        let mut d = ring();
        d["layers"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "fil", "gen": "cable.span",
            "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
        // Un mur de plus ne compte pas.
        let piece = |k: usize| {
            json!({ "id": format!("p{k}"), "op": "add", "target": format!("fil/p{k}"),
                "offset_m": [k % 9, k / 9, 3], "size_m": [0.5, 0.5, 0.1],
                "material": if k < lamps { "lamp" } else { "brick" } })
        };
        d["overrides"] = (0..=lamps).map(piece).collect();
        made(&d)
    };
    with(64).unwrap();
    let e = with(65).unwrap_err();
    assert_eq!(e.code, Code::LimitExceeded, "{e}");
    assert_eq!(e.path, "overrides[].material");
}
