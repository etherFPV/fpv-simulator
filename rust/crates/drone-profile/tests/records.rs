use doc_store::StoreError;
use drone_profile::*;
use glam::{DQuat, DVec3};
use std::fs;
use std::os::unix::fs::symlink;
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

/// Toutes les conditions remplies.
fn full() -> Conditions {
    Conditions {
        weather: Some(WeatherKey {
            scenario_blake3: "rafales".into(),
            seed: 1,
            shelter: 0.5,
            obstacles: false,
        }),
        damage: "simplified".into(),
        damage_hash: Some("solidité".into()),
        ..conditions()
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

/// Propose un temps, sans note attendue.
fn kept(p: &mut Profile, c: &Conditions, what: Best, r: Record, ghost: Option<&Ghost>) -> bool {
    let saved = p.submit(c, what, r, ghost).unwrap();
    assert!(saved.notices.is_empty(), "{:?}", saved.notices);
    saved.beaten
}

fn ghosts(root: &Path) -> PathBuf {
    root.join("profiles/pilote/ghosts")
}

fn lap_ns(profile: &Profile) -> Option<u64> {
    profile.best(&conditions(), Best::Lap, true).map(|r| r.ns)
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
            obstacles: false,
        })
    }
    fn hurt(c: &mut Conditions, level: &str, hash: &str) {
        c.damage = level.into();
        c.damage_hash = Some(hash.into());
    }
    let changes: [fn(&mut Conditions); 16] = [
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
        |c| windy(c).obstacles = true,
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

    // Un record d'avant garde sa clé : le champ ajouté ne s'écrit que s'il sert.
    let mut c = conditions();
    windy(&mut c);
    assert!(!serde_json::to_string(&c).unwrap().contains("obstacles"));

    // -0,0 et 0,0 : le même abri.
    let sheltered = |shelter| {
        let mut c = conditions();
        windy(&mut c).shelter = shelter;
        c.key()
    };
    assert_eq!(sheltered(-0.0), sheltered(0.0));

    // Dégâts désactivés : la solidité du drone ne compte pas.
    let mut c = conditions();
    c.damage_hash = Some("a".into());
    assert_eq!(c.key(), conditions().key());
}

/// La clé nomme un fichier du joueur : la changer cacherait tous ses records.
#[test]
fn the_key_never_changes() {
    assert_eq!(
        full().key(),
        "ab0d93be826c38509a4908c3caf7a9ec70a2caabf6ea38c99a8e2e268dea918c"
    );
}

