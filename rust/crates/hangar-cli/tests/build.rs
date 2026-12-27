use drone_params::DroneParams;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const FILES: [&str; 3] = ["physics.toml", "betaflight.txt", "report.json"];

/// Dossier de travail, et dossier courant avec un faux `scripts/isoler.sh`.
struct Work(PathBuf);

fn script(path: &Path, text: &str) {
    fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Work {
    fn new(name: &str) -> Self {
        let w = Self(std::env::temp_dir().join(format!("hangar-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&w.0);
        fs::create_dir_all(w.0.join("catalog")).unwrap();
        fs::create_dir_all(w.0.join("scripts")).unwrap();
        script(&w.0.join("scripts/isoler.sh"), "exec \"$@\"");
        w.ok(&["create", "essai", "--from", "generic-5in"]);
        w
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_drone-hangar"))
            .current_dir(&self.0)
            .args(args)
            .arg("--workspace")
            .arg(&self.0)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, out, e) = self.run(args);
        assert_eq!(code, 0, "{args:?} : {out}{e}");
        out
    }

    fn built(&self, file: &str) -> PathBuf {
        self.0.join("built/essai").join(file)
    }

    fn files(&self) -> Vec<Vec<u8>> {
        FILES
            .iter()
            .map(|f| fs::read(self.built(f)).unwrap())
            .collect()
    }

    fn level(&self) -> String {
        let text = self.ok(&["report", "essai", "--json"]);
        let v: Value = serde_json::from_str(&text).unwrap();
        v["level"].as_str().unwrap().to_owned()
    }

    /// Fausse simulation : garde ses arguments, puis rend ce code.
    fn headless(&self, code: u8) -> String {
        let path = self.0.join("headless");
        script(&path, &format!("echo \"$@\" > arguments\nexit {code}"));
        path.to_str().unwrap().to_owned()
    }

    fn part(&self, id: &str, of: &str, from: &str, to: &str) {
        let text = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("catalog/generic-{of}.toml")),
        )
        .unwrap();
        assert!(text.contains(from));
        let text = text.replace(&format!("{of}/generic"), id).replace(from, to);
        let file = format!("catalog/{}.toml", id.replace('/', "-"));
        fs::write(self.0.join(file), text).unwrap();
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn same_sheet_same_bytes() {
    let w = Work::new("octets");
    w.ok(&["build", "essai"]);
    let first = w.files();
    fs::write(w.built("reste.txt"), "ancien").unwrap();
    w.ok(&["build", "essai"]);
    assert_eq!(first, w.files());
    // Remplacé en entier, sans dossier de travail oublié.
    assert!(!w.built("reste.txt").exists());
    assert_eq!(fs::read_dir(w.0.join("built")).unwrap().count(), 1);

    let report: Value = serde_json::from_slice(&first[2]).unwrap();
    assert_eq!(
        (&report["id"], &report["rev"]),
        (&"local/essai".into(), &1.into())
    );
    assert_eq!(
        (&report["level"], &report["calibrated"]),
        (&"calcule".into(), &false.into())
    );
    let f = &report["flight"];
    assert_eq!(f["cells"], 6);
    assert!(f["fields"]["prop.a.kf_n_s2"]["src"].is_string());
    assert!(f["constants"].as_array().unwrap().len() > 5);
}

#[test]
fn built_file_is_accepted() {
    let w = Work::new("fiche");
    w.ok(&["build", "essai"]);
    let text = fs::read_to_string(w.built("physics.toml")).unwrap();
    let p = DroneParams::from_toml(&text).unwrap();
    let report: Value = serde_json::from_slice(&fs::read(w.built("report.json")).unwrap()).unwrap();
    assert_eq!(report["flight"]["params_blake3"], p.identity.params_blake3);
    assert_eq!(
        (p.identity.drone_id.as_str(), p.identity.drone_rev),
        ("local/essai", 1)
    );
    let line = text.lines().find(|l| l.starts_with("mass_kg")).unwrap();
    assert!(DroneParams::from_toml(&text.replace(line, "mass_kg = 0.5")).is_err());
}

#[test]
fn refused_build_keeps_the_last_one() {
    let w = Work::new("refus");
    w.ok(&["build", "essai"]);
    let first = w.files();
    // Moteurs prévus pour 4 éléments sous une batterie de 6.
    w.part(
        "motor/quatre",
        "motor",
        "max_cells = { v = 6",
        "max_cells = { v = 4",
    );
    w.ok(&["edit", "essai", "--base-rev", "1", "motor=motor/quatre"]);
    let (code, _, e) = w.run(&["build", "essai"]);
    assert_eq!(code, 1);
    assert!(e.contains("trop d'éléments"), "{e}");
    // Donnée indispensable absente.
    let line = "capacity_ah = { v = 1.3, src = \"suppose\", sigma = 0.05 }\n";
    w.part("battery/vide", "battery", line, "");
    w.ok(&[
        "edit",
        "essai",
        "--base-rev",
        "2",
        "battery=battery/vide",
        "motor=motor/generic",
    ]);
    let (code, _, e) = w.run(&["build", "essai"]);
    assert!(code == 1 && e.contains("capacity_ah"), "{e}");
    assert_eq!(first, w.files());
}

/// Toutes les valeurs publiées : un drone composé reste non calé.
#[test]
fn never_calibrated() {
    let w = Work::new("cale");
    for of in [
        "battery", "camera", "esc", "fc", "frame", "motor", "payload", "prop", "receiver",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("catalog/generic-{of}.toml"));
        let mut text = fs::read_to_string(path).unwrap();
        text = text.replace(
            "src = \"suppose\", sigma",
            "src = \"publie_mesure\", ref = \"s\", sigma",
        );
        text = text.replace("src = \"suppose\"\n", "src = \"publie_mesure\"\n");
        text = text.replace("/generic\"", "/publie\"");
        text += "\n[sources.s]\nurl = \"u\"\ndate = \"d\"\nlicense = \"l\"\n";
        fs::write(w.0.join(format!("catalog/{of}.toml")), text).unwrap();
    }
    let slots = [
        "battery", "camera", "esc", "fc", "frame", "motor", "payload", "prop", "receiver",
    ];
    let changes: Vec<_> = slots.iter().map(|s| format!("{s}={s}/publie")).collect();
    let mut args = vec!["edit", "essai", "--base-rev", "1"];
    args.extend(changes.iter().map(String::as_str));
    w.ok(&args);
    w.ok(&["build", "essai"]);
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    let report: Value = serde_json::from_slice(&fs::read(w.built("report.json")).unwrap()).unwrap();
    assert_eq!(report["calibrated"], false);
    assert_eq!(report["level"], "verifie_simulation");
}

#[test]
fn stale_validation() {
    let w = Work::new("perime");
    assert_eq!(w.level(), "calcule");
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    let arguments = fs::read_to_string(w.0.join("arguments")).unwrap();
    assert!(arguments.starts_with("complet --drone "), "{arguments}");
    assert!(
        arguments.contains("built/essai/betaflight.txt"),
        "{arguments}"
    );
    assert_eq!(w.level(), "verifie_simulation");
    assert!(w.ok(&["report", "essai"]).contains("Vol simulé réussi"));
    // Même fiche refaite : le vol reste valable.
    w.ok(&["build", "essai"]);
    assert_eq!(w.level(), "verifie_simulation");
    // Batterie changée : il ne l'est plus, avant comme après production.
    w.part(
        "battery/autre",
        "battery",
        "capacity_ah = { v = 1.3",
        "capacity_ah = { v = 1.5",
    );
    w.ok(&["edit", "essai", "--base-rev", "1", "battery=battery/autre"]);
    assert_eq!(w.level(), "calcule");
    w.ok(&["build", "essai"]);
    assert_eq!(w.level(), "calcule");
    assert!(!w.built("validation.json").exists());
}

#[test]
fn failed_flight() {
    let w = Work::new("echec");
    let (code, _, e) = w.run(&["validate", "essai", "--headless", &w.headless(1)]);
    assert_eq!(code, 1, "{e}");
    assert!(!w.built("validation.json").exists());
    assert_eq!(w.level(), "calcule");
    // Un échec retire une validation plus ancienne.
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    assert_eq!(
        w.run(&["validate", "essai", "--headless", &w.headless(1)])
            .0,
        1
    );
    assert_eq!(w.level(), "calcule");
}
