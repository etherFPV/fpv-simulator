//! Progression des leçons : par appareil et par règles, à part des records.
use drone_profile::*;
use std::fs;
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drone-progres-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(root: &Path) -> Profile {
    let (profile, notices) = Profile::open(root, "eleve").unwrap();
    assert!(notices.is_empty(), "{notices:?}");
    profile
}

const LESSON: &str = "etherfpv.base/lecon-2";

/// Trois réussites sur les cinq derniers essais.
fn fly(p: &mut Profile, rules: &str, device: &str, tries: &[bool]) -> Tries {
    let mut now = Tries::default();
    for ok in tries {
        now = p.add_try(LESSON, rules, device, *ok, 3, 5).unwrap();
    }
    now
}

#[test]
fn three_out_of_five_finish_the_lesson_for_good() {
    let root = folder("fin");
    let mut p = open(&root);
    // Trois réussites, mais jamais dans cinq essais de suite.
    let spread = [true, false, false, true, false, false, true];
    assert_eq!(fly(&mut p, "a", RADIO, &spread).done_unix_s, None);
    let done = fly(&mut p, "a", RADIO, &[true]);
    assert_eq!(done.last, [true, false, false, true, true]);
    assert_eq!(done.total, 8);
    assert!(done.done_unix_s.is_some());
    let after = fly(&mut p, "a", RADIO, &[false, false]);
    assert_eq!(after.last, [false, true, true, false, false]);
    assert_eq!(after.done_unix_s, done.done_unix_s);
    // Relu par un autre lancement du jeu.
    assert_eq!(open(&root).progress(LESSON, "a", RADIO).unwrap(), after);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn each_device_and_each_version_of_the_rules_starts_from_nothing() {
    let root = folder("separes");
    let mut p = open(&root);
    let radio = fly(&mut p, "a", RADIO, &[true, false]);
    let none = Tries::default();
    assert_eq!(p.progress(LESSON, "a", GAMEPAD).unwrap(), none);
    let pad = fly(&mut p, "a", GAMEPAD, &[true]);
    assert_eq!(p.progress(LESSON, "b", RADIO).unwrap(), none);
    assert_eq!(
        p.progress("etherfpv.base/lecon-3", "a", RADIO).unwrap(),
        none
    );
    fly(&mut p, "b", RADIO, &[false]);
    // L'ancienne progression est encore sur le disque.
    assert_eq!(p.progress(LESSON, "a", RADIO).unwrap(), radio);
    assert_eq!(p.progress(LESSON, "a", GAMEPAD).unwrap(), pad);
    // Au clavier, rien n'est gardé.
    assert!(p.add_try(LESSON, "a", "other", true, 3, 5).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn records_and_progress_never_mix() {
    let root = folder("a-part");
    let mut p = open(&root);
    assert_eq!(p.progress(LESSON, "a", RADIO).unwrap(), Tries::default());
    let dir = root.join("profiles/eleve");
    assert!(!dir.join("progress").exists(), "lire n'a rien créé");
    fly(&mut p, "a", RADIO, &[true]);
    let records = fs::read_dir(dir.join("records")).unwrap();
    let records: Vec<_> = records.map(|e| e.unwrap().file_name()).collect();
    assert!(records.iter().all(|n| n.len() != 64), "{records:?}");
    open(&root);
    fs::remove_dir_all(root).unwrap();
}

/// Deux jeux ouverts ensemble : aucun essai perdu.
#[test]
fn two_games_add_to_the_same_page() {
    let root = folder("deux");
    let games: Vec<_> = (0..2)
        .map(|_| {
            let mut p = open(&root);
            std::thread::spawn(move || fly(&mut p, "a", RADIO, &[true; 10]))
        })
        .collect();
    games.into_iter().for_each(|g| drop(g.join().unwrap()));
    assert_eq!(open(&root).progress(LESSON, "a", RADIO).unwrap().total, 20);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_damaged_page_gives_the_one_before() {
    let root = folder("abime");
    let mut p = open(&root);
    let first = fly(&mut p, "a", RADIO, &[true]);
    fly(&mut p, "a", RADIO, &[true]);
    let dir = root.join("profiles/eleve/progress");
    let mut page = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let page = page.find(|p| p.join("rev").exists()).unwrap();
    let mut revs: Vec<_> = fs::read_dir(page.join("rev"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| !p.ends_with(".part"))
        .collect();
    revs.sort();
    let text = fs::read_to_string(&revs[1]).unwrap();
    fs::write(&revs[1], text.replace("\"total\":2", "\"total\":7")).unwrap();
    assert_eq!(p.progress(LESSON, "a", RADIO).unwrap(), first);
    assert_eq!(fly(&mut p, "a", RADIO, &[false]).last, [true, false]);
    fs::remove_dir_all(root).unwrap();
}
