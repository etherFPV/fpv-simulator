use drone_params::DroneParams;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const FILES: [&str; 3] = ["physics.toml", "betaflight.txt", "report.json"];

/// Où `drone-hangar` cherche Betaflight sans `--betaflight`.
const BETAFLIGHT: &str = "external/betaflight/obj/main/betaflight_SITL.elf";

/// Dossier de travail, et dossier courant avec un faux Betaflight.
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
        let betaflight = w.0.join(BETAFLIGHT);
        fs::create_dir_all(betaflight.parent().unwrap()).unwrap();
        fs::write(betaflight, "").unwrap();
        w.ok(&["create", "essai", "--from", "generic-5in"]);
        w
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.run_from(&self.0, args)
    }

    fn run_from(&self, folder: &Path, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_drone-hangar"))
            .current_dir(folder)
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
        script(&path, &format!("echo \"$@\" >> arguments\nexit {code}"));
        path.to_str().unwrap().to_owned()
    }

    /// Fausse simulation qui lance `drone-hangar` pendant la première partie du vol.
    fn meanwhile(&self, commands: &str) -> String {
        let path = self.0.join("headless");
        let bin = env!("CARGO_BIN_EXE_drone-hangar");
        let text = format!(
            "case \"$*\" in *faible*) exit 0;; esac\nh() {{ {bin} \"$@\" --workspace {}; }}\n{commands}",
            self.0.display()
        );
        script(&path, &text);
        path.to_str().unwrap().to_owned()
    }

    fn part(&self, id: &str, of: &str, from: &str, to: &str) {
        let text = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../hangar-core/catalog/generic-{of}.toml")),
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
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../hangar-core/catalog/generic-{of}.toml"));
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
    let report: Value = serde_json::from_str(&w.ok(&["report", "essai", "--json"])).unwrap();
    assert_eq!(report["calibrated"], false);
    assert_eq!(report["level"], "verifie_simulation");
}

#[test]
fn stale_validation() {
    let w = Work::new("perime");
    assert_eq!(w.level(), "calcule");
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    let arguments = fs::read_to_string(w.0.join("arguments")).unwrap();
    // Les deux parties, chacune dans son dossier.
    assert_eq!(arguments.lines().count(), 2);
    for part in ["plein", "faible"] {
        let start = format!("complet --partie {part} --drone ");
        let line = arguments.lines().find(|l| l.starts_with(&start)).unwrap();
        assert!(line.contains("built/essai/betaflight.txt"), "{line}");
        assert!(line.contains("built/essai/report.json"), "{line}");
        assert!(
            line.ends_with(&format!("validation/essai/{part}")),
            "{line}"
        );
    }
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
    assert!(w.built("failure.json").exists());
    // Refait à l'identique : l'échec reste su.
    w.ok(&["build", "essai"]);
    assert!(w.built("failure.json").exists());
    // Une réussite l'efface.
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    assert!(!w.built("failure.json").exists());
    // Programme absent, ou qui ne démarre pas : rien n'a volé, la preuve reste.
    let dead = w.0.join("mort");
    fs::write(&dead, "").unwrap();
    fs::write(w.built("temoin"), "").unwrap();
    for bad in ["/absent", dead.to_str().unwrap()] {
        assert_eq!(w.run(&["validate", "essai", "--headless", bad]).0, 1);
        assert_eq!(w.level(), "verifie_simulation", "{bad}");
        // Absent : le dossier n'est même pas refait.
        assert_eq!(w.built("temoin").exists(), bad == "/absent");
        let _ = fs::write(w.built("temoin"), "");
    }
    // Un échec retire une validation plus ancienne.
    assert_eq!(
        w.run(&["validate", "essai", "--headless", &w.headless(1)])
            .0,
        1
    );
    assert_eq!(w.level(), "calcule");
}

