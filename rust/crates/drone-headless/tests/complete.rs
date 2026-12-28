//! Le contrôle d'un drone composé compare le vol à un calcul sans vent.
use std::process::Command;

#[test]
fn the_check_of_a_built_drone_refuses_wind() {
    let out = Command::new(env!("CARGO_BIN_EXE_drone-headless"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
        .args(["complet", "--partie", "plein", "--meteo", "absente.toml"])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && said.contains("sans vent"),
        "{said}"
    );
}
