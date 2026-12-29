//! Un contenu demandé est rendu intact, ou refusé en disant pourquoi.
use content_id::ContentId;
use drone_runtime::catalog::{CatalogError, ContentCatalog, seal};
use map_format::{Origin, Package};
use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

const SHEET: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
const SETTINGS: &str = "set motor_poles = 14\n";
const SHEET_PATH: &str = "data/drones/moyen/physics.toml";
const MAP_PATH: &str = "data/maps/essai/1.0.0.dsmap";

const HEAD: &str = r#"# Texte écrit à la main.
format = "drone-extension"
schema = 1
id = "etherfpv.essai"
version = "1.0.0"
title = { fr = "Essai", en = "Test" }
author = "etherFPV"
license = "CC-BY-4.0"

[[content]]
kind = "drone"
id = "moyen"
title = { fr = "Moyen caréné", en = "Medium" }
path = "data/drones/moyen"

[[content]]
kind = "map"
id = "essai"
title = { fr = "Carte", en = "Map" }
path = "data/maps/essai/1.0.0.dsmap"

[[content]]
kind = "drone"
id = "grand"
title = { fr = "Grand", en = "Large" }
path = "data/drones/grand"

[[content]]
kind = "drone"
id = "autre"
title = { fr = "Autre", en = "Other" }
path = "data/drones/autre"

"#;

fn id(name: &str) -> ContentId {
    ContentId::resolve(name, "etherfpv.essai").unwrap()
}

/// Une petite extension, propre à chaque essai.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("catalogue-{name}"));
        let _ = fs::remove_dir_all(&dir);
        let f = Self(dir);
        for name in ["moyen", "grand", "autre"] {
            f.put_drone(name, &format!("etherfpv.essai/{name}"));
        }
        f.put_map("etherfpv.essai/essai", "1.0.0");
        f.write("extension.toml", HEAD);
        seal(&f.0, Some("création etherFPV")).unwrap();
        f
    }

    fn put_drone(&self, name: &str, drone_id: &str) {
        let sheet = SHEET.replace("etherfpv.base/5inch-6s", drone_id);
        assert_ne!(sheet, SHEET);
        self.write(&format!("data/drones/{name}/physics.toml"), &sheet);
        self.write(&format!("data/drones/{name}/betaflight.txt"), SETTINGS);
    }

    fn put_map(&self, content_id: &str, version: &str) {
        let origin = Origin {
            content_id: content_id.into(),
            version: Some(version.into()),
            name: "Carte".into(),
            build_id: "b_1".into(),
            quality: "final".into(),
            engine: "1.0.0".into(),
            profile: "standard".into(),
            seed: 1,
        };
        let course = r#"{"schema":1,"start":{"position_m":[0,0,0],"azimuth_deg":0},
            "gates":[],"passes":[],"finish":0,"default_laps":1}"#;
        let course = drone_course::Course::from_json(course).unwrap();
        let scene = dscol::Scene::default();
        let package = Package::new(origin, &scene, &course, &BTreeMap::new()).unwrap();
        let dir = self.0.join(MAP_PATH);
        let _ = fs::remove_dir_all(&dir);
        package.write(&dir).unwrap();
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    /// Remplace un texte une fois, sans refaire les empreintes.
    fn edit(&self, path: &str, from: &str, to: &str) {
        let text = self.read(path);
        assert!(text.contains(from), "absent de {path} : {from}");
        self.write(path, &text.replacen(from, to, 1));
    }

    fn open(&self) -> Result<ContentCatalog, CatalogError> {
        ContentCatalog::open(&self.0)
    }
}

#[test]
fn contents_are_listed_in_order_and_read() {
    let f = Folder::new("lecture");
    let c = f.open().unwrap();
    let seen: Vec<_> = c
        .entries()
        .iter()
        .map(|e| (e.id.as_str(), e.kind))
        .collect();
    let expected = [
        ("etherfpv.essai/moyen", "drone"),
        ("etherfpv.essai/essai", "map"),
        ("etherfpv.essai/grand", "drone"),
        ("etherfpv.essai/autre", "drone"),
    ];
    assert_eq!(seen, expected);
    let title = &c.entries()[0].title;
    assert_eq!((&*title.fr, &*title.en), ("Moyen caréné", "Medium"));

    let drone = c.drone(&id("grand")).unwrap();
    assert_eq!(drone.params.identity.drone_id, "etherfpv.essai/grand");
    assert_eq!(drone.settings, SETTINGS);
    let map = c.map(&id("essai")).unwrap();
    assert_eq!(map, Package::read(&f.0.join(MAP_PATH)).unwrap());
    c.check_all().unwrap();
}

#[test]
fn an_unknown_content_is_never_replaced() {
    let c = Folder::new("inconnu").open().unwrap();
    for (error, wanted) in [
        (c.drone(&id("absent")).err(), "etherfpv.essai/absent"),
        (c.drone(&id("essai")).err(), "etherfpv.essai/essai"),
        (
            c.drone(&id("autre.extension/moyen")).err(),
            "autre.extension/moyen",
        ),
        (c.map(&id("moyen")).err(), "etherfpv.essai/moyen"),
    ] {
        let Some(CatalogError::NotFound { id, .. }) = &error else {
            panic!("{wanted} : {error:?}")
        };
        assert_eq!(id, wanted);
    }
}

