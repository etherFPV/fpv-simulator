//! Une archive piégée n'écrit rien, une coupure n'abîme rien, et le jeu s'ouvre toujours.
//! Les clés sont jetables : faites ici, jamais écrites.
use crate::install::{install_at, is_folder, read_state};
use crate::*;
use content_id::ContentId;
use drone_runtime::catalog::{SIGNATURE, seal};
use ed25519_dalek::{Signer, SigningKey};
use flate2::write::GzEncoder;
use flate2::{Compression, read::GzDecoder};
use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::panic::{AssertUnwindSafe, catch_unwind};
use tar::{EntryType, Header};

const CALM: &str = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");
const BASE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base"
);

fn text(e: impl fmt::Display) -> String {
    e.to_string()
}

/// Dossier vide, propre à chaque essai.
fn fresh(name: &str) -> PathBuf {
    let dir = Path::new(env!("OUT_DIR")).join("essais").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Rend ces dossiers effaçables. Jamais par un programme : lancé pendant un autre essai, il garderait un instant
/// le verrou de celui-ci, qui se croirait en double.
fn open_folders(dir: &Path) {
    if dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        let _ = fs::set_permissions(dir, Permissions::from_mode(0o700));
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            open_folders(&entry.path());
        }
    }
}

fn write(path: PathBuf, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn head(id: &str, version: &str) -> String {
    format!(
        r#"format = "drone-extension"
schema = 1
id = "{id}"
version = "{version}"
title = {{ fr = "Essai", en = "Test" }}
author = "Quelqu'un"
license = "CC-BY-4.0"

[[content]]
kind = "weather"
id = "calme"
title = {{ fr = "Calme", en = "Calm" }}
path = "data/calme.toml"
"#
    )
}

/// Dossier d'une extension d'une météo ; `seed` en distingue deux de même version.
fn source(at: &Path, id: &str, version: &str, seed: u32) -> PathBuf {
    let dir = at.join(format!("{id}-{version}-{seed}"));
    let calm = CALM.replace("seed = 48213", &format!("seed = {seed}"));
    assert_ne!(calm, CALM);
    write(dir.join("data/calme.toml"), calm.as_bytes());
    write(dir.join("extension.toml"), head(id, version).as_bytes());
    seal(&dir, Some("essai")).unwrap();
    dir
}

fn packed(dir: &Path) -> PathBuf {
    let out = dir.with_added_extension(EXTENSION);
    let _ = fs::remove_file(&out);
    pack(dir, &out).unwrap();
    out
}

fn throwaway(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn known(key: &SigningKey, revoked: bool) -> Keys {
    let public = blake3::Hash::from_bytes(key.verifying_key().to_bytes()).to_hex();
    let text = format!("[[key]]\nname = \"essai\"\npublic = \"{public}\"\nrevoked = {revoked}\n");
    Keys::from_toml(&text).unwrap()
}

fn sign(dir: &Path, key: &SigningKey) {
    let manifest = fs::read(dir.join("extension.toml")).unwrap();
    let signature = key.sign(&message(&manifest)).to_bytes();
    fs::write(dir.join(SIGNATURE), signature).unwrap();
}

/// Regarde puis installe, comme le menu.
fn install(archive: &Path, root: &Path, keys: &Keys) -> Result<Outcome, InstallError> {
    let shown = inspect(archive, keys).map_or(blake3::hash(b""), |o| o.manifest);
    crate::install(archive, root, keys, shown, false)
}

/// Tous les fichiers sous `dir`, liens compris, sans le verrou.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.insert(path.clone(), vec![]);
            found.extend(tree(&path));
        } else if !path.ends_with(".verrou") {
            found.insert(path.clone(), fs::read(&path).unwrap_or_default());
        }
    }
    found
}

/// Version active et graine de sa météo, lues comme le fait le jeu.
fn seen(root: &Path, id: &str) -> Result<(String, u64), String> {
    let library = Library::open(Path::new(BASE), root, &Keys::default()).unwrap();
    let base = ContentId::new("etherfpv.base/calme").unwrap();
    library.of(&base).unwrap().weather(&base).unwrap();
    let id = ContentId::new(&format!("{id}/calme")).unwrap();
    let catalog = library.of(&id).map_err(text)?;
    let weather = catalog.weather(&id).map_err(text)?;
    Ok((catalog.version().into(), weather.seed))
}

#[test]
fn a_community_extension_is_installed_read_removed_and_installed_again() {
    let at = fresh("vie");
    let root = at.join("racine");
    let none = Keys::default();
    let dir = source(&at, "ami.meteo", "1.0.0", 7);
    let archive = packed(&dir);
    let first = fs::read(&archive).unwrap();
    assert_eq!(
        first,
        fs::read(packed(&dir)).unwrap(),
        "archive reproductible"
    );

    let offer = inspect(&archive, &none).unwrap();
    assert_eq!((&*offer.id, offer.status), ("ami.meteo", Status::Community));
    let added = offer.contents.iter().map(|c| (c.kind, &*c.title.fr));
    assert_eq!(added.collect::<Vec<_>>(), [("weather", "Calme")]);
    assert!(!root.exists(), "regarder n'écrit rien");
    assert!(seen(&root, "ami.meteo").is_err());

    install(&archive, &root, &none).unwrap();
    assert_eq!(seen(&root, "ami.meteo"), Ok(("1.0.0".into(), 7)));
    let before = tree(&root);
    assert_eq!(install(&archive, &root, &none).unwrap(), Outcome::Already);
    assert_eq!(tree(&root), before);

    remove(&root, "ami.meteo").unwrap();
    assert_eq!(tree(&root), BTreeMap::new());
    let gone = remove(&root, "ami.meteo");
    assert!(matches!(gone, Err(InstallError::NotInstalled(_))));
    install(&archive, &root, &none).unwrap();
    assert_eq!(tree(&root), before);
}

