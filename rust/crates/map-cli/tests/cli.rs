use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RING: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../maps/tests/anneau-10.json"
);

const DRONE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
);

struct Work(PathBuf);

impl Work {
    /// Hors du dépôt, sinon refusé.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("drone-map-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// Sortie, ou message d'erreur.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(env!("CARGO_BIN_EXE_drone-map"))
            .args(args)
            .arg("--workspace")
            .arg(&self.0)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap().trim_end().to_owned();
        if out.status.success() {
            Ok(text(out.stdout))
        } else {
            Err(text(out.stderr))
        }
    }

    fn refused(&self, args: &[&str], code: &str) {
        let e = self.run(args).unwrap_err();
        assert!(e.starts_with(&format!("{code} : ")), "{args:?} : {e}");
    }

    /// Identifiant et dossier de la carte générée.
    fn generate(&self, args: &[&str]) -> (String, PathBuf) {
        let out = self.run(&[&["generate", "a"], args].concat()).unwrap();
        let (id, dir) = out.split_once('\t').unwrap();
        (id.into(), dir.into())
    }

    /// Document modifié, prêt pour `put`.
    fn edited(&self, change: impl FnOnce(&mut Value)) -> String {
        let mut d = serde_json::from_str(&self.run(&["get", "a"]).unwrap()).unwrap();
        change(&mut d);
        let path = self.0.join("edite.json");
        fs::write(&path, d.to_string()).unwrap();
        path.to_str().unwrap().into()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().into(), fs::read(e.path()).unwrap()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_map_is_created_generated_twice_and_published() {
    let (w, other) = (Work::new("publier"), Work::new("autre"));
    for w in [&w, &other] {
        assert_eq!(w.run(&["create", "a", RING]).unwrap(), "1");
    }
    let (build, dir) = w.generate(&[]);
    let (again, elsewhere) = other.generate(&[]);
    assert_eq!(build, again);
    assert_eq!(files(&dir), files(&elsewhere));

    let (preview, _) = w.generate(&["--apercu"]);
    w.refused(&["publish", "a", "1.0.0", "--build", &preview], "NOT_FINAL");
    w.refused(&["publish", "a", "../1", "--build", &build], "INVALID_OP");
    let published = w
        .run(&["publish", "a", "1.0.0", "--build", &build])
        .unwrap();
    assert_eq!(
        w.run(&["publish", "a", "1.0.0", "--build", &build])
            .unwrap(),
        published
    );
    let seen = w.run(&["verify", &published]).unwrap();
    assert!(
        seen.contains("10 passages par tour, parcours non contrôlé"),
        "{seen}"
    );

    // Un autre contenu demande un autre numéro ; l'ancien paquet reste.
    let edited = w.edited(|d| d["course"]["laps"] = 5.into());
    assert_eq!(w.run(&["put", "a", &edited, "--base", "1"]).unwrap(), "2");
    w.refused(&["publish", "a", "1.0.1", "--build", &build], "STALE_BUILD");
    let (second, _) = w.generate(&[]);
    w.refused(
        &["publish", "a", "1.0.0", "--build", &second],
        "VERSION_EXISTS",
    );
    w.run(&["publish", "a", "1.0.1", "--build", &second])
        .unwrap();
    w.run(&["verify", &published]).unwrap();
}

/// Le contenu livré porte le nom de son extension ; personne ne se fait passer pour `local`.
#[test]
fn a_map_is_published_for_an_extension() {
    let w = Work::new("extension");
    w.run(&["create", "a", RING]).unwrap();
    let (build, _) = w.generate(&[]);
    let publish = |version: &str, extension: &str| {
        let args = ["publish", "a", version, "--build", &build];
        w.run(&[&args[..], &["--extension", extension]].concat())
    };
    for bad in ["local", "Mars", "x/y"] {
        let e = publish("1.0.0", bad).unwrap_err();
        assert!(e.starts_with("INVALID_OP : "), "{bad} : {e}");
    }
    let dir = publish("1.0.0", "etherfpv.essai").unwrap();
    let seen = w.run(&["verify", &dir]).unwrap();
    assert!(seen.starts_with("etherfpv.essai/a 1.0.0 : "), "{seen}");
    let alone = ["publish", "a", "1.0.1", "--build", &build];
    let dir = w.run(&alone).unwrap();
    let seen = w.run(&["verify", &dir]).unwrap();
    assert!(seen.starts_with("local/a 1.0.1 : "), "{seen}");
}

#[test]
fn a_stale_or_foreign_edit_changes_nothing() {
    let w = Work::new("conflit");
    w.run(&["create", "a"]).unwrap();
    let edited = w.edited(|d| d["name"] = "Deux".into());
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    w.refused(&["put", "a", &edited, "--base", "1"], "REV_CONFLICT");
    w.refused(&["put", "a", RING, "--base", "2"], "INVALID_OP");
    w.refused(&["get", "b"], "NOT_FOUND");
    assert_eq!(w.run(&["list"]).unwrap(), "a\t2");
}

/// Une mise à jour du générateur ne bloque pas les cartes anciennes.
#[test]
fn an_old_map_is_updated_on_request() {
    let w = Work::new("moteur");
    w.run(&["create", "a"]).unwrap();
    let edited = w.edited(|d| d["engine"] = "0.1.0".into());
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    w.refused(&["generate", "a"], "ENGINE_MISMATCH");
    assert_eq!(w.run(&["engine-update", "a", "--base", "2"]).unwrap(), "3");
    w.generate(&[]);
}

/// Un dossier copié à la main garde l'ancien nom dans son document.
#[test]
fn a_copied_folder_never_changes_the_original() {
    let w = Work::new("copie");
    w.run(&["create", "a"]).unwrap();
    let maps = w.0.join("maps");
    fs::create_dir_all(maps.join("b/rev")).unwrap();
    fs::copy(
        maps.join("a/rev/000001.json"),
        maps.join("b/rev/000001.json"),
    )
    .unwrap();
    w.refused(&["engine-update", "b", "--base", "1"], "INVALID_OP");
    w.refused(&["generate", "b"], "INVALID_OP");
    assert_eq!(w.run(&["list"]).unwrap(), "a\t1\nb\t1");
}

/// Un nom ancien, avec une majuscule, reste lisible mais ne sort plus du dossier de travail.
#[test]
fn an_old_name_with_capitals_is_still_read() {
    let w = Work::new("majuscule");
    w.refused(&["create", "Bando"], "INVALID_OP");
    w.run(&["create", "a"]).unwrap();
    let maps = w.0.join("maps");
    let text = fs::read_to_string(maps.join("a/rev/000001.json")).unwrap();
    fs::create_dir_all(maps.join("Bando/rev")).unwrap();
    let old = text.replacen("\"id\": \"a\"", "\"id\": \"Bando\"", 1);
    assert_ne!(old, text);
    fs::write(maps.join("Bando/rev/000001.json"), &old).unwrap();
    assert_eq!(w.run(&["list"]).unwrap(), "Bando\t1\na\t1");
    let document = w.run(&["get", "Bando"]).unwrap();
    assert!(document.contains("Bando"));
    w.refused(&["generate", "Bando"], "INVALID_OP");
    let publish = ["publish", "Bando", "1.0.0", "--build", "b"];
    w.refused(&publish, "INVALID_OP");
    // La solution annoncée par le message.
    let copy = w.0.join("copie.json");
    fs::write(&copy, document).unwrap();
    w.run(&["create", "bando", copy.to_str().unwrap()]).unwrap();
    w.run(&["generate", "bando"]).unwrap();
}

/// Une carte générée se refait ; une carte publiée, jamais.
#[test]
fn a_damaged_build_is_made_again() {
    let w = Work::new("abime");
    w.run(&["create", "a", RING]).unwrap();
    let (build, dir) = w.generate(&[]);
    let good = files(&dir);
    fs::write(dir.join("course.json"), "{}").unwrap();
    assert_eq!(w.generate(&[]), (build.clone(), dir.clone()));
    assert_eq!(files(&dir), good);

    let publish = ["publish", "a", "1.0.0", "--build", &build];
    let published = w.run(&publish).unwrap();
    fs::write(Path::new(&published).join("course.json"), "{}").unwrap();
    w.refused(&publish, "VERSION_EXISTS");
}

/// Un lien enverrait les cartes hors du dossier de travail, peut-être dans un dépôt publié.
#[test]
fn linked_folders_are_refused() {
    let (w, outside) = (Work::new("lien"), Work::new("dehors"));
    w.run(&["create", "a", RING]).unwrap();
    let (build, _) = w.generate(&[]);
    let cache = w.0.join("maps/.cache");
    fs::remove_dir_all(&cache).unwrap();
    for (link, args) in [
        (cache, vec!["generate", "a"]),
        (
            w.0.join("maps/a/published"),
            vec!["publish", "a", "1.0.0", "--build", &build],
        ),
        (w.0.join("maps"), vec!["list"]),
    ] {
        if link.exists() {
            fs::rename(&link, w.0.join("ailleurs")).unwrap();
        }
        std::os::unix::fs::symlink(&outside.0, link).unwrap();
        w.refused(&args, "UNSAFE_FOLDER");
    }
    assert_eq!(files(&outside.0), []);
}

#[test]
fn an_option_without_effect_is_refused() {
    let w = Work::new("options");
    w.run(&["create", "a", RING]).unwrap();
    let (build, _) = w.generate(&[]);
    w.refused(&["list", "--rev", "1"], "USAGE");
    w.refused(&["get", "a", "--base", "1"], "USAGE");
    let publish = ["publish", "a", "1.0.0", "--build", &build, "--rev", "1"];
    w.refused(&publish, "USAGE");
}

/// Une retouche s'écrit sans empreinte ; elle bloque la publication si son objet change.
#[test]
fn an_override_is_confirmed_then_protects_its_object() {
    let w = Work::new("retouche");
    w.run(&["create", "a"]).unwrap();
    let hangar = serde_json::json!({ "id": "hangar", "gen": "building.bando",
        "params": { "xy_m": [30, 20], "openings": 0 } });
    let edited = w.edited(|d| {
        d["layers"].as_array_mut().unwrap().push(hangar);
        d["overrides"] = serde_json::json!([
            { "id": "o", "op": "remove", "target": "hangar/e0/t1_0/sud" }]);
    });
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    let list = w.run(&["objects", "a"]).unwrap();
    let wall = list
        .lines()
        .find(|l| l.starts_with("hangar/e0/t1_0/sud\t"))
        .unwrap();
    let print = wall.split('\t').nth(1).unwrap().to_owned();
    assert!(w.run(&["get", "a"]).unwrap().contains(&print));
    let (build, _) = w.generate(&[]);
    w.run(&["publish", "a", "1.0.0", "--build", &build])
        .unwrap();

    let edited = w.edited(|d| d["layers"][1]["params"]["floor_height_m"] = 5.into());
    w.run(&["put", "a", &edited, "--base", "2"]).unwrap();
    // Générer reste possible, pour voir le problème.
    let (build, _) = w.generate(&[]);
    w.refused(
        &["publish", "a", "1.0.1", "--build", &build],
        "OVERRIDE_CONFLICT",
    );
}

/// Un caractère invisible peut cacher une consigne à un agent, ou tromper un lecteur.
#[test]
fn invisible_text_is_refused() {
    let w = Work::new("invisible");
    w.run(&["create", "a"]).unwrap();
    for text in ["a\u{200b}b", "a\u{202e}b", "a\u{e0041}b"] {
        let edited = w.edited(|d| d["name"] = text.into());
        w.refused(&["put", "a", &edited, "--base", "1"], "INVALID_OP");
        w.refused(&["create", "b", RING, "--motif", text], "INVALID_OP");
    }
    let long = "é".repeat(201);
    w.refused(&["create", "b", RING, "--motif", &long], "INVALID_OP");
    assert_eq!(w.run(&["list"]).unwrap(), "a\t1");
}

/// Tout nom accepté à la création sert jusqu'à la publication.
#[test]
fn a_long_name_with_dots_works_everywhere() {
    let w = Work::new("nom");
    let name = format!("a.{}", "b".repeat(62));
    w.run(&["create", &name, RING]).unwrap();
    let out = w.run(&["generate", &name]).unwrap();
    let build = out.split('\t').next().unwrap();
    w.run(&["publish", &name, "1.0.0", "--build", build])
        .unwrap();
    w.refused(&["create", "journal.jsonl"], "INVALID_OP");
}

#[test]
fn a_locked_element_survives_a_whole_new_document() {
    let w = Work::new("verrou");
    w.run(&["create", "a", RING]).unwrap();
    let edited = w.edited(|d| d["course"]["elements"][0]["locked"] = true.into());
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    let moved = w.edited(|d| d["course"]["elements"][0]["center_height_m"] = 2.into());
    w.refused(&["put", "a", &moved, "--base", "2"], "LOCKED");
    let both = w.edited(|d| {
        let e = &mut d["course"]["elements"][0];
        e["locked"] = false.into();
        e["center_height_m"] = 2.into();
    });
    w.run(&["put", "a", &both, "--base", "2"]).unwrap();
}

#[test]
fn every_problem_is_listed_by_name() {
    let w = Work::new("problemes");
    w.run(&["create", "a", RING]).unwrap();
    let edited = w.edited(|d| {
        for k in [1, 4] {
            d["course"]["elements"][k]["width_m"] = 99.into();
        }
    });
    let e = w.run(&["put", "a", &edited, "--base", "1"]).unwrap_err();
    assert_eq!(e.lines().count(), 2, "{e}");
    assert!(
        e.lines().all(|l| l.starts_with("INVALID_OP : elements/")),
        "{e}"
    );
}

/// Sans contrôle, une carte se dit non contrôlée ; avec, elle porte le rapport de son drone.
#[test]
fn a_checked_map_says_for_which_drone() {
    let w = Work::new("controle");
    w.run(&["create", "a", RING]).unwrap();
    let (build, dir) = w.generate(&[]);
    let seen = |dir: &str| w.run(&["verify", dir]).unwrap();
    assert!(seen(dir.to_str().unwrap()).contains("parcours non contrôlé"));

    let report: Value =
        serde_json::from_str(&w.run(&["check", "a", "--drone", DRONE]).unwrap()).unwrap();
    assert_eq!(report["drone"]["id"], "etherfpv.base/5inch-6s");
    let publish = |version: &str, more: &[&str]| {
        w.run(&[&["publish", "a", version, "--build", &build], more].concat())
    };
    assert!(seen(&publish("1.0.0", &[]).unwrap()).contains("parcours non contrôlé"));
    let checked = publish("1.0.1", &["--drone", DRONE]).unwrap();
    let text = seen(&checked);
    assert!(
        text.contains("parcours contrôlé, avec etherfpv.base/5inch-6s"),
        "{text}"
    );

    let image = w.0.join("a.png");
    w.run(&["render", "a", image.to_str().unwrap(), "--drone", DRONE])
        .unwrap();
    assert!(fs::read(image).unwrap().starts_with(b"\x89PNG"));
    w.refused(&["check", "a"], "USAGE");
}

/// Un parcours refusé n'est jamais publié comme contrôlé, et le refus dit où et de combien.
#[test]
fn a_refused_course_is_not_published() {
    let w = Work::new("refus");
    w.run(&["create", "a", RING]).unwrap();
    let small = w.edited(|d| d["course"]["elements"][2]["width_m"] = 0.5.into());
    w.run(&["put", "a", &small, "--base", "1"]).unwrap();
    let (build, _) = w.generate(&[]);
    let publish = ["publish", "a", "1.0.0", "--build", &build, "--drone", DRONE];
    let e = w.run(&publish).unwrap_err();
    assert!(e.starts_with("VALIDATION_FAILED : "), "{e}");
    assert!(
        e.contains("course/g03 en ") && e.contains("0.5 m pour 1.5"),
        "{e}"
    );
    assert!(!w.0.join("maps/a/published").join("1.0.0").exists());
    w.refused(&["check", "a", "--drone", DRONE], "VALIDATION_FAILED");
}

/// Une carte de vol libre se publie contrôlée, sans jamais annoncer un parcours ; un oubli, non.
#[test]
fn a_free_flight_map_never_promises_a_course() {
    let w = Work::new("libre");
    w.run(&["create", "a"]).unwrap();
    let e = w.run(&["check", "a", "--drone", DRONE]).unwrap_err();
    assert!(e.starts_with("VALIDATION_FAILED : parcours refusé"), "{e}");
    let free = w.edited(|d| d["course"]["laps"] = 0.into());
    w.run(&["put", "a", &free, "--base", "1"]).unwrap();
    let (build, dir) = w.generate(&[]);
    let seen = w.run(&["verify", dir.to_str().unwrap()]).unwrap();
    assert!(seen.contains("vol libre, carte non contrôlée"), "{seen}");
    let publish = ["publish", "a", "1.0.0", "--build", &build, "--drone", DRONE];
    let seen = w.run(&["verify", &w.run(&publish).unwrap()]).unwrap();
    assert!(seen.contains("carte contrôlée pour le vol libre"), "{seen}");
    assert!(!seen.contains("parcours"), "{seen}");
}

/// Un tube bloquerait, `/dev/zero` remplirait la mémoire.
#[test]
fn only_an_ordinary_file_of_reasonable_size_is_read() {
    let w = Work::new("entree");
    w.refused(&["create", "a", "/dev/zero"], "INVALID_OP");
    w.refused(&["create", "a", "/absent"], "IO");
    let big = w.0.join("gros.json");
    let mut long = vec![b' '; 16 << 20];
    fs::write(&big, &long).unwrap();
    w.refused(&["create", "a", big.to_str().unwrap()], "INVALID_OP");
    // La limite tombe au milieu d'un « é » : le refus parle quand même de la taille.
    long.extend("é".bytes());
    fs::write(&big, &long).unwrap();
    w.refused(&["create", "a", big.to_str().unwrap()], "LIMIT_EXCEEDED");
    fs::write(&big, b"\xff").unwrap();
    w.refused(&["create", "a", big.to_str().unwrap()], "INVALID_OP");
}

#[test]
fn a_document_is_read_from_the_standard_input() {
    let w = Work::new("tuyau");
    let create = |id: &str, from: &str| {
        Command::new(env!("CARGO_BIN_EXE_drone-map"))
            .args(["create", id, "-", "--workspace"])
            .arg(&w.0)
            .stdin(fs::File::open(from).unwrap())
            .output()
            .unwrap()
    };
    assert!(create("a", RING).status.success());
    assert!(w.run(&["get", "a"]).unwrap().contains("Anneau de 10"));
    let endless = create("b", "/dev/zero");
    assert!(endless.stderr.starts_with(b"LIMIT_EXCEEDED : "));
}

#[test]
fn a_protected_map_is_named_and_the_others_listed() {
    use std::os::unix::fs::PermissionsExt;
    let w = Work::new("protege");
    for id in ["a", "b", "c"] {
        w.run(&["create", id]).unwrap();
    }
    let folder = w.0.join("maps/b");
    let rights = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    rights(0o000);
    let out = Command::new(env!("CARGO_BIN_EXE_drone-map"))
        .args(["list", "--workspace"])
        .arg(&w.0)
        .output()
        .unwrap();
    rights(0o700);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"a\t1\nc\t1\n");
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(
        error.starts_with("IO : ") && error.contains("maps/b"),
        "{error}"
    );
}

