//! Un contenu demandé est rendu intact, ou refusé en disant pourquoi.
use content_id::ContentId;
use drone_runtime::catalog::{CatalogError, ContentCatalog, seal};
use map_format::{Origin, Package};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

const SHEET: &str = include_str!("../../../../config/drones/5inch-6s.toml");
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

#[test]
fn a_damaged_folder_is_refused_when_opened() {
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
            "lien vers un dossier",
            |f| symlink("data", f.0.join("autre")).unwrap(),
            |e| matches!(e, CatalogError::Unlisted(p) if p == "autre"),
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
        let error = f.open().expect_err(name);
        assert!(expected(&error), "{name} : {error:?}");
    }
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
        ("genre", edit("kind = \"map\"", "kind = \"weather\"")),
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

/// L'intérieur doit porter l'identifiant demandé, même si les empreintes sont justes.
#[test]
fn a_content_with_another_name_inside_is_refused() {
    let f = Folder::new("nom");
    let refused = |change: &dyn Fn(), wanted: &str| {
        change();
        seal(&f.0, None).unwrap();
        let c = f.open().unwrap();
        let error = match wanted {
            "essai" => c.map(&id(wanted)).unwrap_err(),
            _ => c.drone(&id(wanted)).unwrap_err(),
        };
        let expected = id(wanted).to_string();
        assert!(
            matches!(&error, CatalogError::Content { id, .. } if *id == expected),
            "{error:?}"
        );
        assert!(c.check_all().is_err());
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

    // Un contenu écrit après les fichiers serait perdu : refus, sans rien écrire.
    let last = HEAD[HEAD.rfind("[[content]]").unwrap()..].replace("\"autre\"", "\"tard\"");
    let late = format!("{text}\n{last}");
    f.write("extension.toml", &late);
    assert!(matches!(seal(&f.0, None), Err(CatalogError::Manifest(_))));
    assert_eq!(f.read("extension.toml"), late);
}