/// Même taille : seule l'empreinte peut le voir, au chargement.
#[test]
fn a_changed_byte_blocks_only_its_content() {
    let f = Folder::new("octet");
    f.edit(SHEET_PATH, "schema = 1", "schema = 2");
    let c = f.open().unwrap();
    let error = c.drone(&id("moyen")).unwrap_err();
    assert!(
        matches!(&error, CatalogError::Changed(p) if p == SHEET_PATH),
        "{error}"
    );
    c.drone(&id("grand")).unwrap();
    c.map(&id("essai")).unwrap();
    assert!(matches!(c.check_all(), Err(CatalogError::Changed(_))));
}

/// Fichier hors de tout contenu, comme une licence : contrôlé aussi.
#[test]
fn a_file_outside_any_content_is_checked_too() {
    let f = Folder::new("licence");
    f.write("LICENSE.md", "un");
    seal(&f.0, Some("essai")).unwrap();
    f.open().unwrap().check_all().unwrap();
    f.write("LICENSE.md", "de");
    let error = f.open().unwrap().check_all().unwrap_err();
    assert!(
        matches!(&error, CatalogError::Changed(p) if p == "LICENSE.md"),
        "{error}"
    );
}

/// La liste reste lisible : elle dit quel contenu a un problème, et les autres servent.
#[test]
fn a_damaged_content_is_listed_with_its_problem() {
    type Case = (&'static str, fn(&Folder), fn(&CatalogError) -> bool);
    let cases: [Case; 5] = [
        (
            "en trop",
            |f| f.write("data/drones/moyen/.physics.toml.swp", ""),
            |e| matches!(e, CatalogError::Unlisted(p) if p == "data/drones/moyen/.physics.toml.swp"),
        ),
        (
            "lien vers un fichier",
            |f| {
                let copy = f.0.with_extension("copie");
                fs::rename(f.0.join(SHEET_PATH), &copy).unwrap();
                symlink(copy, f.0.join(SHEET_PATH)).unwrap();
            },
            |e| matches!(e, CatalogError::Unlisted(p) if p == SHEET_PATH),
        ),
        (
            "dossier du contenu remplacé par un lien",
            |f| {
                let (old, new) = (f.0.join("data/drones/moyen"), f.0.with_extension("dossier"));
                let _ = fs::remove_dir_all(&new);
                fs::rename(&old, &new).unwrap();
                symlink(new, old).unwrap();
            },
            |e| matches!(e, CatalogError::Unlisted(p) if p == "data/drones/moyen"),
        ),
        (
            "absent",
            |f| fs::remove_file(f.0.join(SHEET_PATH)).unwrap(),
            |e| matches!(e, CatalogError::Missing(p) if p == SHEET_PATH),
        ),
        (
            "taille",
            |f| f.write("data/drones/grand/betaflight.txt", "court"),
            |e| matches!(e, CatalogError::Changed(p) if p == "data/drones/grand/betaflight.txt"),
        ),
    ];
    for (name, damage, expected) in cases {
        let f = Folder::new("dossier");
        damage(&f);
        let c = f.open().expect(name);
        let problems: Vec<_> = c.entries().iter().filter_map(|e| c.problem(e)).collect();
        assert!(
            problems.len() == 1 && expected(&problems[0]),
            "{name} : {problems:?}"
        );
        let hurt = if name == "taille" { "grand" } else { "moyen" };
        let error = c.drone(&id(hurt)).expect_err(name);
        assert!(expected(&error), "{name} : {error:?}");
        assert!(c.check_all().is_err(), "{name}");
        c.drone(&id("autre")).unwrap();
        c.map(&id("essai")).unwrap();
    }
}

#[test]
fn an_unreadable_folder_blocks_only_its_content() {
    // 0 : dossier fermé ; 4 : noms lisibles, fichiers non.
    for mode in [0o000, 0o400] {
        let f = Folder::new("ferme");
        let folder = f.0.join("data/drones/moyen");
        let allow = |mode| fs::set_permissions(&folder, Permissions::from_mode(mode)).unwrap();
        allow(mode);
        let opened = f.open();
        let sealed = seal(&f.0, None);
        allow(0o755);
        let c = opened.unwrap();
        let hurt: Vec<_> = c
            .entries()
            .iter()
            .filter(|e| c.problem(e).is_some())
            .collect();
        assert!(
            hurt.len() == 1 && hurt[0].id == id("moyen"),
            "{mode:o} : {hurt:?}"
        );
        let error = c.drone(&id("moyen")).unwrap_err();
        assert!(
            matches!(&error, CatalogError::Unreadable(p) if p.starts_with("data/drones/moyen")),
            "{mode:o} : {error:?}"
        );
        assert!(sealed.is_err());
        c.drone(&id("autre")).unwrap();
        c.map(&id("essai")).unwrap();
    }
}

/// Hors de tout contenu, rien ne dit à quoi sert le fichier : toute l'extension est refusée.
#[test]
fn a_stray_file_refuses_the_whole_extension() {
    let f = Folder::new("egare");
    f.write("notes.md", "");
    assert!(matches!(f.open(), Err(CatalogError::Unlisted(p)) if p == "notes.md"));
    fs::remove_file(f.0.join("notes.md")).unwrap();
    symlink("data", f.0.join("autre")).unwrap();
    assert!(matches!(f.open(), Err(CatalogError::Unlisted(p)) if p == "autre"));
}

#[test]
fn a_drone_is_not_calibrated_unless_the_extension_says_so() {
    let f = Folder::new("cale");
    f.edit(
        "extension.toml",
        "path = \"data/drones/grand\"",
        "path = \"data/drones/grand\"\ncalibrated = true",
    );
    let c = f.open().unwrap();
    let seen: Vec<_> = c.entries().iter().map(|e| e.calibrated).collect();
    assert_eq!(seen, [false, false, true, false]);
    assert_eq!(c.version(), "1.0.0");
}

#[test]
fn a_map_names_the_drone_it_was_made_for() {
    let advised = |map: &str, drone: &str| {
        let f = Folder::new("conseil");
        let path = format!("path = \"{map}\"");
        f.edit("extension.toml", &path, &format!("{path}\n{drone}"));
        let found = f.open().map(|c| c.entries()[1].drone.clone());
        found.map_err(|e| e.to_string())
    };
    let on_map = |drone: &str| advised(MAP_PATH, drone);
    assert_eq!(on_map(""), Ok(None));
    assert_eq!(on_map("drone = \"moyen\""), Ok(Some(id("moyen"))));
    // Rien ne dit ici si l'autre extension est installée.
    let other = ContentId::new("ailleurs.dlc/petit").unwrap();
    assert_eq!(on_map("drone = \"ailleurs.dlc/petit\""), Ok(Some(other)));
    for (drone, named) in [("absent", "absent"), ("essai", "essai"), ("a b", "a b")] {
        let e = on_map(&format!("drone = \"{drone}\"")).unwrap_err();
        assert!(e.contains(named), "{e}");
    }
    let e = advised("data/drones/grand", "drone = \"moyen\"").unwrap_err();
    assert!(e.contains("réservé aux cartes"), "{e}");

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
    let base = ContentCatalog::open(&dir).unwrap();
    let small = base.entries().iter().filter(|e| {
        let drone = e.drone.as_ref().map(|d| d.as_str());
        assert!(drone.is_none_or(|d| d == "etherfpv.base/whoop-65-1s"));
        drone.is_some()
    });
    let small: Vec<_> = small.map(|e| e.id.name()).collect();
    assert_eq!(small, ["piece", "maison"]);
}

#[test]
fn a_map_offers_its_looks_in_order() {
    let offered = |looks: &str| {
        let f = Folder::new("ambiances");
        let path = format!("path = \"{MAP_PATH}\"");
        f.edit("extension.toml", &path, &format!("{path}\n{looks}"));
        f.open().map(|c| c.entries()[1].looks.clone())
    };
    let list = |looks: &str| offered(looks).unwrap();
    assert_eq!(
        list("looks = [\"overcast\", \"evening\"]"),
        ["overcast", "evening"]
    );
    assert_eq!(
        list("looks = [\"evening\", \"clear\"]"),
        ["evening", "clear"]
    );
    assert!(list("").is_empty() && list("looks = []").is_empty());
    for (looks, named) in [
        ("[\"overcast\", \"storm\"]", "storm"),
        ("[\"Clear\"]", "Clear"),
        ("[\"evening\", \"clear\", \"evening\"]", "evening"),
    ] {
        let e = offered(&format!("looks = {looks}"))
            .unwrap_err()
            .to_string();
        assert!(
            e.contains(named) && e.contains("etherfpv.essai/essai"),
            "{e}"
        );
    }
}

fn fifo(path: &Path) {
    let done = std::process::Command::new("mkfifo").arg(path).status();
    assert!(done.unwrap().success());
}

/// Un tube nommé bloquerait la lecture sans fin ; un lien mènerait hors du dossier.
#[test]
fn only_ordinary_files_are_ever_read() {
    let f = Folder::new("special");
    f.write("vide.md", "");
    seal(&f.0, Some("essai")).unwrap();
    let opened = f.open().unwrap();
    let unlisted = |error: CatalogError, wanted: &str| {
        assert!(
            matches!(&error, CatalogError::Unlisted(p) if p == wanted),
            "{error:?}"
        );
    };
    let empty = f.0.join("vide.md");
    fs::remove_file(&empty).unwrap();
    fifo(&empty);
    // Listé, et de la bonne taille.
    unlisted(f.open().unwrap_err(), "vide.md");
    unlisted(opened.check_all().unwrap_err(), "vide.md");
    fs::remove_file(&empty).unwrap();
    f.write("vide.md", "");

    // Fichier remplacé après l'ouverture par un lien vers les mêmes octets.
    let copy = f.0.with_extension("copie");
    fs::rename(f.0.join(SHEET_PATH), &copy).unwrap();
    symlink(copy, f.0.join(SHEET_PATH)).unwrap();
    unlisted(opened.drone(&id("moyen")).unwrap_err(), SHEET_PATH);

    fs::remove_file(f.0.join("extension.toml")).unwrap();
    fifo(&f.0.join("extension.toml"));
    unlisted(f.open().unwrap_err(), "extension.toml");
}

/// Rien n'est lu si les noms ou les tailles ne conviennent pas.
#[test]
fn a_drone_holds_two_small_files() {
    let f = Folder::new("drone");
    let refused = |f: &Folder| {
        let error = seal(&f.0, Some("essai")).unwrap_err();
        assert!(matches!(error, CatalogError::Content { .. }), "{error:?}");
    };
    f.write("data/drones/moyen/notes.md", "");
    refused(&f);
    fs::remove_file(f.0.join("data/drones/moyen/notes.md")).unwrap();
    f.write("data/drones/moyen/betaflight.txt", &"#\n".repeat(600_000));
    refused(&f);
    fs::remove_file(f.0.join("data/drones/moyen/betaflight.txt")).unwrap();
    refused(&f);
}

#[test]
fn an_oversized_extension_is_refused_when_opened() {
    let f = Folder::new("enorme");
    let good = f.read("extension.toml");
    let listed = |count: usize, bytes: u64| {
        let one = |k| {
            let zeros = "0".repeat(64);
            format!(
                "\n[[file]]\npath=\"x{k}.txt\"\nbytes={bytes}\nblake3=\"b3:{zeros}\"\norigin=\"e\"\nlicense=\"e\"\n"
            )
        };
        good.clone() + &(0..count).map(one).collect::<String>()
    };
    for (name, text) in [
        ("fichiers", listed(20_000, 0)),
        ("octets", listed(9, 500 << 20)),
        ("manifeste", good.clone() + &"#\n".repeat(5 << 20)),
    ] {
        f.write("extension.toml", &text);
        let error = f.open().expect_err(name);
        assert!(
            matches!(error, CatalogError::Manifest(_)),
            "{name} : {error:?}"
        );
    }
    // Juste en dessous, seul le disque est en cause.
    f.write("extension.toml", &listed(19_000, 0));
    assert!(matches!(f.open(), Err(CatalogError::Missing(_))));
}

#[test]
fn a_bad_manifest_is_refused_when_opened() {
    let f = Folder::new("manifeste");
    let good = f.read("extension.toml");
    let file = |path: &str| {
        let zeros = "0".repeat(64);
        format!(
            "\n[[file]]\npath = \"{path}\"\nbytes = 0\nblake3 = \"b3:{zeros}\"\n\
             origin = \"essai\"\nlicense = \"CC-BY-4.0\"\n"
        )
    };
    let edit = |from: &str, to: &str| {
        assert!(good.contains(from), "absent du manifeste : {from}");
        good.replacen(from, to, 1)
    };
    for (name, bad) in [
        ("sortie", good.clone() + &file("../x")),
        ("absolu", good.clone() + &file("/x")),
        ("barre inversée", good.clone() + &file("a\\\\b")),
        ("accent", good.clone() + &file("é")),
        (
            "dossiers, casse",
            good.clone() + &file("b/x") + &file("B/y"),
        ),
        (
            "fichier et dossier",
            good.clone() + &file("b") + &file("B/y"),
        ),
        ("deux-points", good.clone() + &file("a:b")),
        ("étoile", good.clone() + &file("a*")),
        ("point final", good.clone() + &file("a./b")),
        ("espace final", good.clone() + &file("a ")),
        ("nom réservé", good.clone() + &file("a/Con.txt")),
        ("port réservé", good.clone() + &file("lpt1/a")),
        (
            "chemin long",
            good.clone() + &file(&("a/".repeat(120) + "a")),
        ),
        ("casse", good.clone() + &file("a.toml") + &file("A.toml")),
        (
            "le manifeste lui-même",
            good.clone() + &file("extension.toml"),
        ),
        (
            "identifiant répété",
            edit("id = \"essai\"", "id = \"moyen\""),
        ),
        ("local", edit("id = \"etherfpv.essai\"", "id = \"local\"")),
        (
            "nom complet",
            edit("id = \"moyen\"", "id = \"etherfpv.essai/moyen\""),
        ),
        ("genre", edit("kind = \"map\"", "kind = \"music\"")),
        (
            "carte calée",
            edit("kind = \"map\"", "kind = \"map\"\ncalibrated = true"),
        ),
        (
            "drone avec ambiance",
            edit(
                "path = \"data/drones/moyen\"",
                "path = \"data/drones/moyen\"\nlooks = [\"clear\"]",
            ),
        ),
        ("champ", edit("author", "category = \"drone\"\nauthor")),
        ("format", edit("drone-extension", "autre")),
        ("version", edit("version = \"1.0.0\"", "version = \"1\"")),
        (
            "origine",
            edit("origin = \"création etherFPV\"", "origin = \" \""),
        ),
        ("licence", edit("license = \"CC-BY-4.0\"", "license = \"\"")),
        ("titre absent", edit(", en = \"Medium\"", "")),
        ("titre vide", edit("en = \"Medium\"", "en = \"\"")),
        ("titre long", edit("Medium", &"é".repeat(65))),
        ("titre invisible", edit("Medium", "Med\u{200b}ium")),
        ("titre à l'envers", edit("Medium", "Med\u{202e}ium")),
        ("titre vide à l'œil", edit("Medium", "\u{3164}")),
        ("titre sur deux lignes", edit("Medium", "a\\nb")),
        (
            "contenu sans fichier",
            edit(
                "path = \"data/drones/moyen\"",
                "path = \"data/drones/moye\"",
            ),
        ),
        ("empreinte", edit("blake3 = \"b3:", "blake3 = \"")),
        ("taille", edit("bytes = ", "bytes = 9000000000")),
    ] {
        f.write("extension.toml", &bad);
        let error = f.open().expect_err(name);
        assert!(
            matches!(error, CatalogError::Manifest(_)),
            "{name} : {error:?}"
        );
    }
    // Un format futur a d'autres champs : sa version passe avant eux.
    let future = edit("schema = 1", "schema = 2\nfutur = true");
    f.write("extension.toml", &future);
    assert!(matches!(f.open(), Err(CatalogError::UnknownSchema(2))));
    f.write("extension.toml", &good);
    f.open().unwrap();
}

/// Le contenu est contrôlé en entier avant de toucher au manifeste.
#[test]
fn a_damaged_map_is_never_sealed() {
    let f = Folder::new("sceau-carte");
    let good = f.read("extension.toml");
    let decor = f.0.join(MAP_PATH).join("decor.dscol");
    let mut bytes = fs::read(&decor).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&decor, bytes).unwrap();
    let error = seal(&f.0, None).unwrap_err();
    assert!(
        matches!(&error, CatalogError::Content { id, .. } if id == "etherfpv.essai/essai"),
        "{error:?}"
    );
    assert_eq!(f.read("extension.toml"), good);
}