/// Un record sans nom de carte, ou d'autres choix, ne doit rien faire dire.
#[test]
fn a_record_of_another_map_version_is_known() {
    let root = folder("autre-version");
    let mut profile = open(&root);
    let old = conditions();
    let mut new = conditions();
    new.map_hash += "2";
    assert!(kept(&mut profile, &old, Best::Lap, record(20_000), None));
    let known = |c: &Conditions, map| open(&root).has_other_map(c, map);
    assert!(!known(&new, "etherfpv.base/bando"), "carte sans nom");
    let mut named = record(19_000);
    named.labels.map = "etherfpv.base/bando".into();
    assert!(kept(&mut profile, &old, Best::Lap, named, None));
    assert!(known(&new, "etherfpv.base/bando"));
    assert!(!known(&new, "etherfpv.base/piece"));
    assert!(!known(&old, "etherfpv.base/bando"), "même version");
    new.params_blake3 += "2";
    assert!(!known(&new, "etherfpv.base/bando"), "autre drone");
    fs::remove_dir_all(root).unwrap();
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
    assert!(kept(&mut profile, &c, Best::Lap, first.clone(), None));
    assert!(!kept(&mut profile, &c, Best::Lap, same, None));
    assert!(!kept(&mut profile, &c, Best::Lap, record(20_001), None));
    assert!(kept(
        &mut profile,
        &c,
        Best::ThreeLaps,
        record(70_000),
        None
    ));
    assert_eq!(profile.best(&c, Best::Lap, true), Some(&first));
    let again = open(&root);
    assert_eq!(again.best(&c, Best::Lap, true), Some(&first));
    assert_eq!(again.best(&c, Best::ThreeLaps, true).unwrap().ns, 70_000);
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
    for shelter in [f64::NAN, -0.1, 1.1] {
        let weather = Some(WeatherKey {
            scenario_blake3: "rafales".into(),
            seed: 1,
            shelter,
            obstacles: false,
        });
        let c = Conditions {
            weather,
            ..conditions()
        };
        refused(&c, record(10_000));
    }
    let unknown_solidity = Conditions {
        damage: "simplified".into(),
        ..conditions()
    };
    refused(&unknown_solidity, record(10_000));

    // Vent, dégâts, autre monde : record personnel étiqueté.
    let c = conditions();
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        with(Reason::Weather),
        None
    ));
    assert!(!profile.best(&c, Best::Lap, false).unwrap().ranked());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cut_during_a_save() {
    let root = folder("coupure");
    let c = conditions();
    let mut profile = open(&root);
    let first = ghost(1.0);
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(20_000),
        Some(&first)
    ));
    let intact = || {
        let profile = open(&root);
        let old = profile.best(&c, Best::Lap, true).unwrap();
        assert_eq!(old.ns, 20_000);
        assert_eq!(profile.ghost(&c, old).unwrap(), first);
    };

    // Coupure après le fantôme, pendant l'écriture de la fiche.
    let part = revision(&root, 2).with_file_name(".part");
    fs::create_dir(&part).unwrap();
    let failed = profile.submit(&c, Best::Lap, record(19_000), Some(&ghost(2.0)));
    assert!(matches!(failed, Err(ProfileError::Store(_))), "{failed:?}");
    assert_eq!(fs::read_dir(ghosts(&root)).unwrap().count(), 2);
    intact();
    fs::remove_dir(&part).unwrap();
    fs::write(&part, "{\"schema\":1,").unwrap();
    intact();

    // Les restes ne gênent pas l'écriture suivante.
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(18_000),
        Some(&ghost(3.0))
    ));
    let profile = open(&root);
    let new = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&c, new).unwrap(), ghost(3.0));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn damaged_document() {
    let root = folder("abime");
    let c = conditions();
    let mut profile = open(&root);
    for ns in [20_000, 19_000] {
        assert!(kept(&mut profile, &c, Best::Lap, record(ns), None));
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
    let saved = profile.submit(&c, Best::Lap, record(18_000), None);
    assert!(saved.unwrap().beaten);
    assert_eq!(fs::read(&last).unwrap(), b"\xff\0");
    assert_eq!(lap_ns(&open(&root)), Some(18_000));
    fs::remove_dir_all(root).unwrap();
}

/// Un autre style ou une autre ambiance : le même record à battre, et la note dit comment il a été vu.
#[test]
fn style_and_look_are_only_a_note() {
    let root = folder("ambiance");
    let c = conditions();
    let mut seen = record(20_000);
    seen.labels.style = Some("manga".into());
    seen.labels.look = Some("evening".into());
    let mut profile = open(&root);
    assert!(kept(&mut profile, &c, Best::Lap, seen.clone(), None));
    // Plus lent, sans ambiance : c'est le même record, il n'est pas battu.
    assert!(!kept(&mut profile, &c, Best::Lap, record(30_000), None));
    let again = open(&root);
    assert_eq!(again.best(&c, Best::Lap, true).unwrap().labels, seen.labels);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_newer_document_is_left_alone() {
    let root = folder("recent");
    let c = conditions();
    let mut profile = open(&root);
    assert!(kept(&mut profile, &c, Best::Lap, record(20_000), None));
    let newer = r#"{"schema":4,"inconnu":true}"#;
    fs::write(revision(&root, 2), newer).unwrap();

    let answer = profile.submit(&c, Best::Lap, record(10_000), None);
    assert!(matches!(answer, Err(ProfileError::Newer(4))), "{answer:?}");
    let (mut profile, notices) = Profile::open(&root, "pilote").unwrap();
    assert!(
        matches!(
            notices[..],
            [Notice::Unreadable {
                why: ProfileError::Newer(4),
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
    assert!(kept(&mut profile, &other, Best::Lap, record(30_000), None));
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
                    kept(game, &conditions(), Best::Lap, record(ns), Some(&trace));
                }
            });
        }
    });
    let profile = open(&root);
    assert_eq!(lap_ns(&profile), Some(10_000));
    let best = profile.best(&conditions(), Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&conditions(), best).unwrap(), ghost(10_000.0));
    // Les fantômes des perdants sont partis.
    assert!(fs::read_dir(ghosts(&root)).unwrap().count() <= 2);
    // Un jeu resté ouvert apprend le meilleur temps en proposant le sien.
    let late = &mut games[7];
    assert!(!kept(late, &conditions(), Best::Lap, record(15_000), None));
    assert_eq!(lap_ns(late), Some(10_000));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_damaged_ghost_is_said() {
    let root = folder("fantome");
    let c = conditions();
    let mut profile = open(&root);
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(20_000),
        Some(&ghost(1.0))
    ));
    let best = profile.best(&c, Best::Lap, true).unwrap().clone();
    let file = format!(
        "profiles/pilote/ghosts/{}.dsghost",
        best.ghost.as_ref().unwrap()
    );
    let good = fs::read(root.join(&file)).unwrap();
    let mut changed = good.clone();
    changed[20] ^= 1;
    for bytes in [&changed[..], &good[..good.len() / 2], b""] {
        fs::write(root.join(&file), bytes).unwrap();
        assert!(matches!(
            profile.ghost(&c, &best),
            Err(ProfileError::Ghost(_))
        ));
    }
    let outside = Record {
        ghost: Some("../../secret".into()),
        ..best
    };
    assert!(matches!(
        profile.ghost(&c, &outside),
        Err(ProfileError::Ghost(_))
    ));
    for id in ["..", "a/b", ""] {
        assert!(matches!(Profile::open(&root, id), Err(ProfileError::Id(_))));
    }
    fs::remove_dir_all(root).unwrap();
}

