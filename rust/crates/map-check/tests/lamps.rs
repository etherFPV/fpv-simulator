//! 256 lampes au plus par carte, plafonniers compris : au générateur et à la lecture d'un paquet.
use map_core::{Build, Code, Document, Quality, build};
use map_format::{Origin, Package, PackageError};
use serde_json::{Value, json};

fn packed(b: &Build) -> Result<Package, PackageError> {
    let origin = Origin {
        content_id: "local/lampes".into(),
        version: None,
        name: "Lampes".into(),
        build_id: b.id.clone(),
        quality: "final".into(),
        engine: "1".into(),
        profile: "standard".into(),
        seed: 1,
    };
    Package::new(origin, &b.scene, &b.course, &b.objects)
}

#[test]
fn a_package_with_too_many_lamps_is_refused() {
    let text = include_str!("../../../../maps/tests/anneau-10.json");
    let mut d: Value = serde_json::from_str(text).unwrap();
    d["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "fil", "gen": "cable.span",
        "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
    let lamp = |k: usize| {
        json!({ "id": format!("p{k}"), "op": "add", "target": format!("fil/p{k}"),
            "offset_m": [k % 9, k / 9, 3], "size_m": [0.5, 0.5, 0.1], "material": "lamp" })
    };
    d["overrides"] = (0..64).map(lamp).collect();
    let document = Document::from_json(&d.to_string()).unwrap();
    let mut b = build(&document, Quality::Final).unwrap();
    packed(&b).unwrap();

    // D'autres lampes, écrites dans le paquet sans passer par le document. Leur nom n'excuse rien.
    let shining = *b
        .objects
        .iter()
        .find(|(_, key)| *key == "fil/p0")
        .unwrap()
        .0;
    let list = b.scene.instances.iter();
    let one = list
        .clone()
        .find(|i| i.object_id == shining)
        .unwrap()
        .clone();
    let add = |b: &mut Build, k: u64| {
        let mut more = one.clone();
        more.object_id = k;
        more.position = [(k % 20) as f64, (k / 20) as f64, 8.0];
        b.scene.instances.push(more);
        b.objects.insert(k, format!("maison/e0/p0/plafonnier{k}"));
    };
    (1..=192).for_each(|k| add(&mut b, k));
    packed(&b).unwrap();
    add(&mut b, 193);
    let e = packed(&b).unwrap_err().to_string();
    assert!(e.contains("257 lampes"), "{e}");

    // La table des matières ne peut pas mentir non plus : le jeu n'en lit que le rang.
    b.scene.materials[14].id = 99;
    let e = packed(&b).unwrap_err().to_string();
    assert!(e.contains("rang"), "{e}");
}

/// Des maisons d'une pièce : un plafonnier par carré de 6 m entamé.
fn houses(count: usize) -> Result<Build, map_core::MapError> {
    let text = include_str!("../../../../maps/interieur/maison.json");
    let mut d: Value = serde_json::from_str(text).unwrap();
    d["size_m"] = json!([200, 200]);
    d["overrides"] = json!([]);
    d["course"]["elements"] = json!([]);
    d["course"]["passes"] = json!([]);
    d["course"]["start"]["xy_m"] = json!([5, 5]);
    let layers = d["layers"].as_array_mut().unwrap();
    let at = layers.iter().position(|l| l["gen"] == "building.interior");
    let mut house = layers.remove(at.unwrap());
    house["params"]["rooms"] = json!([["living"]]);
    house["params"]["size_m"] = json!([48, 48]);
    house["params"]["furniture"] = json!(0);
    house["params"]
        .as_object_mut()
        .unwrap()
        .remove("corridor_m");
    for k in 0..count {
        house["id"] = json!(format!("maison{k}"));
        house["params"]["xy_m"] = json!([10 + 60 * (k % 3), 10 + 60 * (k / 3)]);
        layers.push(house.clone());
    }
    build(
        &Document::from_json(&d.to_string()).unwrap(),
        Quality::Final,
    )
}

#[test]
fn the_generator_never_makes_a_map_the_game_refuses() {
    // 64 plafonniers par maison : quatre maisons font juste 256.
    packed(&houses(4).unwrap()).unwrap();
    let e = houses(5).unwrap_err();
    assert_eq!(e.code, Code::LimitExceeded);
    assert!(e.to_string().contains("320 lampes"), "{e}");
}
