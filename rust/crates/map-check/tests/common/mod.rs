#![allow(dead_code)] // chaque essai n'en prend qu'une partie
use drone_params::DroneParams;
use map_check::{Checked, Drone, check};
use map_core::{Document, ENGINE, Quality, build};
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

/// Ovale de quatre portiques, loin de tout. La couche `fil` porte les obstacles ajoutés : son
/// origine est à 3 m au-dessus de (2, 2).
pub fn oval() -> Value {
    json!({ "schema_version": 1, "id": "ovale", "name": "Ovale", "seed": 1, "engine": ENGINE,
        "size_m": [100, 60], "profile": "standard",
        "layers": [{ "id": "sol", "gen": "terrain.flat" },
            { "id": "fil", "gen": "cable.span", "params": { "points": [[2, 2, 3], [4, 2, 3]], "sag_m": 0 } }],
        "course": { "laps": 3, "target_lap_s": 9, "v_max_mps": 18,
            "start": { "xy_m": [20, 15], "yaw_deg": 0 },
            "elements": [gate("g1", 35.0, 15.0, 0.0), gate("g2", 60.0, 15.0, 0.0),
                gate("g3", 60.0, 40.0, 180.0), gate("g4", 35.0, 40.0, 180.0)],
            "passes": [{ "use": "g1" }, { "use": "g2" }, { "use": "g3" }, { "use": "g4" }],
            "finish": 0 },
        "overrides": [] })
}

/// Bloc posé sur le sol, centré en `x`, `y`.
pub fn block(map: &mut Value, [x, y, z]: [f64; 3], size: [f64; 3], opening: Value) {
    let mut add = json!({ "id": "o", "op": "add", "target": "fil/bloc",
        "offset_m": [x - 2.0, y - 2.0, z - 3.0], "size_m": size });
    if !opening.is_null() {
        add["opening"] = opening;
        add["yaw_deg"] = 90.into();
    }
    map["overrides"] = json!([add]);
}

/// Profil expert et demi-tour de 6 m de rayon, volé sous 5 g.
pub fn tight(map: &mut Value) {
    map["profile"] = "expert".into();
    map["course"]["target_lap_s"] = 6.into();
    map["course"]["elements"][2] = gate("g3", 60.0, 27.0, 180.0);
    map["course"]["elements"][3] = gate("g4", 35.0, 27.0, 180.0);
}

pub fn cable(map: &mut Value, points: Value) {
    let layer = json!({ "id": "piege", "gen": "cable.span",
        "params": { "points": points, "sag_m": 0, "radius_m": 0.012 } });
    map["layers"].as_array_mut().unwrap().push(layer);
}
