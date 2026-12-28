//! La limite des lampes vaut aussi pour un paquet que le générateur n'a pas écrit.
use map_core::{Build, Document, Quality, build};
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

    // Une lampe de plus, écrite dans le paquet sans passer par le document.
    let shining = b
        .objects
        .iter()
        .find(|(_, key)| *key == "fil/p0")
        .unwrap()
        .0;
    let at = b.scene.instances.iter().find(|i| i.object_id == *shining);
    let mut more = at.unwrap().clone();
    (more.object_id, more.position[2]) = (1, 8.0);
    b.scene.instances.push(more);
    b.objects.insert(1, "fil/en-plus".into());
    let e = packed(&b).unwrap_err().to_string();
    assert!(e.contains("65 lampes"), "{e}");

    // Les plafonniers d'une maison ne comptent pas : le générateur en pose autant qu'il faut.
    b.objects.insert(1, "maison/e0/p0/plafonnier0".into());
    packed(&b).unwrap();
}
