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
    let before = mass(&w.json(&["report", "essai"]));
    // Un nom pris depuis par le programme : sa pièce reste, l'autre est signalée.
    w.battery("intrus.toml", "battery/generic", 0.001);
    let (code, _, warning) = w.run(&["parts"]);
    assert!(code == 0 && warning.contains("intrus.toml"), "{warning}");
    assert_eq!(mass(&w.json(&["report", "essai"])), before);
    // Deux pièces d'ici au même nom : ni l'une ni l'autre, et le reste marche.
    w.battery("double.toml", "battery/grosse", 0.001);
    w.battery("triple.toml", "battery/grosse", 0.001);
    let (_, out, _) = w.run(&["parts"]);
    assert!(
        out.contains("battery/generic") && !out.contains("battery/grosse"),
        "{out}"
    );
    let e = w.refused(&["edit", "essai", "--base-rev", "1", "battery=battery/grosse"]);
    assert!(
        e.contains("grosse.toml") && e.contains("double.toml"),
        "{e}"
    );
    assert_eq!(mass(&w.json(&["report", "essai"])), before);
}

#[test]
fn a_broken_part_does_not_hide_the_others() {
    let w = Work::with_drone("broken");
    w.json(&["edit", "essai", "--base-rev", "1", "battery=battery/grosse"]);
    w.json(&["create", "sain", "--from", "generic-5in"]);
    // Valeur devenue impossible, puis fichier illisible.
    w.battery("grosse.toml", "battery/grosse", -1.0);
    fs::write(w.0.join("catalog/vide.toml"), "???").unwrap();
    // Au nom d'une pièce du programme : ignorée, sans la bloquer.
    w.battery("livree.toml", "battery/generic", -1.0);
    let (code, out, warning) = w.run(&["parts"]);
    assert_eq!(code, 0, "{warning}");
    assert!(
        out.contains("battery/generic") && !out.contains("battery/grosse"),
        "{out}"
    );
    for word in [
        "grosse.toml",
        "battery/grosse",
        "mass_kg",
        "vide.toml",
        "livree.toml",
    ] {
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

/// Banc du moteur générique présenté comme publié ; un second banc du même couple, dont la
/// poussée à plein gaz est multipliée par `wrong`.
fn published(w: &Work, wrong: f64) {
    let text = include_str!("../../hangar-core/catalog/generic-motor.toml");
    let text = text.replace("motor/generic", "motor/essai");
    let (head, rest) = text.split_once("[[bench]]").unwrap();
    let (bench, source) = rest.split_once("[sources.invente]").unwrap();
    let bench = format!("[[bench]]{bench}").replace("\"suppose\"", "\"publie_mesure\"");
    let last = "[1.0, 23.40, 38.67, 16.263, 31236]";
    assert!(bench.contains(last));
    let full = format!("[1.0, 23.40, 38.67, {}, 31236]", 16.263 * wrong);
    let second = bench.replace(last, &full);
    let text = format!("{head}{bench}{second}[sources.invente]{source}");
    fs::write(w.0.join("catalog/moteur.toml"), text).unwrap();
}

#[test]
fn bench_names_the_wrong_line() {
    let w = Work::new("banc");
    published(&w, 1.09);
    let (code, out, e) = w.run(&["bench"]);
    assert_eq!(code, 1, "{out}{e}");
    let failed = out.lines().skip_while(|l| !l.contains("RATÉ")).take(2);
    let failed = failed.collect::<Vec<_>>().join("\n");
    for word in ["Poussée, plein gaz", "motor/essai", "prop/generic", "100 %"] {
        assert!(failed.contains(word), "{failed}");
    }
    assert_eq!(out.matches("RATÉ").count(), 1, "{out}");
    assert!(
        out.contains("TENU, en partie par construction  Régime, plein gaz"),
        "{out}"
    );
    let (code, out, _) = w.run(&["bench", "--json"]);
    let json: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((code, &json["passed"]), (1, &Value::Bool(false)));

    published(&w, 1.07);
    let (code, out, e) = w.run(&["bench"]);
    assert_eq!(code, 0, "{out}{e}");
}

#[test]
fn bench_without_published_data_is_incomplete() {
    let (code, out, _) = Work::new("sans-banc").run(&["bench"]);
    assert_eq!(code, 3);
    assert!(out.contains("INCOMPLET : aucun banc publié"), "{out}");
}

#[test]
fn report_tells_how_it_flies() {
    let w = Work::with_drone("vol");
    let r = &w.json(&["report", "essai"])["flight"];
    let number = |v: &Value| v.as_f64().unwrap();
    assert!(number(&r["thrust_to_weight"]) > 1.5);
    let hover = number(&r["hover_command"]);
    assert!((0.1..0.7).contains(&hover));
    // La commande réelle de l'ESC est mal connue à bas gaz : une fourchette, pas un chiffre.
    let [low, high] = ["hover_command_low", "hover_command_high"].map(|k| number(&r[k]));
    assert!(
        low < hover - 0.12 && high > 1.05 * hover,
        "{low} {hover} {high}"
    );
    let (_, out, _) = w.run(&["report", "essai"]);
    assert!(out.contains("commande de l'ESC mal connue"), "{out}");
    assert!(number(&r["max_current_a"]) > 50.0);
    for profile in ["hover", "cruise", "freestyle", "race"] {
        let t = &r["endurance_s"][profile];
        let [a, b, c] = ["p05", "p50", "p95"].map(|k| number(&t[k]));
        assert!(0.0 < a && a < b && b < c, "{profile} : {t}");
    }
    assert_eq!(r["refusals"], serde_json::json!([]));

    // Quatre moteurs à 4 éléments sous une batterie de 6 : refus nommé, avec une solution.
    let text = include_str!("../../hangar-core/catalog/generic-motor.toml");
    let text = text
        .replace("motor/generic", "motor/quatre")
        .replace("max_cells = { v = 6", "max_cells = { v = 4");
    fs::write(w.0.join("catalog/quatre.toml"), text).unwrap();
    let r = w.json(&["edit", "essai", "--base-rev", "1", "motor=motor/quatre"]);
    let refusal = &r["flight"]["refusals"][0];
    assert_eq!(refusal["code"], "VOLTAGE");
    assert_eq!(refusal["suggest"], "motor/generic");
    let (_, out, _) = w.run(&["report", "essai"]);
    assert!(
        out.contains("REFUS") && out.contains("Essayer motor/generic"),
        "{out}"
    );

    // Pièce sans capacité : la masse reste lisible, le vol non, et la raison est donnée.
    let r = w.json(&["edit", "essai", "--base-rev", "2", "battery=battery/grosse"]);
    assert!(r["flight"].is_null() && mass(&r) > 0.5);
    assert!(r["no_flight"].as_str().unwrap().contains("battery/grosse"));
}

#[test]
fn too_heavy_has_no_duration() {
    let w = Work::with_drone("lourd");
    let text = include_str!("../../hangar-core/catalog/generic-payload.toml");
    let text = text.replace("payload/generic", "payload/lourde");
    let text = text.replace("mass_kg = { v = 0.120", "mass_kg = { v = 12");
    fs::write(w.0.join("catalog/lourde.toml"), text).unwrap();
    let r = w.json(&["edit", "essai", "--base-rev", "1", "payload=payload/lourde"]);
    assert!(
        r["flight"].is_object() && r["flight"]["endurance_s"].is_null(),
        "{r}"
    );
    let (_, out, _) = w.run(&["report", "essai"]);
    assert!(out.contains("aucune durée, trop lourd pour voler"), "{out}");
}

/// Chaque pièce de rechange se monte sur le modèle livré, et se sent dans le bon sens.
#[test]
fn each_spare_has_an_effect() {
    let w = Work::new("rechange");
    w.json(&["create", "essai", "--from", "generic-5in"]);
    let of = |r: &Value| {
        let f = &r["flight"];
        let hover = f["endurance_s"]["hover"]["p50"].as_f64().unwrap();
        (mass(r), f["thrust_to_weight"].as_f64().unwrap(), hover)
    };
    let (kg, thrust, hover) = of(&w.json(&["report", "essai"]));
    let tried = |change: &str| {
        let r = w.json(&["edit", "essai", "--base-rev", "1", change, "--dry-run"]);
        assert_eq!(r["flight"]["refusals"], serde_json::json!([]), "{change}");
        of(&r)
    };
    for (size, more) in [("1100", false), ("1480", true), ("2200", true)] {
        let t = tried(&format!("battery=battery/generic-{size}"));
        // Un vrai écart, pas un arrondi ni une pièce identique.
        for ratio in [t.0 / kg, t.2 / hover] {
            let seen = if more { ratio > 1.01 } else { ratio < 0.99 };
            assert!(seen, "{size} : {ratio}, {t:?}");
        }
    }
    for (change, more) in [
        ("motor=motor/generic-1700", false),
        ("motor=motor/generic-2000", true),
        ("prop=prop/generic-94", false),
        ("prop=prop/generic-122", true),
    ] {
        // Un vrai écart, pas un arrondi.
        let ratio = tried(change).1 / thrust;
        let seen = if more { ratio > 1.01 } else { ratio < 0.99 };
        assert!(seen, "{change} : {ratio}");
    }
}

/// Aucune mesure derrière les pièces livrées : aucune ne doit le laisser croire.
#[test]
fn every_public_part_is_supposed() {
    let parts = Work::new("suppose").json(&["parts"]);
    let parts = parts.as_array().unwrap();
    assert!(parts.len() > 10);
    for p in parts {
        let (part, id) = (&p["part"], &p["part"]["id"]);
        let params = part["params"].as_object().unwrap().values();
        let benches = part["bench"].as_array().into_iter().flatten();
        for v in params.chain(benches) {
            assert_eq!(v["src"], "suppose", "{id} : {v}");
        }
    }
}
