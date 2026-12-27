//! Une carte de vol libre n'a pas de parcours : la commande qui en vole un la refuse, sans panique.
use std::process::Command;

#[test]
fn a_free_flight_map_has_no_course_to_fly() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let ring = std::fs::read_to_string(format!("{root}/maps/tests/anneau-10.json")).unwrap();
    let mut map: serde_json::Value = serde_json::from_str(&ring).unwrap();
    map["course"]["laps"] = 0.into();
    map["course"]["passes"] = serde_json::json!([]);
    let file = std::env::temp_dir().join(format!("vol-libre-{}.json", std::process::id()));
    std::fs::write(&file, map.to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_drone-headless"))
        .current_dir(root)
        .arg("parcours")
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_file(&file).unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && said.contains("vol libre"),
        "{said}"
    );
}
