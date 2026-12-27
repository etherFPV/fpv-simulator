use drone_profile::*;
use glam::{DQuat, DVec3};
use std::fs;
use std::path::{Path, PathBuf};

/// Dossier vide, hors du dépôt : celui-ci est relié à un serveur, donc refusé.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drone-profile-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn conditions() -> Conditions {
    Conditions {
        map_hash: "carte".into(),
        rules_blake3: "règles".into(),
        params_blake3: "drone".into(),
        physics_version: "1.0.0".into(),
        flight: "acro".into(),
        device: RADIO.into(),
        world: "etherfpv.base/terre".into(),
        weather: None,
        damage: DAMAGE_OFF.into(),
        damage_hash: None,
    }
}

fn record(ns: u64) -> Record {
    Record {
        ns,
        unix_s: 1_800_000_000,
        splits_ns: vec![ns / 2, ns],
        unranked: vec![],
        ghost: None,
        labels: Labels::default(),
    }
}

fn ghost(x: f64) -> Ghost {
    let mut ghost = Ghost::default();
    for k in 0..5 {
        ghost.push(k * 10_000_000, DVec3::X * x, DQuat::IDENTITY);
    }
    ghost
}

fn open(root: &Path) -> Profile {
    let (profile, notices) = Profile::open(root, "pilote").unwrap();
    assert!(notices.is_empty(), "{notices:?}");
    profile
}

fn lap_ns(profile: &Profile) -> Option<u64> {
    profile.best(&conditions(), Best::Lap).map(|r| r.ns)
}

fn revision(root: &Path, rev: u32) -> PathBuf {
    let key = conditions().key();
    root.join(format!("profiles/pilote/records/{key}/rev/{rev:06}.json"))
}

#[test]
fn each_condition_separates() {
    fn windy(c: &mut Conditions) -> &mut WeatherKey {
        c.weather.insert(WeatherKey {
            scenario_blake3: "rafales".into(),
            seed: 1,
            shelter: 0.0,
        })
    }
    fn hurt(c: &mut Conditions, level: &str, hash: &str) {
        c.damage = level.into();
        c.damage_hash = Some(hash.into());
    }
    let changes: [fn(&mut Conditions); 15] = [
        |_| {},
        |c| c.map_hash += "2",
        |c| c.rules_blake3 += "2",
        |c| c.params_blake3 += "2",
        |c| c.physics_version = "1.1.0".into(),
        |c| c.flight = "assisted".into(),
        |c| c.device = GAMEPAD.into(),
        |c| c.world = "mars".into(),
        |c| windy(c).seed = 1,
        |c| windy(c).seed = 2,
        |c| windy(c).shelter = 0.5,
        |c| windy(c).scenario_blake3 = "brise".into(),
        |c| hurt(c, "simplified", "a"),
        |c| hurt(c, "simplified", "b"),
        |c| hurt(c, "realistic", "a"),
    ];
    let keys = changes.map(|change| {
        let mut c = conditions();
        change(&mut c);
        c.key()
    });
    for (i, key) in keys.iter().enumerate() {
        assert!(!keys[..i].contains(key), "changement {i} sans effet");
    }

    // Dégâts désactivés : la solidité du drone ne compte pas.
    let mut c = conditions();
    c.damage_hash = Some("a".into());
    assert_eq!(c.key(), conditions().key());
}

/// La clé nomme un fichier du joueur : la changer cacherait tous ses records.
#[test]
fn the_key_never_changes() {
    let full = Conditions {
        weather: Some(WeatherKey {
            scenario_blake3: "rafales".into(),
            seed: 1,
            shelter: 0.5,
        }),
        damage: "simplified".into(),
        damage_hash: Some("solidité".into()),
        ..conditions()
    };
    assert_eq!(
        full.key(),
        "ab0d93be826c38509a4908c3caf7a9ec70a2caabf6ea38c99a8e2e268dea918c"
    );
}

