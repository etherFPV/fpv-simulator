use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Dossier de travail hors du dépôt, sinon refusé.
struct Work(PathBuf);

impl Work {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("drone-hangar-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("catalog")).unwrap();
        Self(dir)
    }

    /// Code de retour, sortie et message.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_drone-hangar"))
            .args(args)
            .arg("--workspace")
            .arg(&self.0)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    }

    fn json(&self, args: &[&str]) -> Value {
        let (code, out, e) = self.run(&[args, &["--json"]].concat());
        assert_eq!(code, 0, "{args:?} : {e}");
        serde_json::from_str(&out).unwrap()
    }

    fn refused(&self, args: &[&str]) -> String {
        let (code, _, e) = self.run(args);
        assert_eq!(code, 1, "{args:?} : {e}");
        e
    }

    fn battery(&self, file: &str, id: &str, kg: f64) {
        let text = format!(
            "schema = 1\nid = \"{id}\"\nkind = \"battery\"\n\
             [params]\nmass_kg = {{ v = {kg}, src = \"suppose\", sigma = 0.1 }}\n\
             [shape]\nkind = \"box\"\nsize_m = [0.08, 0.04, 0.04]\n"
        );
        fs::write(self.0.join("catalog").join(file), text).unwrap();
    }

    fn with_drone(name: &str) -> Self {
        let w = Self::new(name);
        w.battery("grosse.toml", "battery/grosse", 0.305);
        assert_eq!(w.run(&["create", "essai", "--from", "generic-5in"]).0, 0);
        w
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mass(report: &Value) -> f64 {
    report["mass_kg"]["v"].as_f64().unwrap()
}

#[test]
fn create_edit_report() {
    let w = Work::with_drone("report");
    let before = w.json(&["report", "essai"]);
    let dry = [
        "edit",
        "essai",
        "--base-rev",
        "1",
        "battery=battery/grosse",
        "--dry-run",
    ];
    let tried = w.json(&dry);
    assert_eq!(w.json(&["report", "essai"])["rev"], 1);
    w.json(&dry[..5]);
    let after = w.json(&["report", "essai"]);
    assert_eq!((&before["rev"], &after["rev"]), (&1.into(), &2.into()));
    assert!((mass(&after) - mass(&before) - 0.095).abs() < 1e-12);
    assert_eq!(tried["sheet_blake3"], after["sheet_blake3"]);
    // Batterie au-dessus du châssis : plus lourde, elle monte le centre de gravité.
    let up = |r: &Value| r["cg_m"]["v"][2].as_f64().unwrap();
    assert!(up(&after) > up(&before));
    assert_eq!(
        mass(&w.json(&["report", "essai", "--rev", "1"])),
        mass(&before)
    );

    // `motor` change les quatre.
    let e = w.refused(&["edit", "essai", "--base-rev", "2", "motor=prop/generic"]);
    assert!(e.contains("motor."), "{e}");
    w.json(&["create", "autre", "--from", "generic-5in"]);
    let gap = w.json(&["compare", "autre", "essai"]);
    assert!((gap["difference"]["mass_kg"].as_f64().unwrap() - 0.095).abs() < 1e-12);
    assert_eq!(gap["difference"]["parts"][0]["slot"], "battery");
    let (_, list, _) = w.run(&["list"]);
    assert_eq!(
        list,
        "autre  1  5 pouces générique\nessai  2  5 pouces générique\n"
    );
}

#[test]
fn every_line_is_labelled() {
    let w = Work::with_drone("labels");
    let (_, out, _) = w.run(&["report", "essai"]);
    let mut lines = out.lines();
    assert!(lines.next().unwrap().contains("NON CALÉ"), "{out}");
    let rest: Vec<_> = lines.collect();
    assert!(rest.len() > 15, "{out}");
    for line in rest {
        assert!(line.contains("[suppose"), "sans étiquette : {line}");
    }
}

#[test]
fn edit_conflict() {
    let w = Work::with_drone("conflict");
    w.json(&["edit", "essai", "--base-rev", "1", "battery=battery/grosse"]);
    let late = [
        "edit",
        "essai",
        "--base-rev",
        "1",
        "battery=battery/generic",
    ];
    for extra in [&[][..], &["--dry-run"]] {
        let e = w.refused(&[&late, extra].concat());
        assert!(e.contains("dernière révision est 2"), "{e}");
    }
    assert_eq!(w.json(&["report", "essai"])["rev"], 2);
}

#[test]
fn edit_is_atomic() {
    let w = Work::with_drone("atomic");
    let good = "battery=battery/grosse";
    for bad in [
        "esc=esc/inconnu",
        "ailes=esc/generic",
        "esc=fc/generic",
        "esc=../x",
    ] {
        w.refused(&["edit", "essai", "--base-rev", "1", good, bad]);
    }
    assert_eq!(
        w.run(&["edit", "essai", "--base-rev", "1", good, "esc"]).0,
        2
    );
    assert_eq!(w.run(&["edit", "essai", good]).0, 2);
    let r = w.json(&["report", "essai"]);
    assert_eq!(r["rev"], 1);
    assert_eq!(r["parts"][0]["part"], "battery/generic");
}

#[test]
fn local_part_cannot_shadow() {
    let w = Work::with_drone("shadow");
    w.battery("intrus.toml", "battery/generic", 0.001);
    assert!(w.refused(&["parts"]).contains("intrus.toml"));
    fs::remove_file(w.0.join("catalog/intrus.toml")).unwrap();
    w.battery("double.toml", "battery/grosse", 0.001);
    let e = w.refused(&["report", "essai"]);
    assert!(
        e.contains("grosse.toml") && e.contains("double.toml"),
        "{e}"
    );
}

#[test]
fn a_broken_part_does_not_hide_the_others() {
    let w = Work::with_drone("broken");
    w.json(&["edit", "essai", "--base-rev", "1", "battery=battery/grosse"]);
    w.json(&["create", "sain", "--from", "generic-5in"]);
    // Valeur devenue impossible, puis fichier illisible.
    w.battery("grosse.toml", "battery/grosse", -1.0);
    fs::write(w.0.join("catalog/vide.toml"), "???").unwrap();
    let (code, out, warning) = w.run(&["parts"]);
    assert_eq!(code, 0, "{warning}");
    assert!(
        out.contains("battery/generic") && !out.contains("battery/grosse"),
        "{out}"
    );
    for word in ["grosse.toml", "battery/grosse", "mass_kg", "vide.toml"] {
        assert!(warning.contains(word), "{word} : {warning}");
    }
    w.json(&["report", "sain"]);
    let e = w.refused(&["report", "essai"]);
    let last = e.lines().last().unwrap();
    assert!(
        last.contains("battery/grosse") && last.contains("abîmée"),
        "{e}"
    );
}

#[test]
fn bad_ids() {
    let w = Work::new("ids");
    let long = "a".repeat(65);
    for id in ["A", "a.b", "../x", "", "-a", &long] {
        w.refused(&["create", id, "--from", "generic-5in"]);
        w.refused(&["report", id]);
    }
    w.refused(&["create", "bon", "--from", "inconnu"]);
    assert_eq!(fs::read_dir(w.0.join("drones")).unwrap().count(), 0);
    assert_eq!(w.json(&["list"]).as_array().unwrap().len(), 0);
}