/// L'intérieur doit porter l'identifiant demandé, même si les empreintes sont justes.
#[test]
fn a_content_with_another_name_inside_is_refused() {
    let f = Folder::new("nom");
    let refused = |change: &dyn Fn(), wanted: &str| {
        change();
        let error = seal(&f.0, None).unwrap_err();
        let expected = id(wanted).to_string();
        assert!(
            matches!(&error, CatalogError::Content { id, .. } if *id == expected),
            "{error:?}"
        );
    };
    refused(&|| f.put_drone("moyen", "etherfpv.autre/moyen"), "moyen");
    f.put_drone("moyen", "etherfpv.essai/moyen");
    refused(&|| f.put_map("local/essai", "1.0.0"), "essai");
    refused(&|| f.put_map("etherfpv.essai/essai", "1.0.1"), "essai");
    f.put_map("etherfpv.essai/essai", "1.0.0");
    seal(&f.0, None).unwrap();
    f.open().unwrap().check_all().unwrap();
}

#[test]
fn sealing_is_repeatable_and_asks_where_a_new_file_comes_from() {
    let f = Folder::new("sceau");
    let first = f.read("extension.toml");
    assert!(first.starts_with(HEAD));
    seal(&f.0, None).unwrap();
    assert_eq!(f.read("extension.toml"), first);

    f.write("notes.md", "neuf");
    let error = seal(&f.0, None).unwrap_err();
    assert!(
        matches!(&error, CatalogError::Unlisted(p) if p == "notes.md"),
        "{error}"
    );
    assert_eq!(f.read("extension.toml"), first);
    seal(&f.0, Some("écrit \"ici\"")).unwrap();
    let text = f.read("extension.toml");
    assert_eq!(text.matches("création etherFPV").count(), 12);
    f.open().unwrap().check_all().unwrap();

    // Le manifeste est remplacé d'un coup : qui le lisait garde l'ancien, entier. Le reste d'un
    // programme mort ne gêne pas.
    let mut reader = fs::File::open(f.0.join("extension.toml")).unwrap();
    f.write("notes.md", "plus long");
    f.write(".extension.toml.part", "reste");
    seal(&f.0, None).unwrap();
    let mut old = String::new();
    std::io::Read::read_to_string(&mut reader, &mut old).unwrap();
    assert_eq!(old, text);
    f.open().unwrap().check_all().unwrap();
    let text = f.read("extension.toml");

    // Un contenu écrit après les fichiers serait perdu : refus, sans rien écrire.
    let last = HEAD[HEAD.rfind("[[content]]").unwrap()..].replace("\"autre\"", "\"tard\"");
    let late = format!("{text}\n{last}");
    f.write("extension.toml", &late);
    assert!(matches!(seal(&f.0, None), Err(CatalogError::Manifest(_))));
    assert_eq!(f.read("extension.toml"), late);
}