#[test]
fn labels_do_not_separate() {
    let root = folder("etiquettes");
    let mut profile = open(&root);
    let mut first = record(20_000);
    first.labels.map_version = "1.0.0".into();
    let mut same = record(20_000);
    same.labels.map_version = "1.1.0".into();
    let c = conditions();
    assert!(profile.submit(&c, Best::Lap, first.clone(), None).unwrap());
    assert!(!profile.submit(&c, Best::Lap, same, None).unwrap());
    assert!(!profile.submit(&c, Best::Lap, record(20_001), None).unwrap());
    assert!(
        profile
            .submit(&c, Best::ThreeLaps, record(70_000), None)
            .unwrap()
    );
    assert_eq!(profile.best(&c, Best::Lap), Some(&first));
    let again = open(&root);
    assert_eq!(again.best(&c, Best::Lap), Some(&first));
    assert_eq!(again.best(&c, Best::ThreeLaps).unwrap().ns, 70_000);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn only_honest_times_are_kept() {
    let root = folder("refus");
    let mut profile = open(&root);
    let with = |reason| Record {
        unranked: vec![reason],
        ..record(10_000)
    };
    let keyboard = Conditions {
        device: "other".into(),
        ..conditions()
    };
    let mut refused = |c: &Conditions, r| {
        let answer = profile.submit(c, Best::Lap, r, None);
        assert!(
            matches!(answer, Err(ProfileError::Refused(_))),
            "{answer:?}"
        );
    };
    refused(&conditions(), with(Reason::Slowed));
    refused(&conditions(), with(Reason::Frozen));
    refused(&keyboard, record(10_000));
    refused(&conditions(), record(0));

    // Vent, dégâts, autre monde : record personnel étiqueté.
    let c = conditions();
    assert!(
        profile
            .submit(&c, Best::Lap, with(Reason::Weather), None)
            .unwrap()
    );
    assert!(!profile.best(&c, Best::Lap).unwrap().ranked());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cut_during_a_save() {
    let root = folder("coupure");
    let c = conditions();
    let mut profile = open(&root);
    let first = ghost(1.0);
    assert!(
        profile
            .submit(&c, Best::Lap, record(20_000), Some(&first))
            .unwrap()
    );
    let intact = || {
        let profile = open(&root);
        let old = profile.best(&c, Best::Lap).unwrap();
        assert_eq!(old.ns, 20_000);
        assert_eq!(profile.ghost(old).unwrap(), first);
    };

    // Fantôme impossible à écrire : le record ne doit pas l'être non plus.
    let ghosts = root.join("profiles/pilote/ghosts");
    let aside = root.join("aside");
    fs::rename(&ghosts, &aside).unwrap();
    fs::write(&ghosts, "").unwrap();
    let failed = profile.submit(&c, Best::Lap, record(19_000), Some(&ghost(2.0)));
    assert!(matches!(failed, Err(ProfileError::Io(..))), "{failed:?}");
    fs::remove_file(&ghosts).unwrap();
    fs::rename(&aside, &ghosts).unwrap();
    intact();

    // Coupure après le fantôme, pendant l'écriture de la fiche.
    let part = revision(&root, 2).with_file_name(".part");
    fs::create_dir(&part).unwrap();
    let failed = profile.submit(&c, Best::Lap, record(19_000), Some(&ghost(2.0)));
    assert!(matches!(failed, Err(ProfileError::Store(_))), "{failed:?}");
    assert_eq!(fs::read_dir(&ghosts).unwrap().count(), 2);
    intact();
    fs::remove_dir(&part).unwrap();
    fs::write(&part, "{\"schema\":1,").unwrap();
    intact();

    // Les restes ne gênent pas l'écriture suivante.
    assert!(
        profile
            .submit(&c, Best::Lap, record(18_000), Some(&ghost(3.0)))
            .unwrap()
    );
    let profile = open(&root);
    let new = profile.best(&c, Best::Lap).unwrap();
    assert_eq!(profile.ghost(new).unwrap(), ghost(3.0));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn damaged_document() {
    let root = folder("abime");
    let c = conditions();
    let mut profile = open(&root);
    for ns in [20_000, 19_000] {
        assert!(profile.submit(&c, Best::Lap, record(ns), None).unwrap());
    }
    // Un seul chiffre changé : toujours du JSON, mais un temps jamais volé.
    let last = revision(&root, 2);
    let text = fs::read_to_string(&last).unwrap();
    let forged = text.replacen("19000", "11000", 1);
    assert_ne!(forged, text);
    for bytes in [forged.as_bytes(), &text.as_bytes()[..50], b"", b"\xff\0"] {
        fs::write(&last, bytes).unwrap();
        let (profile, notices) = Profile::open(&root, "pilote").unwrap();
        assert_eq!(lap_ns(&profile), Some(20_000));
        assert!(
            matches!(notices[..], [Notice::Damaged { rev: 2, .. }]),
            "{notices:?}"
        );
    }
    // Le record suivant s'écrit après la révision abîmée, qui reste en place.
    let (mut profile, _) = Profile::open(&root, "pilote").unwrap();
    assert!(profile.submit(&c, Best::Lap, record(18_000), None).unwrap());
    assert_eq!(fs::read(&last).unwrap(), b"\xff\0");
    assert_eq!(lap_ns(&open(&root)), Some(18_000));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_newer_document_is_left_alone() {
    let root = folder("recent");
    let c = conditions();
    let mut profile = open(&root);
    assert!(profile.submit(&c, Best::Lap, record(20_000), None).unwrap());
    let newer = r#"{"schema":2,"inconnu":true}"#;
    fs::write(revision(&root, 2), newer).unwrap();

    let answer = profile.submit(&c, Best::Lap, record(10_000), None);
    assert!(matches!(answer, Err(ProfileError::Newer(2))), "{answer:?}");
    let (mut profile, notices) = Profile::open(&root, "pilote").unwrap();
    assert!(
        matches!(
            notices[..],
            [Notice::Unreadable {
                why: ProfileError::Newer(2),
                ..
            }]
        ),
        "{notices:?}"
    );
    assert_eq!(lap_ns(&profile), None);
    assert!(!revision(&root, 3).exists());
    assert_eq!(fs::read_to_string(revision(&root, 2)).unwrap(), newer);

    // Les autres records restent utilisables.
    let other = Conditions {
        device: GAMEPAD.into(),
        ..conditions()
    };
    assert!(
        profile
            .submit(&other, Best::Lap, record(30_000), None)
            .unwrap()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn two_games_keep_the_best_time() {
    let root = folder("deux-jeux");
    // Ouverts avant toute écriture : aucun ne connaît les temps de l'autre.
    let mut games: Vec<_> = (0..8).map(|_| open(&root)).collect();
    std::thread::scope(|s| {
        for (k, game) in (0u64..).zip(&mut games) {
            s.spawn(move || {
                for ns in [20_000 - k, 10_000 + k] {
                    let trace = ghost(ns as f64);
                    game.submit(&conditions(), Best::Lap, record(ns), Some(&trace))
                        .unwrap();
                }
            });
        }
    });
    let profile = open(&root);
    assert_eq!(lap_ns(&profile), Some(10_000));
    let best = profile.best(&conditions(), Best::Lap).unwrap();
    assert_eq!(profile.ghost(best).unwrap(), ghost(10_000.0));
    // Un jeu resté ouvert apprend le meilleur temps en proposant le sien.
    let late = &mut games[7];
    assert!(
        !late
            .submit(&conditions(), Best::Lap, record(15_000), None)
            .unwrap()
    );
    assert_eq!(lap_ns(late), Some(10_000));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_damaged_ghost_is_said() {
    let root = folder("fantome");
    let c = conditions();
    let mut profile = open(&root);
    assert!(
        profile
            .submit(&c, Best::Lap, record(20_000), Some(&ghost(1.0)))
            .unwrap()
    );
    let best = profile.best(&c, Best::Lap).unwrap().clone();
    let file = format!(
        "profiles/pilote/ghosts/{}.dsghost",
        best.ghost.as_ref().unwrap()
    );
    let mut bytes = fs::read(root.join(&file)).unwrap();
    bytes[20] ^= 1;
    fs::write(root.join(&file), bytes).unwrap();
    assert!(matches!(profile.ghost(&best), Err(ProfileError::Ghost(_))));
    let outside = Record {
        ghost: Some("../../secret".into()),
        ..best
    };
    assert!(matches!(
        profile.ghost(&outside),
        Err(ProfileError::Ghost(_))
    ));
    for id in ["..", "a/b", ""] {
        assert!(matches!(Profile::open(&root, id), Err(ProfileError::Id(_))));
    }
    fs::remove_dir_all(root).unwrap();
}