/// Comme dans le jeu empaqueté : aucun dépôt autour.
#[test]
fn validate_works_from_anywhere() {
    let w = Work::new("ailleurs");
    let (empty, elf) = (w.0.join("vide"), w.0.join(BETAFLIGHT));
    fs::create_dir(&empty).unwrap();
    // La fausse simulation écrit dans le dossier courant.
    let headless = w.headless(0);
    let args = ["validate", "essai", "--headless", &headless];
    let (code, _, e) = w.run_from(&empty, &args);
    assert!(code == 1 && e.contains("Betaflight introuvable"), "{e}");
    assert!(!empty.join("arguments").exists(), "parti sans Betaflight");
    let elf = elf.to_str().unwrap();
    let (code, _, e) = w.run_from(&empty, &[&args[..], &["--betaflight", elf]].concat());
    assert_eq!(code, 0, "{e}");
    let arguments = fs::read_to_string(empty.join("arguments")).unwrap();
    let wanted = format!("--betaflight {elf} --reseau isole");
    assert_eq!(arguments.matches(&wanted).count(), 2, "{arguments}");
    assert_eq!(w.level(), "verifie_simulation");
}

/// Rien n'a volé : ce n'est ni une réussite, ni un échec du drone.
#[test]
fn a_system_without_isolation_proves_nothing() {
    let w = Work::new("isolation");
    let refused = || {
        let (code, _, e) = w.run(&["validate", "essai", "--headless", &w.headless(4)]);
        assert!(code == 1 && e.contains("ne permet pas"), "{e}");
    };
    refused();
    assert_eq!(w.level(), "calcule");
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    refused();
    assert_eq!(w.level(), "verifie_simulation");
}

/// Comme le vrai : Betaflight garde les réglages qu'il trouve dans son dossier.
#[test]
fn new_settings_are_flown() {
    let w = Work::new("reglages");
    let path = w.0.join("headless");
    script(
        &path,
        "while [ $# -gt 0 ]; do case $1 in --reglages) r=$2;; --dossier) d=$2;; esac; shift; done\n\
         mkdir -p \"$d\"; [ -e \"$d/eeprom.bin\" ] || cp \"$r\" \"$d/eeprom.bin\"",
    );
    let fly = || {
        w.ok(&["validate", "essai", "--headless", path.to_str().unwrap()]);
        ["plein", "faible"]
            .map(|part| fs::read(w.0.join("validation/essai").join(part).join("eeprom.bin")))
            .map(Result::unwrap)
    };
    let first = fly();
    w.part(
        "battery/autre",
        "battery",
        "mass_kg = { v = 0.210",
        "mass_kg = { v = 0.300",
    );
    w.ok(&["edit", "essai", "--base-rev", "1", "battery=battery/autre"]);
    let second = fly();
    let settings = fs::read(w.built("betaflight.txt")).unwrap();
    assert_eq!(second, [settings.clone(), settings]);
    assert_ne!(first, second);
}

#[test]
fn rebuilt_during_the_flight() {
    let w = Work::new("pendant");
    // Même fiche refaite : c'est bien elle qui a volé.
    w.ok(&[
        "validate",
        "essai",
        "--headless",
        &w.meanwhile("h build essai"),
    ]);
    assert_eq!(w.level(), "verifie_simulation");
    // Autre fiche : rien n'est écrit par-dessus, aucune étiquette.
    w.part(
        "battery/autre",
        "battery",
        "capacity_ah = { v = 1.3",
        "capacity_ah = { v = 1.5",
    );
    let change = "h edit essai --base-rev 1 battery=battery/autre && h build essai";
    let (code, _, e) = w.run(&["validate", "essai", "--headless", &w.meanwhile(change)]);
    assert!(code == 1 && e.contains("refait pendant le vol"), "{e}");
    assert!(!w.built("validation.json").exists());
    assert_eq!(w.level(), "calcule");
    let report: Value = serde_json::from_slice(&fs::read(w.built("report.json")).unwrap()).unwrap();
    assert_eq!(report["rev"], 2);
}

/// Deux vols du même drone partageraient leur dossier.
#[test]
fn one_flight_at_a_time() {
    let w = Work::new("double");
    let again = "h validate essai --headless \"$0\" 2> second; true";
    w.ok(&["validate", "essai", "--headless", &w.meanwhile(again)]);
    let second = fs::read_to_string(w.0.join("second")).unwrap();
    assert!(second.contains("déjà en cours"), "{second}");
    assert_eq!(w.level(), "verifie_simulation");
}