#[test]
fn a_message_is_short_and_shows_control_characters() {
    let w = Work::new("message");
    w.run(&["create", "a"]).unwrap();
    let field = format!("\u{1b}[2J{}", "z".repeat(9_000));
    let edited = w.edited(|d| d[&field] = 1.into());
    let e = w.run(&["put", "a", &edited, "--base", "1"]).unwrap_err();
    assert!(e.starts_with("INVALID_OP : ") && e.contains("zzz"), "{e}");
    assert!(e.chars().count() <= 4_000 && !e.contains('\u{1b}'), "{e}");
}

#[test]
fn help_is_given_however_it_is_asked() {
    let w = Work::new("aide");
    for ask in ["--help", "-h", "help"] {
        let help = w.run(&[ask]).unwrap();
        assert!(help.contains("REV_CONFLICT"), "{ask} : {help}");
    }
    let help = w.run(&["generate", "a", "--help"]).unwrap();
    assert!(help.contains("REV_CONFLICT"));
}

#[test]
fn a_closed_output_or_an_unreadable_word_is_no_crash() {
    use std::os::unix::ffi::OsStrExt;
    let program = || Command::new(env!("CARGO_BIN_EXE_drone-map"));
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let closed = program().arg("help").stdout(writer).output().unwrap();
    assert!(closed.status.success() && closed.stderr.is_empty());
    let full = fs::File::options().write(true).open("/dev/full").unwrap();
    let full = program().arg("help").stdout(full).output().unwrap();
    assert!(full.stderr.starts_with(b"IO : "), "{full:?}");
    let odd = std::ffi::OsStr::from_bytes(b"\xff");
    let odd = program().arg("verify").arg(odd).output().unwrap();
    assert!(odd.stderr.starts_with(b"USAGE : "), "{odd:?}");
}