/// Un temps non classé n'empêche ni ne remplace un temps classé.
#[test]
fn unranked_times_stay_apart() {
    let root = folder("non-classe");
    let c = conditions();
    let mut profile = open(&root);
    let unranked = |ns| Record {
        unranked: vec![Reason::Mode],
        ..record(ns)
    };
    assert!(kept(&mut profile, &c, Best::Lap, unranked(10_000), None));
    assert!(kept(&mut profile, &c, Best::Lap, record(20_000), None));
    assert!(kept(&mut profile, &c, Best::Lap, unranked(9_000), None));
    for profile in [&profile, &open(&root)] {
        assert_eq!(profile.best(&c, Best::Lap, true).unwrap().ns, 20_000);
        assert_eq!(profile.best(&c, Best::Lap, false).unwrap().ns, 9_000);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_record_survives_without_its_ghost() {
    let root = folder("sans-fantome");
    let c = conditions();
    let mut profile = open(&root);
    // Un fichier à la place du dossier : écriture impossible.
    fs::write(ghosts(&root), "").unwrap();
    let saved = profile
        .submit(&c, Best::Lap, record(20_000), Some(&ghost(1.0)))
        .unwrap();
    assert!(saved.beaten);
    assert!(
        matches!(saved.notices[..], [Notice::NoGhost(_)]),
        "{:?}",
        saved.notices
    );
    let (profile, _) = Profile::open(&root, "pilote").unwrap();
    let best = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!((best.ns, &best.ghost), (20_000, &None));
    fs::remove_dir_all(root).unwrap();
}

/// La fiche s'abîme pendant que le jeu tourne : il connaît encore le vrai record.
#[test]
fn damage_during_the_game_loses_nothing() {
    let root = folder("abime-en-jeu");
    let c = conditions();
    let mut profile = open(&root);
    for ns in [20_000, 10_000] {
        assert!(kept(&mut profile, &c, Best::Lap, record(ns), None));
    }
    fs::write(revision(&root, 2), "abîmé").unwrap();
    // Meilleur que la révision restante, moins bon que le record connu.
    let saved = profile.submit(&c, Best::Lap, record(15_000), None).unwrap();
    assert!(!saved.beaten);
    assert!(
        matches!(saved.notices[..], [Notice::Damaged { rev: 2, .. }]),
        "{:?}",
        saved.notices
    );
    assert_eq!(lap_ns(&profile), Some(10_000));
    // Et il l'a remis sur le disque, après la révision abîmée.
    assert_eq!(lap_ns(&open(&root)), Some(10_000));
    assert_eq!(fs::read_to_string(revision(&root, 2)).unwrap(), "abîmé");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn links_are_refused_and_said() {
    let root = folder("liens");
    let c = conditions();
    let mut profile = open(&root);
    assert!(kept(&mut profile, &c, Best::Lap, record(20_000), None));
    let sheet = root.join("profiles/pilote/records").join(c.key());
    let outside = root.join("ailleurs");
    fs::rename(&sheet, &outside).unwrap();
    symlink(&outside, &sheet).unwrap();
    fs::create_dir(root.join("autre")).unwrap();
    symlink(root.join("autre"), ghosts(&root)).unwrap();

    let (mut profile, notices) = Profile::open(&root, "pilote").unwrap();
    assert!(
        matches!(
            notices[..],
            [
                Notice::NoGhost(ProfileError::Store(StoreError::Unsafe(_))),
                Notice::Unreadable { .. }
            ]
        ),
        "{notices:?}"
    );
    let answer = profile.submit(&c, Best::Lap, record(10_000), None);
    assert!(matches!(
        answer,
        Err(ProfileError::Store(StoreError::Unsafe(_)))
    ));
    // Le lien des fantômes n'empêche pas les autres records, et rien n'est écrit derrière.
    let other = Conditions {
        device: GAMEPAD.into(),
        ..conditions()
    };
    let saved = profile
        .submit(&other, Best::Lap, record(10_000), Some(&ghost(1.0)))
        .unwrap();
    assert!(saved.beaten && matches!(saved.notices[..], [Notice::NoGhost(_)]));
    assert_eq!(fs::read_dir(root.join("autre")).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn only_the_last_two_ghosts_stay() {
    let root = folder("menage");
    let c = conditions();
    let mut profile = open(&root);
    // Le même tour est aussi le dernier d'une série : ce fantôme sert deux fois.
    let shared = ghost(1.0);
    assert!(kept(
        &mut profile,
        &c,
        Best::ThreeLaps,
        record(90_000),
        Some(&shared)
    ));
    let mut records = vec![];
    for (k, x) in (0u64..).zip([1.0, 2.0, 3.0, 4.0]) {
        let r = record(20_000 - k);
        assert!(kept(&mut profile, &c, Best::Lap, r, Some(&ghost(x))));
        records.push(profile.best(&c, Best::Lap, true).unwrap().clone());
    }
    assert!(!kept(
        &mut profile,
        &c,
        Best::Lap,
        record(30_000),
        Some(&ghost(9.0))
    ));
    assert_eq!(fs::read_dir(ghosts(&root)).unwrap().count(), 3);
    assert!(profile.ghost(&c, &records[1]).is_err());
    assert_eq!(profile.ghost(&c, &records[2]).unwrap(), ghost(3.0));
    assert_eq!(profile.ghost(&c, &records[3]).unwrap(), ghost(4.0));
    let series = profile.best(&c, Best::ThreeLaps, true).unwrap();
    assert_eq!(profile.ghost(&c, series).unwrap(), shared);
    fs::remove_dir_all(root).unwrap();
}

/// Fiche écrite le 27/12/2026, à ne jamais refaire : les records des joueurs ont ce format.
#[test]
fn the_first_format_is_still_read() {
    let root = folder("format-1");
    let c = full();
    let dir = root.join(format!("profiles/pilote/records/{}/rev", c.key()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("000001.json"), include_str!("fiche-v1.json")).unwrap();
    let profile = open(&root);
    let lap = profile.best(&c, Best::Lap, false).unwrap();
    assert_eq!(
        (lap.ns, lap.splits_ns.as_slice()),
        (20_000, &[10_000, 20_000][..])
    );
    assert_eq!(lap.unranked, [Reason::Damage, Reason::Weather]);
    assert_eq!(lap.labels.map_version, "1.0.0");
    assert!(profile.best(&c, Best::Lap, true).is_none());
    fs::remove_dir_all(root).unwrap();
}

/// Écrite le 28/12/2026 par le jeu d'avant la raison `Physics`, à ne jamais refaire.
const BEFORE_PHYSICS: &str = include_str!("fiche-v1-classee.json");

/// Dossier où `text` est la première fiche de `conditions()`.
fn with_sheet(name: &str, text: &str) -> PathBuf {
    let root = folder(name);
    let first = revision(&root, 1);
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    fs::write(first, text).unwrap();
    root
}

#[test]
fn a_modified_drone_never_beats_an_older_ranked_time() {
    let root = with_sheet("avant-physique", BEFORE_PHYSICS);
    let c = conditions();
    let mut profile = open(&root);
    let old = |p: &Profile| {
        let best = |what| p.best(&c, what, true).unwrap().clone();
        [best(Best::Lap), best(Best::ThreeLaps)]
    };
    let before = old(&profile);
    assert_eq!(before.each_ref().map(|r| r.ns), [20_000, 61_000]);
    assert!(before.iter().all(Record::ranked) && before[0].ghost.is_some());
    let others = profile.best(&c, Best::Lap, false).unwrap();
    assert_eq!(others.unranked, [Reason::Mode, Reason::World]);

    let modified = |ns| Record {
        unranked: vec![Reason::Physics],
        ..record(ns)
    };
    assert!(kept(&mut profile, &c, Best::Lap, modified(10_000), None));
    assert!(kept(
        &mut profile,
        &c,
        Best::ThreeLaps,
        modified(40_000),
        None
    ));
    for profile in [&profile, &open(&root)] {
        assert_eq!(old(profile), before);
        let lap = profile.best(&c, Best::Lap, false).unwrap();
        assert_eq!((lap.ns, &*lap.unranked), (10_000, &[Reason::Physics][..]));
    }
    // Le jeu d'avant ne connaît pas cette raison : il doit laisser la fiche, pas la croire abîmée.
    let written = fs::read_to_string(revision(&root, 2)).unwrap();
    assert!(written.starts_with(r#"{"schema":3,"#), "{written}");
    assert_eq!(
        fs::read_to_string(revision(&root, 1)).unwrap(),
        BEFORE_PHYSICS
    );
    fs::remove_dir_all(root).unwrap();
}

/// Écrite le 28/12/2026 par le jeu d'avant la note du style et de l'ambiance, à ne jamais refaire.
const BEFORE_LOOKS: &str = include_str!("fiche-v2-classee.json");

/// Relue sans perte, puis réécrite au schéma d'aujourd'hui : tous ses autres records restent.
#[test]
fn an_older_sheet_keeps_all_its_records() {
    for (name, text) in [("fiche-v1", BEFORE_PHYSICS), ("fiche-v2", BEFORE_LOOKS)] {
        let root = with_sheet(name, text);
        let c = conditions();
        let (mut profile, notices) = Profile::open(&root, "pilote").unwrap();
        assert!(
            !notices.iter().any(|n| matches!(n, Notice::Damaged { .. })),
            "{name} : {notices:?}"
        );
        let all = |p: &Profile| {
            [
                (Best::Lap, true),
                (Best::ThreeLaps, true),
                (Best::Lap, false),
            ]
            .map(|(what, ranked)| p.best(&c, what, ranked).cloned())
        };
        let before = all(&profile);
        assert_eq!(before[0].as_ref().unwrap().ns, 20_000, "{name}");
        assert_eq!(before[1].as_ref().unwrap().ns, 61_000, "{name}");
        assert!(before[2].is_some(), "{name}");
        let mut seen = record(50_000);
        seen.labels.look = Some("evening".into());
        assert!(kept(&mut profile, &c, Best::ThreeLaps, seen.clone(), None));
        for p in [&profile, &open(&root)] {
            let after = all(p);
            assert_eq!([&after[0], &after[2]], [&before[0], &before[2]], "{name}");
            assert_eq!(after[1].as_ref().unwrap().labels, seen.labels, "{name}");
        }
        let written = fs::read_to_string(revision(&root, 2)).unwrap();
        assert!(written.starts_with(r#"{"schema":3,"#), "{written}");
        fs::remove_dir_all(root).unwrap();
    }
}

/// Sceau correct, raison jamais vue : la fiche est mise de côté et signalée.
#[test]
fn an_unknown_reason_is_never_a_ranked_time() {
    let data = BEFORE_PHYSICS.split_once(r#""data":"#).unwrap().1;
    let data = data.strip_suffix("}").unwrap();
    for (name, from, to) in [
        ("inconnue", r#"["mode","world"]"#, r#"["future"]"#),
        (
            "inconnue-classee",
            r#""unranked":[]"#,
            r#""unranked":["future"]"#,
        ),
    ] {
        let forged = data.replacen(from, to, 1);
        assert_ne!(forged, data);
        let hash = blake3::hash(forged.as_bytes()).to_hex();
        let file = format!(r#"{{"schema":2,"blake3":"{hash}","data":{forged}}}"#);
        let root = with_sheet(name, &file);
        let (mut profile, notices) = Profile::open(&root, "pilote").unwrap();
        assert!(matches!(notices[..], [Notice::Damaged { rev: 1, .. }]));
        assert_eq!(lap_ns(&profile), None);
        let c = conditions();
        profile.submit(&c, Best::Lap, record(30_000), None).unwrap();
        assert_eq!(lap_ns(&profile), Some(30_000));
        assert_eq!(fs::read_to_string(revision(&root, 1)).unwrap(), file);
        fs::remove_dir_all(root).unwrap();
    }
}

/// Une fiche copiée sous le nom d'une autre donnerait un record dans de mauvaises conditions.
#[test]
fn a_misplaced_document_is_not_a_record() {
    let root = folder("deplacee");
    let c = conditions();
    assert!(kept(&mut open(&root), &c, Best::Lap, record(20_000), None));
    let other = Conditions {
        device: GAMEPAD.into(),
        ..conditions()
    };
    let records = root.join("profiles/pilote/records");
    fs::rename(records.join(c.key()), records.join(other.key())).unwrap();
    let (profile, notices) = Profile::open(&root, "pilote").unwrap();
    assert!(profile.best(&other, Best::Lap, true).is_none());
    assert!(matches!(notices[..], [Notice::Damaged { rev: 1, .. }]));
    fs::remove_dir_all(root).unwrap();
}

/// Un dossier personnel suivi par git ne prive pas le joueur de ses records.
#[test]
fn a_published_home_keeps_its_records() {
    let root = folder("git");
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "[remote \"origin\"]\n").unwrap();
    assert!(kept(
        &mut open(&root),
        &conditions(),
        Best::Lap,
        record(20_000),
        None
    ));
    assert_eq!(lap_ns(&open(&root)), Some(20_000));
    fs::remove_dir_all(root).unwrap();
}

/// Un fantôme copié d'ailleurs, ou une fiche qui le nomme à tort : refusé, avec la raison.
#[test]
fn a_ghost_from_other_conditions_is_refused_with_its_reason() {
    let root = folder("autre-vol");
    let c = conditions();
    let mut profile = open(&root);
    let trace = ghost(1.0);
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(20_000),
        Some(&trace)
    ));
    let best = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&c, best).unwrap(), trace);
    type Change = fn(&mut Conditions);
    let cases: [(Change, &str); 4] = [
        (
            |c| c.map_hash += "2",
            "autre carte, ou autre version de cette carte",
        ),
        (|c| c.params_blake3 += "2", "autre drone"),
        (
            |c| c.physics_version = "2.0.0".into(),
            "autre version de la physique",
        ),
        (|c| c.device = GAMEPAD.into(), "autres conditions de vol"),
    ];
    for (change, why) in cases {
        let mut other = c.clone();
        change(&mut other);
        let answer = profile.ghost(&other, best).unwrap_err().to_string();
        assert_eq!(answer, format!("fantôme : {why}"));
    }
    fs::remove_dir_all(root).unwrap();
}

/// Dix minutes de vol : mesuré, écrit et relu en entier.
#[test]
fn ten_minutes_weigh_less_than_two_megabytes() {
    let root = folder("dix-minutes");
    let c = conditions();
    let mut long = Ghost::default();
    for k in 0..=60_000u64 {
        long.push(k * 10_000_000, DVec3::X * (k as f64), DQuat::IDENTITY);
    }
    let mut profile = open(&root);
    let r = record(600_000_000_000);
    assert!(kept(&mut profile, &c, Best::Lap, r, Some(&long)));
    let file = fs::read_dir(ghosts(&root)).unwrap().next().unwrap();
    let size = file.unwrap().metadata().unwrap().len();
    assert!((1_440_000..1_445_000).contains(&size), "{size} octets");
    let best = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&c, best).unwrap(), long);
    fs::remove_dir_all(root).unwrap();
}

/// Un fichier énorme ou un tube à la place du fantôme : refusé sans remplir la
/// mémoire ni attendre pour toujours.
#[test]
fn a_huge_ghost_or_a_pipe_is_refused() {
    let root = folder("fantome-piege");
    let c = conditions();
    let mut profile = open(&root);
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(20_000),
        Some(&ghost(1.0))
    ));
    let best = profile.best(&c, Best::Lap, true).unwrap().clone();
    let file = ghosts(&root).join(format!("{}.dsghost", best.ghost.as_ref().unwrap()));

    // Fichier creux : 10 Mo annoncés, rien sur le disque.
    fs::File::create(&file).unwrap().set_len(10 << 20).unwrap();
    let why = profile.ghost(&c, &best).unwrap_err().to_string();
    assert_eq!(why, "fantôme : fichier trop gros");

    fs::remove_file(&file).unwrap();
    // Pas la commande `mkfifo` : un programme lancé garde un instant une copie des verrous des essais
    // voisins, et leur ménage n'a pas lieu [Mesuré : 189 sur 3000 avec des enfants, 0 sans].
    let path = std::ffi::CString::new(file.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `path` finit par un zéro et vit pendant l'appel.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let why = profile.ghost(&c, &best).unwrap_err().to_string();
        let _ = tell.send(why);
    });
    let why = told.recv_timeout(std::time::Duration::from_secs(2));
    assert_eq!(why.as_deref(), Ok("fantôme : ce n'est pas un fichier"));
    fs::remove_dir_all(root).unwrap();
}

/// Noms du dossier des fantômes.
fn names(root: &Path) -> Vec<String> {
    let entries = fs::read_dir(ghosts(root)).unwrap();
    let name = |e: std::io::Result<fs::DirEntry>| e.unwrap().file_name().into_string().unwrap();
    let mut all: Vec<_> = entries.map(name).collect();
    all.sort();
    all
}

/// Un profil avec un record et son fantôme, et les restes d'un arrêt brutal. Rend le nom du bon.
fn after_a_crash(name: &str) -> (PathBuf, String) {
    let root = folder(name);
    let c = conditions();
    let mut profile = open(&root);
    assert!(kept(
        &mut profile,
        &c,
        Best::Lap,
        record(20_000),
        Some(&ghost(1.0))
    ));
    let good = names(&root).remove(0);
    fs::write(
        ghosts(&root).join(format!("{}.dsghost", "0a".repeat(32))),
        "x",
    )
    .unwrap();
    fs::write(ghosts(&root).join(".4321-7.part"), "x").unwrap();
    (root, good)
}

#[test]
fn leftovers_of_a_crash_are_removed_and_nothing_else() {
    let (root, good) = after_a_crash("restes");
    // Rien de tout cela ne vient du jeu.
    let mut foreign = vec![
        "notes.txt".to_owned(),
        "tour.dsghost".into(),
        format!("{}.dsghost", "0A".repeat(32)),
        format!("{}.dsghost.bak", "0a".repeat(32)),
        ".sauvegarde.part".into(),
        ".12-.part".into(),
        ".12-3.part.bak".into(),
        "12-3.part".into(),
    ];
    for name in &foreign {
        fs::write(ghosts(&root).join(name), "à moi").unwrap();
    }
    // Ni un dossier, ni un lien, même bien nommés.
    let folder = format!("{}.dsghost", "0b".repeat(32));
    fs::create_dir(ghosts(&root).join(&folder)).unwrap();
    let link = format!("{}.dsghost", "0c".repeat(32));
    symlink(root.join("ailleurs"), ghosts(&root).join(&link)).unwrap();
    foreign.extend([folder, link, good]);
    foreign.sort();
    let profile = open(&root);
    assert_eq!(names(&root), foreign);
    let c = conditions();
    let best = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&c, best).unwrap(), ghost(1.0));
    fs::remove_dir_all(root).unwrap();
}

/// Une fiche illisible peut citer n'importe quel fantôme : seul le fichier temporaire part.
#[test]
fn an_unreadable_sheet_stops_the_cleaning() {
    let (root, _) = after_a_crash("restes-illisibles");
    let mut before = names(&root);
    before.retain(|n| n != ".4321-7.part");
    for text in ["abîmé", r#"{"schema":4}"#] {
        fs::write(ghosts(&root).join(".4321-7.part"), "x").unwrap();
        fs::write(revision(&root, 2), text).unwrap();
        let (_, notices) = Profile::open(&root, "pilote").unwrap();
        assert_eq!((notices.len(), names(&root)), (1, before.clone()), "{text}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// Fiches absentes, déplacées ou incomplètes : si elles reviennent, leurs fantômes aussi.
#[test]
fn a_missing_sheet_keeps_its_ghosts() {
    type Harm = fn(&Path, &Path);
    fn add_other_sheet(records: &Path) {
        let c = Conditions {
            device: GAMEPAD.into(),
            ..conditions()
        };
        let mut profile = open(records.ancestors().nth(3).unwrap());
        assert!(kept(&mut profile, &c, Best::Lap, record(1), None));
    }
    let cases: [(&str, Harm); 8] = [
        ("records-absent", |records, _| {
            fs::remove_dir_all(records).unwrap()
        }),
        ("fiche-absente", |_, sheet| {
            fs::remove_dir_all(sheet).unwrap()
        }),
        ("fiche-renommee", |_, sheet| {
            fs::rename(sheet, sheet.with_extension("conflit")).unwrap()
        }),
        ("rev-absent", |_, sheet| {
            fs::remove_dir_all(sheet.join("rev")).unwrap()
        }),
        ("rev-vide", |_, sheet| {
            fs::remove_file(sheet.join("rev/000001.json")).unwrap();
        }),
        ("revision-renommee", |_, sheet| {
            let rev = sheet.join("rev");
            fs::copy(rev.join("000001.json"), rev.join("000002.conflit")).unwrap();
        }),
        // Une autre fiche se lit : elle ne suffit pas.
        ("une-renommee-sur-deux", |records, sheet| {
            add_other_sheet(records);
            fs::rename(sheet, sheet.with_extension("conflit")).unwrap();
        }),
        ("une-illisible-sur-deux", |records, sheet| {
            add_other_sheet(records);
            fs::write(sheet.join("rev/000001.json"), "abîmé").unwrap();
        }),
    ];
    for (name, harm) in cases {
        let (root, good) = after_a_crash(name);
        let records = root.join("profiles/pilote/records");
        harm(&records, &records.join(conditions().key()));
        // Un fantôme que seule la fiche manquante citerait, et le reste d'un tour coupé.
        let unknown = format!("{}.dsghost", "0a".repeat(32));
        fs::write(ghosts(&root).join(&unknown), "x").unwrap();
        fs::write(ghosts(&root).join(".4321-7.part"), "x").unwrap();
        Profile::open(&root, "pilote").unwrap();
        let mut expected = [unknown, good];
        expected.sort();
        assert_eq!(names(&root), expected, "{name}");
        fs::remove_dir_all(root).unwrap();
    }
}

/// Entre le fantôme et sa fiche, un autre jeu ne doit pas croire le fantôme oublié.
#[test]
fn cleaning_and_saving_wait_for_each_other() {
    let (root, _) = after_a_crash("restes-verrou");
    let before = names(&root);
    let mut profile = open(&root);
    fs::write(ghosts(&root).join(".4321-7.part"), "x").unwrap();
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(root.join("profiles/pilote/.ghosts.lock"))
        .unwrap();

    // Un autre jeu enregistre : pas de ménage, et pas d'attente.
    lock.lock_shared().unwrap();
    open(&root);
    assert!(names(&root).contains(&".4321-7.part".to_owned()));
    lock.unlock().unwrap();

    // Un autre jeu fait le ménage : l'enregistrement attend qu'il ait fini.
    lock.lock().unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    let save = std::thread::spawn(move || {
        let trace = ghost(2.0);
        let c = conditions();
        let saved = profile.submit(&c, Best::Lap, record(10_000), Some(&trace));
        tell.send(saved.unwrap().beaten).unwrap();
    });
    let wait = std::time::Duration::from_millis(200);
    assert!(told.recv_timeout(wait).is_err(), "n'a pas attendu");
    lock.unlock().unwrap();
    assert_eq!(told.recv_timeout(20 * wait), Ok(true));
    save.join().unwrap();
    open(&root);
    // Le record, et celui d'avant.
    assert_eq!((before.len(), names(&root).len()), (3, 2));
    fs::remove_dir_all(root).unwrap();
}

/// Une heure de poses, puis plus rien : le plus gros fichier permis se relit.
#[test]
fn the_longest_ghost_is_read_back() {
    let root = folder("une-heure");
    let c = conditions();
    let mut long = Ghost::default();
    for k in 0..360_010u64 {
        long.push(k * 10_000_000, DVec3::X, DQuat::IDENTITY);
    }
    assert!(long.at(3_599_990_000_000).is_some());
    assert!(long.at(3_600_050_000_000).is_none(), "plus d'une heure");
    let mut profile = open(&root);
    let r = record(3_600_000_000_000);
    assert!(kept(&mut profile, &c, Best::Lap, r, Some(&long)));
    let best = profile.best(&c, Best::Lap, true).unwrap();
    assert_eq!(profile.ghost(&c, best).unwrap(), long);
    fs::remove_dir_all(root).unwrap();
}
