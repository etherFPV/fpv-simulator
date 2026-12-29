use drone_spec::{Assembly, Part, PartId, Quantity, Sheet, Src};

const MOTOR: &str = r#"
schema = 1
id = "motor/essai"
kind = "motor"
[params]
mass_kg = { v = 0.0305, src = "fabricant", sigma = 0.03, ref = "s1" }
kv_rpm_v = { v = 1750, src = "suppose", sigma = 0.05 }
[shape]
kind = "cylinder"
radius_m = 0.014
height_m = 0.02
[[bench]]
prop = "prop/essai"
current = "bus"
src = "fabricant"
ref = "s1"
volt_src = "suppose"
columns = ["throttle", "volt", "amp", "thrust_n", "rpm"]
rows = [[0.5, 25.0, 7.02, 5.53, nan], [1.0, 24.95, 35.46, 16.46, 30000]]
[sources.s1]
url = "https://example.org"
date = "2026-12-27"
license = "aucune indiquée"
"#;

fn refused(from: &str, to: &str) -> String {
    assert!(MOTOR.contains(from), "absent de l'exemple : {from}");
    match Part::from_toml(&MOTOR.replacen(from, to, 1)) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("accepté : {to}"),
    }
}

fn names(message: &str, words: [&str; 2]) {
    for w in words {
        assert!(message.contains(w), "« {message} » ne nomme pas {w}");
    }
}

#[test]
fn unknown_field_is_refused() {
    let e = refused("kv_rpm_v", "kv_rpm");
    names(&e, ["motor/essai", "params.kv_rpm"]);
    let e = refused("sigma = 0.03", "sigma = 0.03, unit = \"kg\"");
    names(&e, ["motor/essai", "params.mass_kg"]);
    let e = refused("volt_src", "volt_source");
    names(&e, ["bench[0]", "volt_source"]);
    // Deux textes pour le même genre de pièce ne doivent pas se contredire.
    names(
        &refused("kind = \"motor\"", "kind = \"prop\""),
        ["motor/essai", "kind"],
    );
}

#[test]
fn value_without_src_is_refused() {
    let e = refused("src = \"suppose\", ", "");
    names(&e, ["params.kv_rpm_v", "src"]);
    let e = refused("src = \"suppose\"", "src = \"mesure\"");
    names(&e, ["motor/essai", "params.kv_rpm_v"]);
}

/// Un bras à moitié décrit donnerait un drone sans bras, sans le dire.
#[test]
fn a_half_described_arm_is_refused() {
    let frame = |fields: &[&str]| {
        let line = |f: &&str| format!("{f} = {{ v = 0.01, src = \"suppose\", sigma = 0.1 }}\n");
        let params: String = fields.iter().map(line).collect();
        Part::from_toml(&format!(
            "schema = 1\nid = \"frame/essai\"\nkind = \"frame\"\n[params]\n{params}\
             [shape]\nkind = \"box\"\nsize_m = [0.1, 0.1, 0.1]\n"
        ))
    };
    let all = [
        "arm_width_m",
        "arm_thickness_m",
        "arm_kg_m",
        "arm_root_x_m",
        "arm_root_y_m",
        "arm_plate_radius_m",
    ];
    assert!(frame(&all).is_ok() && frame(&[]).is_ok());
    for k in 0..all.len() {
        let mut some = all.to_vec();
        let absent = some.remove(k);
        let e = frame(&some).unwrap_err().to_string();
        names(&e, ["frame/essai", absent]);
    }
}

#[test]
fn an_arm_held_by_nothing_is_refused() {
    let text = include_str!("../../hangar-core/catalog/generic-frame-arms.toml");
    // Le corps fait 170 × 45 mm.
    for (from, inside, outside) in [
        ("v = 0.029", "v = 0.085", "v = 0.086"),
        ("v = 0.017", "v = 0.0225", "v = 0.0226"),
    ] {
        assert!(Part::from_toml(&text.replace(from, inside)).is_ok());
        let e = Part::from_toml(&text.replace(from, outside)).unwrap_err();
        names(&e.to_string(), ["frame/generic-arms", "arm_root"]);
    }
}

