#![allow(dead_code)] // chaque essai n'en prend qu'une partie
use drone_params::DroneParams;
use map_check::{Checked, Drone, check};
use map_core::{Document, Quality, build};
use map_format::{Check, Level};
use serde_json::{Value, json};

pub fn drone(name: &str) -> Drone {
    let root = env!("CARGO_MANIFEST_DIR");
    let path = format!("{root}/../../../extensions/etherfpv.base/data/drones/{name}/physics.toml");
    Drone::new(&DroneParams::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap()).unwrap()
}

pub fn gate(id: &str, x: f64, y: f64, yaw: f64) -> Value {
    json!({ "id": id, "kind": "gate", "xy_m": [x, y], "center_height_m": 1.2,
        "width_m": 1.524, "opening_height_m": 1.524, "yaw_deg": yaw })
}

pub fn judged(map: &Value, drone: &Drone) -> Checked {
    let d = Document::from_json(&map.to_string()).unwrap();
    check(&d, &build(&d, Quality::Final).unwrap(), drone)
}

pub fn listed(c: &Checked) -> String {
    let all = c.report.problems.iter().map(|p| {
        format!(
            "\n  {:?} {:?} {} {:?} {} / {} {} : {}",
            p.level, p.check, p.object, p.position_m, p.measured, p.allowed, p.unit, p.message
        )
    });
    all.collect()
}

pub fn errors(c: &Checked) -> Vec<(Check, &str)> {
    let errors = c.report.problems.iter().filter(|p| p.level == Level::Error);
    errors.map(|p| (p.check, p.object.as_str())).collect()
}