#[test]
fn only_our_signature_makes_an_official_extension() {
    let at = fresh("signature");
    let root = at.join("racine");
    let (ours, other) = (throwaway(1), throwaway(2));
    let keys = known(&ours, false);
    let dir = source(&at, "etherfpv.essai", "1.0.0", 7);
    let untrusted = |keys: &Keys, why: &str| {
        let refused = install(&packed(&dir), &root, keys);
        assert!(
            matches!(refused, Err(InstallError::Untrusted(_))),
            "{why} : {refused:?}"
        );
        assert!(!root.exists(), "{why}");
    };
    untrusted(&keys, "nom réservé, sans signature");
    sign(&dir, &other);
    untrusted(&keys, "autre clé");
    sign(&dir, &ours);
    untrusted(&Keys::default(), "jeu sans clé");
    untrusted(&known(&ours, true), "clé révoquée");
    // Signature du manifeste seul, sans dire à quoi elle sert.
    let manifest = fs::read(dir.join("extension.toml")).unwrap();
    fs::write(dir.join(SIGNATURE), ours.sign(&manifest).to_bytes()).unwrap();
    untrusted(&keys, "signature faite pour autre chose");

    sign(&dir, &ours);
    install(&packed(&dir), &root, &keys).unwrap();
    let opened = Library::open(Path::new(BASE), &root, &keys).unwrap();
    let status = opened.installed()[0].state.as_ref().map(|(_, s)| *s);
    assert_eq!(status.unwrap(), Status::Official);
    // Contrôlée aussi à chaque lancement.
    let place = root.join("etherfpv.essai/1.0.0/extension.toml");
    let changed = fs::read_to_string(&place)
        .unwrap()
        .replace("Quelqu'un", "Quelqu'une");
    fs::write(&place, changed).unwrap();
    let opened = Library::open(Path::new(BASE), &root, &keys).unwrap();
    let state = &opened.installed()[0].state;
    assert!(matches!(state, Err(InstallError::Untrusted(_))));
}

#[test]
fn an_unsigned_extension_only_brings_small_text_data() {
    let at = fresh("communaute");
    let root = at.join("racine");
    let refused = |dir: &Path, keys: &Keys| {
        let refused = install(&packed(dir), &root, keys);
        assert!(
            matches!(refused, Err(InstallError::Refused(_))),
            "{refused:?}"
        );
        assert!(!root.exists());
    };
    let base = Path::new(BASE);
    // Un drone apporte des réglages Betaflight.
    let drone = at.join("drone");
    for file in ["physics.toml", "betaflight.txt"] {
        let text = fs::read_to_string(base.join("data/drones/5inch-6s").join(file)).unwrap();
        let text = text.replace("etherfpv.base/5inch-6s", "ami.drone/x");
        write(drone.join("data/x").join(file), text.as_bytes());
    }
    let sheet = head("ami.drone", "1.0.0").replace("\"weather\"", "\"drone\"");
    let sheet = sheet
        .replace("\"calme\"", "\"x\"")
        .replace("data/calme.toml", "data/x");
    write(drone.join("extension.toml"), sheet.as_bytes());
    seal(&drone, Some("essai")).unwrap();
    refused(&drone, &Keys::default());

    // Aucun menu ne propose le mode d'un inconnu : il ne servirait jamais.
    let mode = at.join("mode");
    let text = fs::read(base.join("data/modes/vol-libre.toml")).unwrap();
    write(mode.join("data/vol-libre.toml"), &text);
    let sheet = head("ami.mode", "1.0.0").replace("\"weather\"", "\"mode\"");
    let sheet = sheet.replace("calme", "vol-libre");
    write(mode.join("extension.toml"), sheet.as_bytes());
    seal(&mode, Some("essai")).unwrap();
    refused(&mode, &Keys::default());

    let extra = source(&at, "ami.binaire", "1.0.0", 7);
    write(extra.join("data/note.txt"), b"texte");
    seal(&extra, Some("essai")).unwrap();
    refused(&extra, &Keys::default());
    fs::remove_file(extra.join("data/note.txt")).unwrap();
    for i in 0..200 {
        write(extra.join(format!("data/{i}.toml")), b"");
    }
    seal(&extra, Some("essai")).unwrap();
    refused(&extra, &Keys::default());
    fs::remove_file(extra.join("data/0.toml")).unwrap();
    seal(&extra, Some("essai")).unwrap();
    inspect(&packed(&extra), &Keys::default()).unwrap();

    // Une signature ne sert qu'à nos noms : elle ne rassure jamais à tort.
    let signed = source(&at, "ami.signe", "1.0.0", 7);
    let key = throwaway(1);
    sign(&signed, &key);
    refused(&signed, &known(&key, false));
}

/// Fichiers d'une archive, en-tête compris, à piéger avant de la refaire.
fn entries(archive: &Path) -> Vec<(Header, Vec<u8>)> {
    let file = fs::File::open(archive).unwrap();
    let mut tar = tar::Archive::new(GzDecoder::new(file));
    let entries = tar.entries().unwrap().map(|e| {
        let mut e = e.unwrap();
        let mut bytes = vec![];
        e.read_to_end(&mut bytes).unwrap();
        (e.header().clone(), bytes)
    });
    entries.collect()
}