#[test]
fn unknown_source_is_refused() {
    names(
        &refused("ref = \"s1\"", "ref = \"s2\""),
        ["params.mass_kg", "s2"],
    );
    // « Fabricant » sans dire lequel ne vaut rien.
    let e = refused(", ref = \"s1\"", "");
    names(&e, ["params.mass_kg", "source"]);
    // Des blancs ne disent rien non plus, ni dans une pièce ni dans une fiche de drone.
    for blank in ["", "  "] {
        let to = format!("sigma = 0.05, ref = \"{blank}\"");
        names(&refused("sigma = 0.05", &to), ["params.kv_rpm_v", "ref"]);
        let mass = format!(
            r#""published_mass":{{"v":0.7,"src":"fabricant","sigma":0.01,"ref":"{blank}"}}"#
        );
        let json = sheet_json("\"Essai\"").replace(r#""published_mass":null"#, &mass);
        let e = Sheet::from_json(json.as_bytes()).unwrap_err().to_string();
        names(&e, ["published_mass", "ref"]);
    }
    let e = refused("license = \"aucune indiquée\"", "license = \" \"");
    names(&e, ["sources.s1", "ligne"]);
}

/// Poussée, courant et régime d'un banc viennent de quelque part.
#[test]
fn bench_needs_a_source() {
    let b = &Part::from_toml(MOTOR).unwrap().bench[0];
    assert_eq!((b.src, b.source.as_str()), (Src::Fabricant, "s1"));
    let both = "src = \"fabricant\"\nref = \"s1\"\n";
    for (to, word) in [
        ("ref = \"s1\"\n", "src"),
        ("src = \"suppose\"\n", "ref"),
        ("src = \"fabricant\"\nref = \"s2\"\n", "s2"),
        ("src = \"fabricant\"\nref = \" \"\n", "ref"),
    ] {
        names(&refused(both, to), ["bench[0]", word]);
    }
}

#[test]
fn nan_only_in_bench() {
    let rows = Part::from_toml(MOTOR).unwrap().bench.remove(0).rows;
    assert_eq!((rows[0].rpm, rows[1].rpm), (None, Some(30000.0)));
    names(
        &refused("v = 0.0305", "v = nan"),
        ["motor/essai", "params.mass_kg"],
    );
    names(&refused("7.02", "nan"), ["bench[0]", "rows[0]"]);
}

#[test]
fn weakest_source_wins() {
    use Src::*;
    assert_eq!(Src::combine([Fabricant, Suppose]), Suppose);
    assert_eq!(Src::combine([PublieMesure, PublieMesure]), Calcule);
    assert_eq!(Src::combine([ACaler, Calcule]), ACaler);
    let q = |v, src, sigma| Quantity { v, src, sigma };
    let sum = Quantity::sum([q(3.0, PublieMesure, 0.1), q(1.0, Fabricant, 0.4)]);
    assert_eq!((sum.v, sum.src), (4.0, Calcule));
    assert!((sum.sigma - 0.125).abs() < 1e-12, "{}", sum.sigma);
}

fn part(id: &str) -> Option<Part> {
    let kind = id.split('/').next()?;
    let text = format!(
        "schema = 1\nid = \"{id}\"\nkind = \"{kind}\"\n\
         [params]\nmass_kg = {{ v = 0.03, src = \"suppose\", sigma = 0.1 }}\n\
         [shape]\nkind = \"box\"\nsize_m = [0.02, 0.02, 0.02]\n"
    );
    Part::from_toml(&text).ok()
}

fn sheet_json(name: &str) -> String {
    let mut placed = vec![];
    for slot in ["frame", "battery", "esc", "fc", "camera"] {
        placed.push(format!(
            r#"{{"slot":"{slot}","part":"{slot}/a","pos_m":[0,0,0],"rot_deg":[0,0,0]}}"#
        ));
    }
    for (corner, x, y) in [
        ("rear_right", -0.08, -0.08),
        ("front_right", 0.08, -0.08),
        ("rear_left", -0.08, 0.08),
        ("front_left", 0.08, 0.08),
    ] {
        for (kind, z) in [("motor", 0.01), ("prop", 0.03)] {
            placed.push(format!(
                r#"{{"slot":"{kind}.{corner}","part":"{kind}/a","pos_m":[{x},{y},{z}],"rot_deg":[0,0,0]}}"#
            ));
        }
    }
    let placed = placed.join(",");
    format!(
        r#"{{"schema":1,"name":{name},"from":null,"placed":[{placed}],"published_mass":null,"misc":null,"yaw_motors_reversed":false}}"#
    )
}

fn assembly(json: &str, find: impl Fn(&PartId) -> Option<Part>) -> Result<Assembly, String> {
    let sheet = Sheet::from_json(json.as_bytes()).map_err(|e| e.to_string())?;
    Assembly::new(sheet, find).map_err(|e| e.to_string())
}

#[test]
fn hash_follows_parts() {
    let json = sheet_json("\"Essai\"");
    let find = |id: &PartId| part(id.as_str());
    let a = assembly(&json, find).unwrap();
    let heavier = |id: &PartId| {
        let mut p = part(id.as_str())?;
        if id.as_str() == "battery/a" {
            p.params.get_mut("mass_kg")?.v += 0.001;
        }
        Some(p)
    };
    assert_ne!(assembly(&json, heavier).unwrap().hash(), a.hash());
    // Mêmes clés dans un autre ordre, mêmes pièces dans un autre ordre.
    let (head, tail) = (r#""schema":1,"#, r#","yaw_motors_reversed":false"#);
    let moved = json
        .replace(head, "")
        .replace(tail, r#","yaw_motors_reversed":false,"schema":1"#);
    let mut sheet = Sheet::from_json(moved.as_bytes()).unwrap();
    sheet.placed.reverse();
    assert_eq!(Assembly::new(sheet, find).unwrap().hash(), a.hash());
}

#[test]
fn bad_assemblies() {
    let json = sheet_json("\"Essai\"");
    let find = |id: &PartId| part(id.as_str());
    let refused = |from: &str, to: &str| {
        assert!(json.contains(from), "absent de l'exemple : {from}");
        assembly(&json.replacen(from, to, 1), find).unwrap_err()
    };
    names(&refused("esc/a", "fc/a"), ["esc", "fc/a"]);
    names(
        &refused(
            r#""slot":"esc","part":"esc/a""#,
            r#""slot":"fc","part":"fc/a""#,
        ),
        ["fc", "slot"],
    );
    names(
        &refused(
            r#""slot":"esc","part":"esc/a""#,
            r#""slot":"payload.x","part":"payload/a""#,
        ),
        ["esc", "vide"],
    );
    names(
        &refused("[0.08,0.08,0.03]", "[0.08,0.07,0.03]"),
        ["prop.front_left", "pos_m"],
    );
    names(
        &refused(r#""misc":null"#, r#""misc":{"mass_kg":0.02,"parts":[]}"#),
        ["misc", "masse"],
    );
    let e = assembly(&json, |id| {
        part(id.as_str()).filter(|p| p.id.as_str() != "esc/a")
    });
    names(&e.unwrap_err(), ["esc", "esc/a"]);
}

#[test]
fn swapped_corners_are_refused() {
    let json = sheet_json("\"Essai\"");
    for (one, two) in [("front_left", "front_right"), ("front_left", "rear_left")] {
        let swapped = json
            .replace(one, "tmp")
            .replace(two, one)
            .replace("tmp", two);
        let e = assembly(&swapped, |id| part(id.as_str())).unwrap_err();
        names(&e, ["motor.", "pos_m"]);
    }
    // Tout le drone posé plus loin du châssis : ce sont toujours les mêmes coins.
    let far = json
        .replace("[0.08,", "[0.28,")
        .replace("[-0.08,", "[0.12,");
    assembly(&far, |id| part(id.as_str())).unwrap();
}

#[test]
fn hostile_text() {
    let find = |id: &PartId| part(id.as_str());
    let long = "a".repeat(65);
    for name in [
        long.as_str(),
        "deux\\nlignes",
        "\\u001b[31mrouge",
        "\\u202edroite",
        " ",
    ] {
        let e = assembly(&sheet_json(&format!("\"{name}\"")), find).unwrap_err();
        assert!(e.contains("name"), "{e}");
    }
    assembly(&sheet_json(&format!("\"{}\"", "é".repeat(64))), find).unwrap();
    // Le message lui-même n'agit pas sur le terminal.
    let e = refused("motor/essai", "motor/\\u001b[31m");
    assert!(!e.contains('\u{1b}'), "{e:?}");
}