/// Une météo est un seul fichier, qui porte son nom.
#[test]
fn a_weather_is_one_file_with_its_own_name() {
    const BREEZE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml");
    let f = Folder::new("meteo");
    let entry = "[[content]]\nkind = \"weather\"\nid = \"vent\"\n\
        title = { fr = \"Vent\", en = \"Wind\" }\npath = \"data/weather/vent.toml\"\n\n[[file]]";
    f.edit("extension.toml", "[[file]]", entry);
    let put = |text: &str| {
        f.write("data/weather/vent.toml", text);
        seal(&f.0, Some("essai"))
    };
    let good = BREEZE.replace("id = \"brise\"", "id = \"vent\"");
    put(&good).unwrap();
    let c = f.open().unwrap();
    assert_eq!(c.weather(&id("vent")).unwrap().wind_mps, 3.0);
    assert!(matches!(
        c.drone(&id("vent")),
        Err(CatalogError::NotFound { .. })
    ));
    assert!(matches!(
        c.weather(&id("moyen")),
        Err(CatalogError::NotFound { .. })
    ));
    for bad in [
        BREEZE.to_owned(),
        good.replace("wind_mps = 3.0", "wind_mps = 300.0"),
        good.clone() + &"#".repeat(64 << 10),
    ] {
        assert!(matches!(put(&bad), Err(CatalogError::Content { .. })));
    }
}