/// Le dossier d'une version publiée porte son numéro.
#[test]
fn verify_compares_the_version_with_the_folder() {
    let w = Work::new("version");
    w.run(&["create", "a", RING]).unwrap();
    let (build, _) = w.generate(&[]);
    let dir = w
        .run(&["publish", "a", "1.0.0", "--build", &build])
        .unwrap();
    let path = Path::new(&dir).join("manifest.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("\"1.0.0\"", "\"9.9.9\"")).unwrap();
    w.refused(&["verify", &dir], "BAD_PACKAGE");
    let here = Command::new(env!("CARGO_BIN_EXE_drone-map"))
        .args(["verify", "."])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(here.stderr.starts_with(b"BAD_PACKAGE : "), "{here:?}");
}

/// La commande lit ses options, et rien n'entre tant que l'écart ne se mesure pas.
#[test]
fn a_module_needs_its_proxy_and_its_rights() {
    let w = Work::new("module");
    let text = w.0.join("texte.glb");
    fs::write(&text, "pas un modèle").unwrap();
    let file = text.to_str().unwrap();
    let rights = ["--licence", "MIT", "--source", "https://exemple.org/a"];
    let add = ["module", "add", file];
    w.refused(&[&add[..], &rights].concat(), "USAGE");
    w.refused(&[&add[..], &["--proxy", file]].concat(), "USAGE");
    w.refused(
        &[&add[..], &["--proxy", file], &rights].concat(),
        "INVALID_OP",
    );
    w.refused(&["module", "list", "--licence", "MIT"], "USAGE");
    w.refused(&["list", "--proxy", file], "USAGE");
    assert_eq!(w.run(&["module", "list"]).unwrap(), "");
    assert!(!w.0.join("modules").exists());
}