#[test]
fn interrupted_build_is_cleaned() {
    let w = Work::new("reste");
    w.ok(&["build", "essai"]);
    let first = w.files();
    // Arrêt entre les deux renommages.
    let all = w.0.join("built");
    fs::rename(all.join("essai"), all.join("essai.old")).unwrap();
    fs::create_dir(all.join("essai.new")).unwrap();
    fs::write(all.join("essai.new/reste.txt"), "coupé").unwrap();
    w.ok(&["build", "essai"]);
    assert_eq!(first, w.files());
    assert!(!w.built("reste.txt").exists());
    assert_eq!(fs::read_dir(all).unwrap().count(), 1);
}

/// Vivant, sans compter un processus mort que personne n'a encore relevé.
fn alive(pid: &str) -> bool {
    let stat = fs::read_to_string(format!("/proc/{}/stat", pid.trim())).unwrap_or_default();
    !stat.is_empty() && !stat.contains(") Z ")
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < limit, "trop long : {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Tué net, il ne peut rien arrêter lui-même.
#[test]
fn no_flight_outlives_a_killed_program() {
    let w = Work::new("tue");
    let path = w.0.join("headless");
    script(&path, "echo $$ > \"pid-$3\"\nexec sleep 60");
    let mut hangar = Command::new(env!("CARGO_BIN_EXE_drone-hangar"))
        .current_dir(&w.0)
        .args(["validate", "essai", "--workspace"])
        .arg(&w.0)
        .arg("--headless")
        .arg(&path)
        .spawn()
        .unwrap();
    let pids = ["pid-plein", "pid-faible"].map(|f| w.0.join(f));
    let read = |p: &PathBuf| fs::read_to_string(p).unwrap_or_default();
    wait("départ des vols", || {
        pids.iter().all(|p| read(p).ends_with('\n'))
    });
    let pids = pids.map(|p| read(&p));
    assert!(pids.iter().all(|p| alive(p)));
    hangar.kill().unwrap();
    hangar.wait().unwrap();
    let flying = || pids.iter().any(|p| alive(p));
    let limit = Instant::now() + Duration::from_secs(2);
    while flying() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    let left = flying();
    for pid in pids.iter().filter(|p| alive(p)) {
        let _ = Command::new("kill").arg(pid.trim()).status();
    }
    assert!(!left, "un vol continue seul");
}

#[test]
fn only_a_flown_drone_is_published() {
    let w = Work::new("publie");
    let publish =
        |base: &str, version: &str| w.run(&["publish", "essai", version, "--base-rev", base]);
    w.ok(&["build", "essai"]);
    assert_eq!(publish("1", "1.0.0").0, 1);
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    for bad in ["1.0", "../1", "1.0.0/x", "01.0.0", "1.0.0.0"] {
        assert_eq!(publish("1", bad).0, 1, "{bad}");
    }
    assert!(!w.0.join("published").exists());
    let (code, _, e) = publish("1", "1.0.0");
    assert_eq!(code, 0, "{e}");
    let dir = w.0.join("published/essai/1.0.0");
    let first = fs::read(dir.join("physics.toml")).unwrap();
    assert_eq!(first, fs::read(w.built("physics.toml")).unwrap());
    assert!(dir.join("validation.json").exists());
    assert_eq!(publish("1", "1.0.0").0, 0);

    w.part(
        "battery/autre",
        "battery",
        "capacity_ah = { v = 1.3",
        "capacity_ah = { v = 1.5",
    );
    w.ok(&["edit", "essai", "--base-rev", "1", "battery=battery/autre"]);
    assert_eq!(publish("1", "1.0.1").0, 1);
    assert_eq!(publish("2", "1.0.1").0, 1);
    w.ok(&["validate", "essai", "--headless", &w.headless(0)]);
    assert_eq!(publish("2", "1.0.0").0, 1);
    assert_eq!(first, fs::read(dir.join("physics.toml")).unwrap());
    assert_eq!(publish("2", "1.0.1").0, 0);
    assert_eq!(
        fs::read_dir(w.0.join("published/essai")).unwrap().count(),
        2
    );
}