/// Un monde : un fichier, qui porte le nom du contenu.
#[test]
fn a_world_is_one_file_named_like_its_content() {
    const MARS: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml");
    let f = Folder::new("monde");
    let entry = "[[content]]\nkind = \"world\"\nid = \"rouge\"\n\
        title = { fr = \"Rouge\", en = \"Red\" }\npath = \"data/worlds/rouge.toml\"\n\n[[file]]";
    f.edit("extension.toml", "[[file]]", entry);
    let put = |text: &str| {
        f.write("data/worlds/rouge.toml", text);
        seal(&f.0, Some("essai"))
    };
    let good = MARS.replace("id = \"mars\"", "id = \"rouge\"");
    put(&good).unwrap();
    assert_eq!(
        f.open().unwrap().world(&id("rouge")).unwrap().gravity_mps2,
        3.73
    );
    for bad in [MARS.to_owned(), good.replace("3.73", "373.0")] {
        assert!(matches!(put(&bad), Err(CatalogError::Content { .. })));
    }
}

/// Un mode de jeu : un fichier, qui porte le nom du contenu.
#[test]
fn a_mode_is_one_file_named_like_its_content() {
    const FREE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/modes/vol-libre.toml");
    let entry = "[[content]]\nkind = \"mode\"\nid = \"libre\"\n\
        title = { fr = \"Libre\", en = \"Free\" }\npath = \"data/modes/libre.toml\"\n\n[[file]]";
    let f = Folder::new("mode");
    f.edit("extension.toml", "[[file]]", entry);
    let put = |text: &str| {
        f.write("data/modes/libre.toml", text);
        seal(&f.0, Some("essai"))
    };
    let good = FREE.replace("vol-libre", "libre");
    put(&good).unwrap();
    let mode = f.open().unwrap().mode(&id("libre")).unwrap();
    assert_eq!(mode.id, id("libre"));
    for bad in [
        FREE.to_owned(),
        good.replace("\"libre\"", "\"etherfpv.base/libre\""),
        good.replace("ranked", "title"),
        good.clone() + &"#".repeat(64 << 10),
    ] {
        assert!(matches!(put(&bad), Err(CatalogError::Content { .. })));
    }
}