/// Le tracé vaut pour une carte et un drone, et ne touche pas au paquet.
#[test]
fn a_trace_is_written_beside_the_package_for_one_map_and_one_drone() {
    let w = Work::new("trace");
    w.run(&["create", "a", RING]).unwrap();
    let (build, cached) = w.generate(&[]);
    let dir = w
        .run(&["publish", "a", "1.0.0", "--build", &build])
        .unwrap();
    let before = files(Path::new(&dir));
    let trace = |dir: &str| w.run(&["trace", "a", dir, "--drone", DRONE]);
    let path = trace(&dir).unwrap();
    let id = content_id::ContentId::new("etherfpv.base/5inch-6s").unwrap();
    let name = map_format::Trace::file_name("1.0.0", &id);
    assert!(path.ends_with(&format!("/a/published/{name}")), "{path}");
    // Un lien vers le paquet : on ne saurait pas où le tracé s'écrit.
    let link = w.0.join("lien");
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    for text in [link.display().to_string(), format!("{}/", link.display())] {
        assert!(trace(&text).unwrap_err().contains("est un lien"), "{text}");
    }
    assert_eq!(files(Path::new(&dir)), before);

    let package = map_format::Package::read(Path::new(&dir)).unwrap();
    let hash = map_format::tagged(&package.map_hash);
    let sheet = fs::read_to_string(DRONE).unwrap();
    let drone = drone_params::DroneParams::from_toml(&sheet).unwrap();
    let drone = drone.identity.params_blake3;
    let read = |hash: &str, drone: &str| map_format::Trace::read(Path::new(&path), hash, drone);
    let t = read(&hash, &drone).unwrap();
    assert_eq!(t.passes.iter().filter(|p| p.counted).count(), 10);
    assert!(t.points.iter().all(|p| p.speed_mps > 1.0));
    // Chaque passage est au centre de son portique.
    for pass in &t.passes {
        let gate = package.course.gate(&pass.element).unwrap();
        let at = t.points[pass.point].position_m;
        assert!((0..3).all(|k| (at[k] - gate.center_m[k]).abs() < 1e-3));
    }
    assert!(read("b3:0", &drone).is_err() && read(&hash, "0").is_err());

    // Deux fois la même chose ; jamais autre chose à la même place.
    assert_eq!(trace(&dir).unwrap(), path);
    fs::write(&path, "autre").unwrap();
    assert!(trace(&dir).unwrap_err().starts_with("VERSION_EXISTS : "));
    fs::remove_file(&path).unwrap();
    assert!(
        trace(cached.to_str().unwrap())
            .unwrap_err()
            .starts_with("INVALID_OP : ")
    );

    // Le document a changé : ce n'est plus la carte du paquet.
    let moved = w.edited(|d| d["course"]["elements"][0]["center_height_m"] = 2.1.into());
    w.run(&["put", "a", &moved, "--base", "1"]).unwrap();
    assert!(trace(&dir).unwrap_err().starts_with("STALE_BUILD : "));
    let args = ["trace", "a", &dir, "--drone", DRONE, "--rev", "1"];
    assert_eq!(w.run(&args).unwrap(), path);
    // Rien d'autre à côté, pas même un reste d'écriture.
    let beside = fs::read_dir(Path::new(&path).parent().unwrap()).unwrap();
    assert_eq!(beside.count(), 2);
}

