//! Boucle du club : la forêt laisse toujours passer un 5 pouces.
use drone_params::DroneParams;
use map_check::{Drone, check};
use map_core::{Document, Quality, build};
use map_format::Level;
use serde_json::{Value, json};

/// Objets en faute d'après le contrôle.
fn faults(map: &Value, drone: &Drone) -> Vec<String> {
    let d = Document::from_json(&map.to_string()).unwrap();
    let c = check(&d, &build(&d, Quality::Final).unwrap(), drone);
    let errors = c.report.problems.iter().filter(|p| p.level == Level::Error);
    errors.map(|p| p.object.clone()).collect()
}

#[test]
fn twenty_forests_can_be_raced_and_a_narrow_one_cannot() {
    let root = env!("CARGO_MANIFEST_DIR");
    let path = "../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml";
    let text = std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    let drone = Drone::new(&DroneParams::from_toml(&text).unwrap()).unwrap();
    let map = include_str!("../../../../maps/foret/boucle-du-club.json");
    let mut map: Value = serde_json::from_str(map).unwrap();
    assert_eq!(faults(&map, &drone), Vec::<String>::new());

    // Le couloir le plus étroit que le profil standard promet, dans une forêt très dense.
    map["layers"][1]["params"]["corridor_m"] = json!(1.96);
    map["layers"][1]["params"]["density_per_ha"] = json!(1000);
    for seed in 0..20 {
        map["seed"] = json!(seed);
        assert_eq!(faults(&map, &drone), Vec::<String>::new(), "{seed}");
    }
    // Plus étroit : les troncs gênent, et le contrôle le voit.
    map["layers"][1]["params"]["corridor_m"] = json!(1.16);
    let faults = faults(&map, &drone);
    assert!(faults.iter().any(|o| o.starts_with("bois/")), "{faults:?}");
}