/// Le contenu livré avec le jeu : complet, et inchangé depuis que ses empreintes sont écrites.
#[test]
fn base_is_intact() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
    let fail = |e: CatalogError| -> ! {
        panic!(
            "{e}\nSi le changement est voulu, depuis la racine du dépôt :\n  \
             drone-headless contenu extensions/etherfpv.base --sceller"
        )
    };
    let base = ContentCatalog::open(&dir).unwrap_or_else(|e| fail(e));
    base.check_all().unwrap_or_else(|e| fail(e));
    let seen = base.entries().iter().map(|e| {
        let print = match e.kind {
            "drone" => base.drone(&e.id).unwrap().params.physics_hash(),
            "mode" => match base.duel(&e.id) {
                // Aucun record : pas d'empreinte à garder. Sa carte est livrée.
                Ok(duel) => base.map(&duel.map).map(|_| String::new()).unwrap(),
                Err(_) => base.mode(&e.id).unwrap().rules_blake3(),
            },
            "lesson" => {
                let lesson = base.lesson(&e.id).unwrap();
                base.map(&lesson.map).unwrap();
                base.drone(&lesson.drone).unwrap();
                lesson.rules_blake3()
            }
            "weather" => {
                let scenario = base.weather(&e.id).unwrap();
                blake3::hash(scenario.to_toml().as_bytes()).to_string()
            }
            // Son empreinte vient du milieu, qui dépend aussi du drone.
            "world" => base.world(&e.id).unwrap().drone,
            _ => blake3::Hash::from_bytes(base.map(&e.id).unwrap().map_hash).to_string(),
        };
        (e.id.name(), e.kind, &*e.title.fr, &*e.title.en, print)
    });
    let seen: Vec<_> = seen.collect();
    // Une autre empreinte, et les records d'avant ne sont plus comparables.
    #[rustfmt::skip]
    let expected = [
        ("5inch-6s", "drone", "5 pouces 6S", "5-inch 6S",
            "637dd8bc0267f9663bafddd2dfc41b923c75ec3a756565ffdd847352513f4cf8"),
        ("reference-5inch-6s", "drone", "5 pouces de référence", "Reference 5-inch",
            "84cddb45825ad8ca35d422ad2f72505ee04355d50efa4f1b1da13009a9ac7021"),
        ("whoop-65-1s", "drone", "Petit drone caréné 65 mm", "65 mm ducted micro drone",
            "27ab4259d38dc6b3475008cccbb59e6cc15bc9f29d4469f5199731881f22f7bb"),
        ("anneau-10", "map", "Anneau de 10 portiques", "10-gate ring",
            "cfa3db3f15c65713d9bf583d6219ec80d66d9cf9d6b5b8997a85abc7af874b0d"),
        ("bando", "map", "Bando", "Bando",
            "2f9eca4808d344b295dcca76931bb6a8caa8eff1e5dd4ad682692a2ecf6fdb7e"),
        ("piece", "map", "Première pièce", "First room",
            "f31f4cbbb0ca702eeb7d7e90bd8d89b31627e22255629229e3a520f43f9abfde"),
        ("arene-duel", "map", "Arène du duel", "Duel arena",
            "4e4a72a67a392e2393087418887c8f1762e74ccbf56c77812cb20f96c3d90111"),
        ("calme", "weather", "Calme", "Calm",
            "c13711b1e6603af27f51f7bf1feb5475a4d789b094ce25e1018b5a29dc5e3567"),
        ("brise", "weather", "Brise", "Breeze",
            "a4dc154aeee500f203df7abe378bb5570465aec0a0a2fe70f36413ab795d0704"),
        ("venteux", "weather", "Venteux", "Windy",
            "803cd7c0d79a42c73ef233eadf19649314d32df8426b5a45aec835fe9ad046c3"),
        ("rafales", "weather", "Rafales", "Gusty",
            "37ced5dd08f34b6f4193783ca4c9df5a5f9d354cf051b0ab504f7a8510c680d6"),
        ("brume", "weather", "Brume", "Mist",
            "002d47879cd833bd3d50cbe9032442ab935b388cfbbde5f41e489b9b64d5f8f5"),
        ("hiver", "weather", "Hiver", "Winter",
            "00930f83ce7bd276bb0bb0744e414466f5f3625969867af21958b89a856b4453"),
        ("canicule", "weather", "Canicule", "Heatwave",
            "d201d88d376c3ed57ac56e3500ca393f7ff6cdbe0287a6939e983093d24cf195"),
        ("pluie", "weather", "Pluie", "Rain",
            "e42bf6e00b7cdae8ba3041f8533e8bf46608bf46738688f54f58e47df6be9820"),
        ("averse", "weather", "Averse", "Downpour",
            "1ec8d3289f8d575ecc99de234794d92ab2dd21a9f150312266ac4d88d214d82b"),
        ("neige", "weather", "Neige", "Snow",
            "4ae848aa5aedd2cda1ffe698feaf5adb083db621ece682eb6c81fc056032bd3f"),
        ("contre-la-montre", "mode", "Contre-la-montre", "Time trial",
            "2a25bd653dab33cd3551e911d60af6bde7f86f5110d8341e433d98fa5b50163a"),
        ("course-ordinateur", "mode", "Course contre l'ordinateur", "Race against the computer",
            "11e053aeb27f9e5e202a9020a52d1010da4277cc4e1ff4d52e579483e763cd94"),
        ("duel-ordinateur", "mode", "Duel laser contre l'ordinateur", "Laser duel against the computer", ""),
        ("vol-libre", "mode", "Vol libre", "Free flight",
            "6c5ea46500ff2dcfd23f3a409004c52409a07978ad6603bf79706342164b8835"),
        ("terrain-ecole", "map", "Terrain d'école", "Training field",
            "b8a55b5547bc67bcf7dd016048e733115a2e163aa20d07eb448bbb2332b50903"),
        ("lecon-1", "lesson", "Leçon 1 : les commandes", "Lesson 1: the controls",
            "c63110e163c758fddbaa77f3b0e128213dfb0ad266559c5649ac08f5d6509d13"),
        ("lecon-2", "lesson", "Leçon 2 : tenir une place", "Lesson 2: holding a spot",
            "25b3e8dcd9788e5d9afb18f340bc8d22985ade41615f4f010661b7c1e8ec495a"),
        ("lecon-3", "lesson", "Leçon 3 : avancer et s'arrêter", "Lesson 3: moving and stopping",
            "60d8d2260a3896c32360d7cfd76601ebdb38f21376db546bcba67fac30517d4a"),
        ("lecon-4", "lesson", "Leçon 4 : tenir son altitude", "Lesson 4: holding altitude",
            "0fd1847be2db4ed8b970dc9bcd349a21e9fb2131b6b8f81827af38531ba6ec7f"),
        ("lecon-5", "lesson", "Leçon 5 : portiques larges", "Lesson 5: wide gates",
            "884e62ff2f3c2778f18d9866530f749e893587816b4bed083b1657e5972c1d34"),
        ("mars-5kg", "drone", "Drone martien 5 kg", "5 kg Mars drone",
            "ac55c0e520b07ea021eaf1decdfb024a547aeade6b612d5d3380dd323e56c43a"),
        ("mars", "world", "Mars", "Mars", "mars-5kg"),
        ("titan", "world", "Titan", "Titan", "5inch-6s"),
        ("lune", "world", "Lune", "Moon", "5inch-6s"),
        ("a2-un-pour-un", "lesson", "Préparation A2 : un pour un", "A2 practice: the 1:1 rule",
            "b0dc8f47a71234ae7077f2a928840ddca215d13da15ef4cd39a78aa72f2e2a3a"),
        ("a2-arret", "lesson", "Préparation A2 : s'arrêter à temps",
            "A2 practice: stopping in time",
            "6ecaf85a0573af978e043322ee58ce9f16d84fba92b4add6e5fceebd06dc3249"),
        ("a2-basse-vitesse", "lesson", "Préparation A2 : trois mètres par seconde",
            "A2 practice: three metres per second",
            "8c3046b315de009b1b5b4bd7647463b01e99df9bc69f44ecf8aebcf20e585e17"),
        ("maison", "map", "Maison", "House",
            "c776b4a3a9877ea03156fe3a8ac84a06a768bf17ab553f8efbbd78244d3a3102"),
    ]
    .map(|(name, kind, fr, en, print)| (name, kind, fr, en, print.to_owned()));
    assert_eq!(seen, expected);
}