/// Un parcours refusé par le contrôle ou un vol libre n'a pas de tracé à suivre.
#[test]
fn a_refused_course_or_free_flight_has_no_trace() {
    type Change = fn(&mut Value);
    let cases: [(&str, Change, &str); 2] = [
        // Portique plus étroit que le drone.
        (
            "trace-refus",
            |d| d["course"]["elements"][0]["width_m"] = 0.3.into(),
            "VALIDATION_FAILED : ",
        ),
        (
            "trace-libre",
            |d| {
                d["course"]["laps"] = 0.into();
                d["course"]["passes"] = Value::Array(vec![]);
            },
            "INVALID_OP : vol libre",
        ),
    ];
    for (name, change, code) in cases {
        let w = Work::new(name);
        w.run(&["create", "a", RING]).unwrap();
        let edited = w.edited(change);
        w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
        let (build, _) = w.generate(&[]);
        let dir = w
            .run(&["publish", "a", "1.0.0", "--build", &build])
            .unwrap();
        let e = w.run(&["trace", "a", &dir, "--drone", DRONE]).unwrap_err();
        assert!(e.starts_with(code), "{name} : {e}");
        let beside = fs::read_dir(Path::new(&dir).parent().unwrap()).unwrap();
        assert_eq!(beside.count(), 1, "{name}");
    }
}