fn raw(entries: &[(Header, Vec<u8>)]) -> Vec<u8> {
    let mut tar = vec![];
    for (header, bytes) in entries {
        tar.extend(header.as_bytes());
        tar.extend(bytes);
        tar.resize(tar.len().next_multiple_of(512), 0);
    }
    tar.resize(tar.len() + 1024, 0);
    tar
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gz = GzEncoder::new(vec![], Compression::fast());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

#[test]
fn a_trapped_archive_changes_nothing() {
    let at = fresh("pieges");
    let root = at.join("racine");
    let none = Keys::default();
    install(&packed(&source(&at, "ami.meteo", "1.0.0", 7)), &root, &none).unwrap();
    let before = tree(&root);
    let good = entries(&packed(&source(&at, "ami.meteo", "1.1.0", 8)));
    assert_eq!(good.len(), 2, "manifeste et météo");

    let kind = |kind: EntryType, link: &str| {
        let mut e = good.clone();
        e[1].0.set_entry_type(kind);
        if !link.is_empty() {
            e[1].0.set_link_name(link).unwrap();
        }
        e[1].0.set_cksum();
        raw(&e)
    };
    let named = |name: &str| {
        let mut e = good.clone();
        let field = &mut e[1].0.as_old_mut().name;
        field.fill(0);
        field[..name.len()].copy_from_slice(name.as_bytes());
        e[1].0.set_cksum();
        raw(&e)
    };
    let mut twice = good.clone();
    twice.push(good[1].clone());
    let mut swapped = good.clone();
    swapped.swap(0, 1);
    let mut dated = good.clone();
    dated[1].0.set_mtime(1);
    dated[1].0.set_cksum();
    let mut other = good.clone();
    other[1].1[0] ^= 1;
    let whole = raw(&good);
    let mut hidden = whole.clone();
    let end = 512 + good[0].1.len();
    assert_ne!(end % 512, 0, "rien à cacher");
    hidden[end] = 1;
    let mut huge = good.clone();
    huge[0].0.set_size(5 << 20);
    huge[0].0.set_cksum();

    let traps = [
        ("lien", gzip(&kind(EntryType::Symlink, "/etc/passwd"))),
        ("lien dur", gzip(&kind(EntryType::Link, "extension.toml"))),
        ("tube", gzip(&kind(EntryType::Fifo, ""))),
        ("périphérique", gzip(&kind(EntryType::Char, ""))),
        ("dossier", gzip(&kind(EntryType::Directory, ""))),
        ("en-tête étendu", gzip(&kind(EntryType::XHeader, ""))),
        ("nom long", gzip(&kind(EntryType::GNULongName, ""))),
        ("chemin ..", gzip(&named("../../piege.toml"))),
        ("chemin absolu", gzip(&named("/tmp/piege.toml"))),
        ("casse", gzip(&named("data/CALME.toml"))),
        ("doublon", gzip(&raw(&twice))),
        ("fichier absent", gzip(&raw(&good[..1]))),
        ("ordre", gzip(&raw(&swapped))),
        ("date", gzip(&raw(&dated))),
        ("contenu changé", gzip(&raw(&other))),
        ("données cachées", gzip(&hidden)),
        ("manifeste énorme", gzip(&raw(&huge))),
        ("coupée", gzip(&whole)[..200].to_vec()),
        ("sans fin", gzip(&whole[..whole.len() - 1024])),
        ("tar prolongé", gzip(&[&whole[..], &[0; 512]].concat())),
        ("suite", [gzip(&whole), b"suite".to_vec()].concat()),
        ("deux gzip", [gzip(&whole), gzip(&whole)].concat()),
        ("vide", vec![]),
        ("autre chose", b"PK\x03\x04".to_vec()),
    ];
    let archive = at.join("piege.dext");
    for (name, bytes) in traps {
        fs::write(&archive, bytes).unwrap();
        let refused = install(&archive, &root, &none);
        assert!(
            matches!(refused, Err(InstallError::Archive(_))),
            "{name} : {refused:?}"
        );
        assert_eq!(tree(&root), before, "{name}");
        // Rien n'est écrit, même un instant : la racine n'est pas créée.
        let new = at.join("neuve");
        assert!(
            install(&archive, &new, &none).is_err() && !new.exists(),
            "{name}"
        );
    }
    // Le témoin : la même archive, sans piège, s'installe.
    fs::write(&archive, gzip(&whole)).unwrap();
    install(&archive, &root, &none).unwrap();
}

/// Le manifeste lui-même est piégé : il est refusé avant toute écriture.
#[test]
fn a_trapped_manifest_is_refused_before_writing() {
    let at = fresh("manifeste");
    let root = at.join("racine");
    let good = entries(&packed(&source(&at, "ami.meteo", "1.0.0", 7)));
    let with = |change: &dyn Fn(String) -> String, content: &[u8]| {
        let mut e = good.clone();
        e[0].1 = change(String::from_utf8(e[0].1.clone()).unwrap()).into_bytes();
        let size = e[0].1.len() as u64;
        e[0].0.set_size(size);
        e[0].0.set_cksum();
        e[1].1 = content.to_vec();
        e[1].0.set_size(content.len() as u64);
        e[1].0.set_cksum();
        let archive = at.join("piege.dext");
        fs::write(&archive, gzip(&raw(&e))).unwrap();
        let refused = install(&archive, &root, &Keys::default()).unwrap_err();
        assert!(!root.exists(), "{refused}");
        refused
    };
    let calm = &good[1].1;
    for name in [
        "../calme.toml",
        "/calme.toml",
        "data/nul.toml",
        "data//calme.toml",
    ] {
        let e = with(&|t| t.replace("data/calme.toml", name), calm);
        assert!(matches!(e, InstallError::Content(_)), "{name} : {e}");
    }
    let repeated = |t: String| {
        let from = t.find("[[file]]").unwrap();
        format!("{t}\n{}", &t[from..])
    };
    assert!(matches!(with(&repeated, calm), InstallError::Content(_)));
    // Bon à tous égards, sauf la taille.
    let huge = |t: String| format!("{}\n{t}", "#".repeat(5 << 20));
    assert!(matches!(with(&huge, calm), InstallError::Archive(_)));
    let drone = |t: String| t.replace("\"weather\"", "\"drone\"");
    assert!(matches!(with(&drone, calm), InstallError::Refused(_)));
    let base = |t: String| t.replace("ami.meteo", "etherfpv.base");
    assert!(matches!(with(&base, calm), InstallError::Refused(_)));
    let later = |t: String| {
        t.replace(
            "\n[[content]]",
            "\n[requires]\ngame = \"999.0.0\"\n\n[[content]]",
        )
    };
    let newer = "cette extension demande le jeu 999.0.0 ou plus récent, et celui-ci est en 0.1.0";
    // Un jeu futur aura d'autres champs, d'autres genres, un autre format : même réponse.
    for (from, to) in [
        ("", ""),
        ("license", "nouveau = 1\nlicense"),
        ("\"weather\"", "\"nouveau\""),
        ("schema = 1", "schema = 2"),
    ] {
        let e = with(&|t| later(t).replacen(from, to, 1), calm);
        assert!(matches!(e, InstallError::NeedsGame(_)), "{to} : {e}");
        assert!(e.to_string().starts_with(newer), "{e}");
    }
    // Sans version demandée trop récente, la faute se dit telle quelle.
    let odd = with(&|t| t.replacen("license", "nouveau = 1\nlicense", 1), calm);
    assert!(matches!(odd, InstallError::Content(_)), "{odd}");

    // Bombe : 64 Mio de zéros annoncés, quelques dizaines de Kio d'archive.
    let zeros = vec![0; 64 << 20];
    let size = format!("bytes = {}", calm.len());
    let bomb = |t: String| {
        assert!(t.contains(&size));
        t.replace(&size, &format!("bytes = {}", zeros.len()))
    };
    assert!(matches!(with(&bomb, &zeros), InstallError::Archive(_)));
}

/// Un octet changé n'importe où dans le tar se voit toujours.
#[test]
fn any_changed_byte_is_refused() {
    let at = fresh("octets");
    let root = at.join("racine");
    let good = entries(&packed(&source(&at, "ami.meteo", "1.0.0", 7)));
    let (whole, manifest) = (raw(&good), good[0].1.len());
    let archive = at.join("piege.dext");
    for i in (0..whole.len()).step_by(13) {
        let mut bytes = whole.clone();
        bytes[i] ^= 1 << (i % 8);
        fs::write(&archive, gzip(&bytes)).unwrap();
        // Le manifeste n'est protégé que par une signature : seul son contenu peut différer.
        let in_manifest = (512..512 + manifest).contains(&i);
        let done = install(&archive, &root, &Keys::default());
        assert!(done.is_err() || in_manifest, "octet {i}");
        if done.is_ok() {
            fs::remove_dir_all(&root).unwrap();
        }
    }
}

#[test]
fn a_cut_installation_leaves_the_old_version_or_the_new_one() {
    let none = Keys::default();
    let steps = ["extraite", "ancienne écartée", "posée", "active"];
    for first in [true, false] {
        for cut in steps {
            let at = fresh(&format!("coupure-{first}-{cut}"));
            let root = at.join("racine");
            if !first {
                install(&packed(&source(&at, "ami.meteo", "1.0.0", 7)), &root, &none).unwrap();
            }
            // Reste abîmé de la nouvelle version : il faut l'écarter.
            write(root.join("ami.meteo/1.1.0/extension.toml"), b"");
            let new = packed(&source(&at, "ami.meteo", "1.1.0", 8));
            let shown = inspect(&new, &none).unwrap().manifest;
            // Une panique ne nettoie rien, comme un programme tué.
            let mut met = false;
            let result = catch_unwind(AssertUnwindSafe(|| {
                install_at(&new, &root, &none, shown, false, &mut |step| {
                    if step == cut {
                        met = true;
                        panic!("coupure voulue");
                    }
                })
            }));
            assert!(met && result.is_err(), "{cut} jamais atteinte");

            let expected = match (cut, first) {
                ("active", _) => Ok(("1.1.0".into(), 8)),
                (_, true) => Err(()),
                (_, false) => Ok(("1.0.0".into(), 7)),
            };
            assert_eq!(seen(&root, "ami.meteo").map_err(drop), expected, "{cut}");
            clean(&root).unwrap();
            assert_eq!(
                seen(&root, "ami.meteo").map_err(drop),
                expected,
                "{cut}, nettoyé"
            );
            let mut left: Vec<_> = fs::read_dir(&root)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            left.retain(|n| n != ".verrou");
            assert_eq!(
                left.len(),
                usize::from(expected.is_ok()),
                "{cut} : {left:?}"
            );
            if expected == Ok(("1.0.0".into(), 7)) {
                assert!(!root.join("ami.meteo/1.1.0").exists(), "{cut} : reste");
            }
            install(&new, &root, &none).unwrap();
            assert_eq!(seen(&root, "ami.meteo"), Ok(("1.1.0".into(), 8)));
        }
    }
}

#[test]
fn one_older_version_is_kept_to_go_back() {
    let at = fresh("versions");
    let root = at.join("racine");
    let none = Keys::default();
    let make = |v: &str, seed| packed(&source(&at, "ami.meteo", v, seed));
    // 1.10 suit 1.9 : des nombres, pas du texte.
    let (old, middle, new) = (make("1.8.0", 1), make("1.9.0", 2), make("1.10.0", 3));
    for archive in [&old, &middle, &new] {
        install(archive, &root, &none).unwrap();
    }
    assert!(!root.join("ami.meteo/1.8.0").exists());
    let refused = install(&middle, &root, &none);
    assert!(
        matches!(refused, Err(InstallError::Older(_))),
        "{refused:?}"
    );
    assert_eq!(seen(&root, "ami.meteo"), Ok(("1.10.0".into(), 3)));
    assert_eq!(restore(&root, "ami.meteo", &none).unwrap(), "1.9.0");
    assert_eq!(seen(&root, "ami.meteo"), Ok(("1.9.0".into(), 2)));
    install(&new, &root, &none).unwrap();
    assert_eq!(seen(&root, "ami.meteo"), Ok(("1.10.0".into(), 3)));
    // Même numéro, autre contenu.
    let refused = install(&make("1.10.0", 4), &root, &none);
    assert!(
        matches!(refused, Err(InstallError::Refused(_))),
        "{refused:?}"
    );
}

/// Installer la suivante ne laisse jamais le joueur sans version où revenir, s'il en reste une bonne.
#[test]
fn a_good_version_to_go_back_to_survives_damage() {
    let none = Keys::default();
    let damages: [(&str, &str, &str); 2] = [
        ("état abîmé", "etat.toml", "1.1.0"),
        ("version active abîmée", "1.1.0/data/calme.toml", "1.0.0"),
    ];
    for (name, file, back) in damages {
        let at = fresh(&format!("secours-{back}"));
        let root = at.join("racine");
        let make = |v: &str, seed| packed(&source(&at, "ami.meteo", v, seed));
        install(&make("1.0.0", 1), &root, &none).unwrap();
        install(&make("1.1.0", 2), &root, &none).unwrap();
        fs::write(root.join("ami.meteo").join(file), "x").unwrap();
        install(&make("1.2.0", 3), &root, &none).unwrap();
        // Comme au lancement suivant.
        clean(&root).unwrap();
        let restored = restore(&root, "ami.meteo", &none).map_err(text);
        assert_eq!(restored.as_deref(), Ok(back), "{name}");
        assert_eq!(seen(&root, "ami.meteo").unwrap().0, back, "{name}");
    }
}

#[test]
fn a_damaged_extension_is_named_then_repaired() {
    let at = fresh("abimee");
    let root = at.join("racine");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    install(&packed(&source(&at, "ami.autre", "1.0.0", 9)), &root, &none).unwrap();
    let dir = root.join("ami.meteo");
    let file = dir.join("1.0.0/data/calme.toml");
    let damages: [(&str, &dyn Fn()); 6] = [
        ("octet changé", &|| {
            let mut bytes = fs::read(&file).unwrap();
            bytes[0] ^= 1;
            fs::write(&file, bytes).unwrap();
        }),
        ("fichier retiré", &|| fs::remove_file(&file).unwrap()),
        ("lien", &|| {
            let real = at.join("ailleurs.toml");
            fs::rename(&file, &real).unwrap();
            symlink(&real, &file).unwrap();
        }),
        ("fichier ajouté", &|| {
            fs::write(dir.join("1.0.0/x"), "").unwrap()
        }),
        ("version effacée", &|| {
            fs::remove_dir_all(dir.join("1.0.0")).unwrap()
        }),
        ("état illisible", &|| {
            fs::write(dir.join("etat.toml"), "active = \"../..\"").unwrap();
        }),
    ];
    for (name, damage) in damages {
        install(&archive, &root, &none).unwrap();
        assert!(seen(&root, "ami.meteo").is_ok(), "{name}");
        damage();
        clean(&root).unwrap();
        assert!(seen(&root, "ami.meteo").is_err(), "{name}");
        assert_eq!(seen(&root, "ami.autre"), Ok(("1.0.0".into(), 9)), "{name}");
    }
    // Un nom de version devient un dossier : jamais un chemin.
    assert!(read_state(&dir).is_err());
    install(&archive, &root, &none).unwrap();
    assert_eq!(seen(&root, "ami.meteo"), Ok(("1.0.0".into(), 7)));
    // Un dossier renommé ne donne pas un autre nom à l'extension.
    fs::rename(&dir, root.join("ami.faux")).unwrap();
    let library = Library::open(Path::new(BASE), &root, &none).unwrap();
    let renamed = library.installed().iter().find(|i| i.id == "ami.faux");
    assert!(renamed.unwrap().state.is_err());
}

#[test]
fn two_programs_never_install_together() {
    let at = fresh("ensemble");
    let root = at.join("racine");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    let mut inside = None;
    let shown = inspect(&archive, &none).unwrap().manifest;
    install_at(&archive, &root, &none, shown, false, &mut |step| {
        if step == "extraite" {
            inside = Some((install(&archive, &root, &none), clean(&root)));
        }
    })
    .unwrap();
    let (second, cleaned) = inside.unwrap();
    assert!(matches!(second, Err(InstallError::Busy)));
    assert!(matches!(cleaned, Err(InstallError::Busy)));
    assert!(seen(&root, "ami.meteo").is_ok());
}

/// En-tête accepté pour un fichier.
fn entry(path: &str, bytes: &[u8]) -> (Header, Vec<u8>) {
    let mut h = Header::new_ustar();
    h.set_path(path).unwrap();
    h.set_entry_type(EntryType::Regular);
    h.set_size(bytes.len() as u64);
    h.set_mode(0o644);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(0);
    h.set_cksum();
    (h, bytes.to_vec())
}

/// Archive au bon format, avec ces fichiers vides en plus. `key` la signe.
fn with_empty(at: &Path, id: &str, paths: &[String], key: Option<&SigningKey>) -> PathBuf {
    let calm = ("data/calme.toml".to_owned(), CALM.as_bytes());
    let mut files: Vec<_> = paths.iter().map(|p| (p.clone(), &b""[..])).collect();
    files.push(calm);
    files.sort();
    let listed = files.iter().map(|(path, bytes)| {
        let (size, hash) = (bytes.len(), blake3::hash(bytes).to_hex());
        format!("[[file]]\npath = \"{path}\"\nbytes = {size}\nblake3 = \"b3:{hash}\"\norigin = \"x\"\nlicense = \"x\"\n")
    });
    let manifest = head(id, "1.0.0") + &listed.collect::<String>();
    let mut all = vec![entry("extension.toml", manifest.as_bytes())];
    if let Some(key) = key {
        let signature = key.sign(&message(manifest.as_bytes())).to_bytes();
        all.push(entry(SIGNATURE, &signature));
    }
    // Refusés avant leurs fichiers : l'archive peut s'arrêter au manifeste.
    if files.len() < 1_000 {
        all.extend(files.iter().map(|(path, bytes)| entry(path, bytes)));
    }
    let out = at.join("liste.dext");
    fs::write(&out, gzip(&raw(&all))).unwrap();
    out
}

/// Un petit manifeste ne fait ni des millions de dossiers, ni des centaines de Mio en mémoire. Même
/// signé, il n'apporte pas de code.
#[test]
fn a_manifest_cannot_ask_for_too_much_or_for_code() {
    let at = fresh("bornes");
    let root = at.join("racine");
    let key = throwaway(1);
    let keys = known(&key, false);
    let refused = |paths: &[String], why: &str| {
        for (id, key) in [("ami.x", None), ("etherfpv.x", Some(&key))] {
            let refused = install(&with_empty(&at, id, paths, key), &root, &keys);
            let refused = refused.unwrap_err().to_string();
            assert!(refused.contains(why), "« {why} » attendu : {refused}");
            assert!(!root.exists());
        }
    };
    let deep = |levels: usize| format!("{}x.toml", "a/".repeat(levels));
    refused(&[deep(8)], "chemin");
    for name in [
        "plugin.so",
        "z.pak",
        "z.utoc",
        "a.uasset",
        "lancer.sh",
        "toml",
        "x.TOML",
    ] {
        refused(&[format!("data/{name}")], "sont permis");
    }
    for name in ["a\\u001b[2Jb.toml", "a\\u202Eb.toml"] {
        let shown = install(
            &with_empty(&at, "ami.x", &[format!("data/{name}")], None),
            &root,
            &keys,
        );
        let shown = shown.unwrap_err().to_string();
        assert!(content_id::is_line(&shown, 1_000), "{shown:?}");
    }
    let broad: Vec<_> = (0..2_000).map(|i| format!("{i}/x.toml")).collect();
    let signed = |paths| inspect(&with_empty(&at, "etherfpv.x", paths, Some(&key)), &keys);
    let refusal = signed(&broad).unwrap_err().to_string();
    assert!(refusal.contains("2000 dossiers"), "{refusal}");
    // Les témoins, à la limite.
    signed(&broad[..1_999]).unwrap();
    signed(&[deep(7)]).unwrap();
    install(&with_empty(&at, "ami.x", &[deep(7)], None), &root, &keys).unwrap();

    // Refusé sans être interprété : ce n'est même pas du TOML.
    let long = "[".repeat((256 << 10) + 1);
    let archive = at.join("long.dext");
    fs::write(
        &archive,
        gzip(&raw(&[entry("extension.toml", long.as_bytes())])),
    )
    .unwrap();
    let refusal = inspect(&archive, &keys).unwrap_err();
    assert!(matches!(refusal, InstallError::Refused(_)), "{refusal}");
}

/// Ce qui traîne dans la racine, de n'importe quel type, ne bloque rien, et un lien n'est pas suivi.
#[test]
fn leftovers_of_any_kind_never_block() {
    let at = fresh("restes");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    let away = at.join("ailleurs");
    write(away.join("precieux.txt"), b"intact");
    type Make<'a> = &'a dyn Fn(&Path);
    let kinds: [(&str, Make); 5] = [
        ("fichier", &|p| fs::write(p, "x").unwrap()),
        ("dossier", &|p| write(p.join("a/b"), b"x")),
        ("lien vers un dossier", &|p| symlink(&away, p).unwrap()),
        ("lien cassé", &|p| symlink("absent", p).unwrap()),
        ("prise", &|p| drop(UnixListener::bind(p).unwrap())),
    ];
    let places = [
        ".retire-0",
        ".en-cours-0",
        "ami.meteo/1.0.0",
        "ami.meteo/0.9.0",
        "ami.meteo/etat.toml",
        "ami.meteo/.etat.toml.part",
    ];
    for (i, (kind, make)) in kinds.iter().enumerate() {
        for (j, place) in places.iter().enumerate() {
            // Chemin court : celui d'une prise tient en 108 octets.
            let root = std::env::temp_dir().join(format!("dext-{}-{i}{j}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let path = root.join(place);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            make(&path);
            clean(&root).unwrap_or_else(|e| panic!("{kind}, {place}, nettoyer : {e}"));
            // Un état illisible fait tout garder ; le reste s'efface.
            let kept = place.contains("etat.toml");
            let gone = fs::symlink_metadata(&path).is_err();
            assert!(gone || kept, "{kind}, {place} : reste");
            install(&archive, &root, &none).unwrap_or_else(|e| panic!("{kind}, {place} : {e}"));
            assert_eq!(
                seen(&root, "ami.meteo"),
                Ok(("1.0.0".into(), 7)),
                "{kind}, {place}"
            );
            remove(&root, "ami.meteo").unwrap();
            assert_eq!(tree(&root), BTreeMap::new(), "{kind}, {place}");
            assert_eq!(fs::read(away.join("precieux.txt")).unwrap(), b"intact");
            fs::remove_dir_all(&root).unwrap();
        }
    }
}

/// Un reste que le système refuse d'effacer se dit, et ne gêne personne, pas même son extension.
#[test]
fn what_cannot_be_erased_is_told_and_blocks_nothing() {
    let none = Keys::default();
    for place in [".retire-0", ".en-cours-0", "ami.meteo/0.9.0"] {
        // Un essai manqué laisse des dossiers fermés.
        let old = Path::new(env!("OUT_DIR")).join("essais/bloque");
        open_folders(&old);
        let at = fresh("bloque");
        let root = at.join("racine");
        let make = |id, version| packed(&source(&at, id, version, 7));
        install(&make("ami.meteo", "1.0.0"), &root, &none).unwrap();
        // Un dossier fermé à l'écriture garde ses fichiers.
        let closed = root.join(place).join("ferme");
        write(closed.join("x"), b"");
        let right = |mode| fs::set_permissions(&closed, Permissions::from_mode(mode)).unwrap();
        right(0o500);
        for _ in 0..2 {
            let told = clean(&root).unwrap();
            let named = matches!(&told[..], [InstallError::Stuck(p)] if *p == root.join(place));
            assert!(named, "{told:?}");
        }
        for (id, version) in [("ami.meteo", "1.1.0"), ("ami.autre", "1.0.0")] {
            install(&make(id, version), &root, &none).unwrap();
            assert_eq!(seen(&root, id), Ok((version.into(), 7)), "{place}");
            remove(&root, id).unwrap();
            assert!(!root.join(id).exists());
        }
        // Retirée avec son reste : il est maintenant ailleurs, et se dit toujours.
        assert_eq!(clean(&root).unwrap().len(), 1, "{place}");
        for entry in fs::read_dir(&root).unwrap() {
            let closed = entry.unwrap().path().join("ferme");
            let _ = fs::set_permissions(&closed, Permissions::from_mode(0o700));
            let _ = fs::set_permissions(
                closed.with_file_name("0.9.0").join("ferme"),
                Permissions::from_mode(0o700),
            );
        }
        assert!(clean(&root).unwrap().is_empty());
        assert_eq!(tree(&root), BTreeMap::new());
    }
}

/// Aucun dossier à nous n'est un lien : ce qu'il y a derrière appartient au joueur.
#[test]
fn a_link_in_place_of_our_folders_never_reaches_the_players_files() {
    let key = throwaway(1);
    let keys = known(&key, false);
    let id = "etherfpv.essai";
    for place in [
        ".vues",
        ".vue-etherfpv.essai",
        ".retire-0",
        ".en-cours-0",
        "etherfpv.essai",
        "etherfpv.essai/1.0.0",
    ] {
        let at = fresh("lien");
        let root = at.join("racine");
        let dir = source(&at, id, "1.0.0", 7);
        sign(&dir, &key);
        // Mêmes noms que les nôtres, au cas où le lien serait suivi.
        let away = at.join("ailleurs");
        for name in [id, "1.0.0", "0.9.0", ".etat.toml.part"] {
            write(away.join(name).join("precieux.txt"), b"intact");
        }
        for entry in ["extension.toml", "extension.sig", "data/calme.toml"] {
            write(away.join(entry), &fs::read(dir.join(entry)).unwrap());
        }
        let before = tree(&away);
        let link = root.join(place);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&away, &link).unwrap();
        clean(&root).unwrap();
        assert_eq!(tree(&away), before, "{place}, nettoyer");
        let done = install(&packed(&dir), &root, &keys);
        if place == id {
            assert!(matches!(done, Err(InstallError::Refused(_))), "{done:?}");
        } else {
            assert!(done.is_ok(), "{place} : {done:?}");
            assert!(!root.join(id).join("1.0.0").is_symlink(), "{place}");
            remove(&root, id).unwrap();
        }
        assert_eq!(tree(&away), before, "{place}, installer puis retirer");
    }
}

/// Même avec un contenu exact : il changerait sans nous.
#[test]
fn an_installed_version_replaced_by_a_link_is_not_opened() {
    let at = fresh("version-lien");
    let root = at.join("racine");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    install(&archive, &root, &none).unwrap();
    let (version, away) = (root.join("ami.meteo/1.0.0"), at.join("ailleurs"));
    fs::rename(&version, &away).unwrap();
    symlink(&away, &version).unwrap();
    let before = tree(&away);
    assert!(
        seen(&root, "ami.meteo")
            .unwrap_err()
            .contains("1.0.0/ manque")
    );
    install(&archive, &root, &none).unwrap();
    assert!(is_folder(&version) && seen(&root, "ami.meteo").is_ok());
    assert_eq!(tree(&away), before);
}

#[test]
fn a_mount_below_the_root_is_found() {
    let table = b"22 1 0:20 / / rw - ext4 a rw\n30 22 8:1 /x /jeu/ext rw - ext4 a rw\n\
        31 22 8:1 /x /jeu/extra rw - ext4 a rw\n32 22 8:1 /x /jeu/un\\040\\134dossier/a rw - ext4 a rw\n";
    let found = |root: &str| crate::install::mounted_below(table, Path::new(root));
    // La racine elle-même peut être un disque du joueur.
    assert_eq!(found("/jeu/ext"), None);
    assert_eq!(
        found("/jeu/un \\dossier"),
        Some("/jeu/un \\dossier/a".into())
    );
    assert_eq!(found("/jeu"), Some("/jeu/ext".into()));
}

/// Un verrou qui n'est pas un fichier se dit, sans attendre ni rien toucher.
#[test]
fn a_lock_that_is_not_a_file_is_refused_at_once() {
    let at = fresh("verrou");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    type Make<'a> = &'a dyn Fn(&Path);
    let away = at.join("ailleurs");
    let kinds: [Make; 3] = [
        &|p| fs::create_dir(p).unwrap(),
        &|p| symlink(&away, p).unwrap(),
        &|p| {
            let path = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
            // SAFETY : chemin fini par un zéro, vivant pendant l'appel.
            assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        },
    ];
    for make in kinds {
        let root = at.join("racine");
        fs::create_dir(&root).unwrap();
        make(&root.join(".verrou"));
        for refused in [
            install(&archive, &root, &none).map(drop),
            clean(&root).map(drop),
        ] {
            let e = refused.unwrap_err();
            assert!(
                e.to_string().contains(".verrou n'est pas un fichier"),
                "{e}"
            );
        }
        assert!(!away.exists() && !root.join("ami.meteo").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}

/// Ce que le joueur a vu est ce qui s'installe.
#[test]
fn an_archive_swapped_after_being_shown_is_refused() {
    let at = fresh("echange");
    let root = at.join("racine");
    let none = Keys::default();
    let archive = packed(&source(&at, "ami.meteo", "1.0.0", 7));
    let shown = inspect(&archive, &none).unwrap().manifest;
    fs::copy(packed(&source(&at, "ami.meteo", "1.0.0", 8)), &archive).unwrap();
    let refused = crate::install(&archive, &root, &none, shown, true);
    assert!(
        matches!(refused, Err(InstallError::Archive(_))),
        "{refused:?}"
    );
    assert!(!root.exists());

    // Un lien pourrait changer de cible, ou mener à un fichier que le joueur n'a pas posé.
    let link = at.join("lien.dext");
    symlink(&archive, &link).unwrap();
    assert!(matches!(inspect(&link, &none), Err(InstallError::Io(..))));
    inspect(&archive, &none).unwrap();
}

#[test]
fn an_old_signed_version_never_comes_back_quietly() {
    let at = fresh("ancienne");
    let root = at.join("racine");
    let key = throwaway(1);
    let keys = known(&key, false);
    let make = |version, seed| {
        let dir = source(&at, "etherfpv.essai", version, seed);
        sign(&dir, &key);
        packed(&dir)
    };
    let (old, new) = (make("1.9.0", 1), make("1.10.0", 2));
    let state = root.join("etherfpv.essai/etat.toml");
    let harms: [(&str, &dyn Fn()); 3] = [
        ("état abîmé", &|| fs::write(&state, "x").unwrap()),
        ("état effacé", &|| fs::remove_file(&state).unwrap()),
        ("retirée", &|| remove(&root, "etherfpv.essai").unwrap()),
    ];
    let shown = |archive: &Path| inspect(archive, &keys).unwrap().manifest;
    for (name, harm) in harms {
        install(&new, &root, &keys).unwrap();
        harm();
        clean(&root).unwrap();
        assert_eq!(
            newer(&root, "etherfpv.essai", "1.9.0").as_deref(),
            Some("1.10.0")
        );
        let refused = install(&old, &root, &keys);
        assert!(
            matches!(&refused, Err(InstallError::Older(v)) if v == "1.10.0"),
            "{name} : {refused:?}"
        );
        // Le joueur confirme : il reste maître chez lui, et la question ne revient plus.
        crate::install(&old, &root, &keys, shown(&old), true).unwrap();
        remove(&root, "etherfpv.essai").unwrap();
        install(&old, &root, &keys).unwrap();
        install(&new, &root, &keys).unwrap();
    }

    // Revenu à l'ancienne, abîmée ensuite : la réparer ne demande rien.
    assert_eq!(restore(&root, "etherfpv.essai", &keys).unwrap(), "1.9.0");
    fs::write(root.join("etherfpv.essai/1.9.0/data/calme.toml"), "x").unwrap();
    install(&old, &root, &keys).unwrap();
    // Une fiche absurde ne bloque rien pour toujours.
    remove(&root, "etherfpv.essai").unwrap();
    let note = root.join(".vue-etherfpv.essai");
    fs::write(&note, "65535.65535.65535").unwrap();
    crate::install(&new, &root, &keys, shown(&new), true).unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), "1.10.0");
}

#[test]
fn a_game_without_keys_says_so() {
    let at = fresh("sans-cle");
    let dir = source(&at, "etherfpv.essai", "1.0.0", 7);
    sign(&dir, &throwaway(1));
    let refused = inspect(&packed(&dir), &Keys::default()).unwrap_err();
    assert!(
        refused.to_string().contains("compilé sans clé"),
        "{refused}"
    );
}