/// Un monde livré vole avec le drone qu'il impose : présent, et fait pour cet air.
#[test]
fn each_shipped_world_flies_its_own_drone() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
    let base = ContentCatalog::open(&dir).unwrap();
    let id = |name: &str| ContentId::resolve(name, "etherfpv.base").unwrap();
    for (world, thrust) in [("mars", true), ("titan", true), ("lune", false)] {
        let planet = base.world(&id(world)).unwrap();
        let drone = base.drone(&id(&planet.drone)).unwrap().params;
        let env = drone_runtime::environment(Some(&planet), &drone).unwrap();
        assert_eq!(
            env.thin_air_factor == 1.0 && env.rho > 0.0,
            thrust,
            "{world}"
        );
        assert_eq!(planet.preset.is_some(), world == "titan");
        assert_eq!(planet.start_height_m > 0.0, world == "lune");
        // Le jeu ne simule aucune dérive du gyroscope : ne pas en annoncer les effets.
        let about = &planet.about;
        assert!(!about.fr.contains("tout seul"), "{world}");
        assert!(!about.en.contains("by itself"), "{world}");
    }
}

/// Extension gratuite, livrée à part : complète, et inchangée depuis ses derniers contrôles en vol.
#[test]
fn outdoor_extension_is_intact() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.plein-air");
    let ours = ContentCatalog::open(&dir).unwrap();
    ours.check_all().unwrap();
    // Première version du jeu qui sait installer une extension.
    assert_eq!(ours.needs_game(), Some("0.1.0"));
    let seen = ours.entries().iter().map(|e| {
        let hash = blake3::Hash::from_bytes(ours.map(&e.id).unwrap().map_hash);
        (e.id.name(), &*e.looks, hash.to_string())
    });
    let expected = [
        (
            "bando-freestyle",
            &["overcast", "evening"][..],
            "5f600e93aecbc9a7a2b4098c3d6c4a5f4b83b40522a9bd4ccf391fc25ab4875c".to_owned(),
        ),
        (
            "boucle-du-club",
            &[],
            "146233ec3615536fbac357b7dc1785417aeeba03ae1612dc475828b68d840b39".to_owned(),
        ),
    ];
    assert_eq!(seen.collect::<Vec<_>>(), expected);
}

/// Bords des cartes livrées : leur taille, plus 50 m de sol, sauf pour une pièce fermée.
#[test]
fn shipped_maps_end_where_expected() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
    let base = ContentCatalog::open(&dir).unwrap();
    for (name, size, margin) in [
        ("anneau-10", [80.0, 60.0], 50.0),
        ("bando", [140.0, 100.0], 50.0),
        ("piece", [8.0, 5.0], 0.0),
        ("terrain-ecole", [150.0, 150.0], 50.0),
        ("maison", [12.0, 8.6], 0.0),
    ] {
        let map = base.map(&ContentId::resolve(name, "etherfpv.base").unwrap());
        let [min, max] = map.unwrap().scene.footprint().unwrap();
        for k in 0..2 {
            // Une carte générée est posée sur une grille de 2 m ; un mur a une épaisseur.
            assert!((min[k] + margin).abs() < 2.0, "{name} : {min:?}");
            assert!((max[k] - size[k] - margin).abs() < 2.0, "{name} : {max:?}");
        }
    }
}
