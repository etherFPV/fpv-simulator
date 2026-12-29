use doc_store::{Store, StoreError};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// Dossier vide, hors du dépôt : celui-ci est relié à un serveur, donc refusé.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("doc-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn revisions_are_kept_and_a_stale_base_is_refused() {
    let dir = folder("revisions");
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.create("a", b"un", "essai").unwrap(), 1);
    assert_eq!(store.commit("a", 1, b"deux", "essai").unwrap(), 2);
    let stale = store.commit("a", 1, b"perdu", "essai");
    assert!(matches!(stale, Err(StoreError::Conflict { head: 2 })));
    assert_eq!(store.read("a", 1).unwrap(), b"un");
    assert_eq!(store.read("a", 2).unwrap(), b"deux");
    assert!(matches!(store.read("a", 3), Err(StoreError::NotFound(_))));

    let again = store.create("a", b"autre", "essai");
    assert!(matches!(again, Err(StoreError::Exists(_))));
    let unknown = store.commit("b", 0, b"x", "essai");
    assert!(matches!(unknown, Err(StoreError::NotFound(_))));
    assert!(matches!(store.head("b"), Err(StoreError::NotFound(_))));
    assert_eq!(store.list().unwrap(), ["a"]);

    // Une ligne par écriture réussie, relue comme du JSON.
    let journal = fs::read_to_string(dir.join("journal.jsonl")).unwrap();
    let revs: Vec<_> = journal
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["rev"].as_u64())
        .collect();
    assert_eq!(revs, [Some(1), Some(2)]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_one_of_many_simultaneous_writers_wins() {
    let dir = folder("course");
    Store::open(&dir)
        .unwrap()
        .create("a", b"0", "essai")
        .unwrap();
    let won: usize = std::thread::scope(|s| {
        let writers: Vec<_> = (0..16)
            .map(|k: u8| {
                let dir = &dir;
                s.spawn(move || {
                    let store = Store::open(dir).unwrap();
                    match store.commit("a", 1, &[k], "essai") {
                        Ok(2) => 1,
                        Err(StoreError::Conflict { head: 2 }) => 0,
                        other => panic!("{other:?}"),
                    }
                })
            })
            .collect();
        writers.into_iter().map(|w| w.join().unwrap()).sum()
    });
    assert_eq!(won, 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_held_lock_is_reported_and_not_awaited_forever() {
    let dir = folder("verrou");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"0", "essai").unwrap();
    let held = fs::File::open(dir.join("a/.lock")).unwrap();
    held.lock().unwrap();
    let start = Instant::now();
    let quick = store.with_patience(Duration::from_millis(100));
    assert!(matches!(
        quick.commit("a", 1, b"1", "essai"),
        Err(StoreError::Busy)
    ));
    assert!(start.elapsed() < Duration::from_secs(2));
    drop(held);
    assert_eq!(quick.commit("a", 1, b"1", "essai").unwrap(), 2);
    fs::remove_dir_all(dir).unwrap();
}

/// Une coupure laisse au pire un dossier sans révision, ou un fichier inachevé.
#[test]
fn leftovers_of_an_interrupted_write_are_harmless() {
    let dir = folder("coupure");
    let store = Store::open(&dir).unwrap();
    fs::create_dir_all(dir.join("a/rev")).unwrap();
    fs::write(
        dir.join("a/rev/.part"),
        "inachevé, et plus long que la suite",
    )
    .unwrap();
    assert!(store.list().unwrap().is_empty());
    assert_eq!(store.create("a", b"un", "essai").unwrap(), 1);
    assert_eq!(store.read("a", 1).unwrap(), b"un");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nothing_is_reached_outside_the_folder() {
    let dir = folder("evasion");
    let outside = folder("dehors");
    let store = Store::open(&dir).unwrap();
    for id in [
        "",
        ".",
        "..",
        "../x",
        "/tmp",
        "a/b",
        "é",
        "a\0",
        &"a".repeat(65),
    ] {
        let refused = store.create(id, b"x", "essai");
        assert!(matches!(refused, Err(StoreError::BadId(_))), "{id:?}");
    }
    symlink(&outside, dir.join("lien")).unwrap();
    assert!(matches!(
        store.create("lien", b"x", "essai"),
        Err(StoreError::Unsafe(_))
    ));
    store.create("a", b"x", "essai").unwrap();
    fs::write(outside.join("secret"), "secret").unwrap();
    symlink(outside.join("secret"), dir.join("a/rev/000002.json")).unwrap();
    assert!(store.read("a", 2).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(outside).unwrap();
}

/// Un tube à la place d'un fichier du programme : refusé tout de suite, avec ou sans lecteur.
#[test]
fn a_pipe_is_never_awaited() {
    let dir = folder("tube");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"1", "").unwrap();
    let pipe = |path: &str| {
        let path = dir.join(path);
        let _ = fs::remove_file(&path);
        let made = Command::new("mkfifo").arg(&path).status().unwrap();
        assert!(made.success());
        path
    };
    let lock = pipe("a/.lock");
    let refused = |held: &str| match store.commit("a", 1, b"2", "") {
        Err(StoreError::Unsafe(p)) => assert_eq!(p, lock, "{held}"),
        other => panic!("{held} : {other:?}"),
    };
    refused("sans lecteur");
    let reader = fs::OpenOptions::new().read(true).write(true).open(&lock);
    refused("avec lecteur");
    drop(reader);
    fs::remove_file(&lock).unwrap();
    // Le journal n'empêche jamais d'écrire.
    pipe(doc_store::JOURNAL);
    assert_eq!(store.commit("a", 1, b"2", "").unwrap(), 2);
}

#[test]
fn a_folder_that_could_be_published_is_refused() {
    let dir = folder("depot");
    let work = dir.join("cartes/maps");
    fs::create_dir_all(dir.join(".git")).unwrap();
    fs::write(dir.join(".git/config"), "[core]\n\tbare = false\n").unwrap();
    assert!(Store::open(&work).is_ok());
    let new = dir.join("nouveau");
    for config in [
        "[remote \"origin\"]\n\turl = x\n",
        "[REMOTE \"origin\"]\n\turl = x\n",
        "[include]\n\tpath = ailleurs\n",
        "[includeIf \"gitdir:/\"]\n\tpath = ailleurs\n",
    ] {
        fs::write(dir.join(".git/config"), config).unwrap();
        for folder in [&work, &new.join("maps")] {
            let e = Store::open(folder).unwrap_err();
            assert!(matches!(e, StoreError::Published(_)), "{config} : {e}");
        }
        assert!(!new.exists(), "dossier créé malgré le refus");
    }
    // Copie de travail secondaire : `.git` est un fichier.
    fs::remove_dir_all(dir.join(".git")).unwrap();
    fs::write(dir.join(".git"), "gitdir: /ailleurs\n").unwrap();
    assert!(matches!(Store::open(&work), Err(StoreError::Published(_))));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_last_possible_revision_is_kept() {
    let dir = folder("dernier");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "").unwrap();
    fs::write(dir.join(format!("a/rev/{}.json", u32::MAX)), "fin").unwrap();
    assert!(store.commit("a", u32::MAX, b"suite", "").is_err());
    assert_eq!(store.head("a").unwrap(), u32::MAX);
    fs::remove_dir_all(dir).unwrap();
}

/// Un nom que ce programme n'écrit jamais ne devient pas la dernière révision.
#[test]
fn a_foreign_file_is_not_a_revision() {
    let dir = folder("etranger");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "").unwrap();
    for name in ["7.json", "+00009.json", "0000008.json", "copie.json"] {
        fs::write(dir.join("a/rev").join(name), "x").unwrap();
    }
    assert_eq!(store.head("a").unwrap(), 1);
    assert_eq!(store.commit("a", 1, b"deux", "").unwrap(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_protected_folder_is_named_not_forgotten() {
    let dir = folder("protege");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "").unwrap();
    store.create("b", b"un", "").unwrap();
    let rights = |mode| fs::set_permissions(dir.join("a"), fs::Permissions::from_mode(mode));
    rights(0o000).unwrap();
    let (head, list) = (store.head("a"), store.list());
    rights(0o700).unwrap();
    assert!(matches!(head, Err(StoreError::Io(..))), "{head:?}");
    // `head` dit pourquoi ; les autres documents restent dans la liste.
    assert_eq!(list.unwrap(), ["a", "b"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_reader_never_sees_half_a_revision() {
    let dir = folder("moitie");
    let store = Store::open(&dir).unwrap();
    let bytes = vec![b'x'; 1 << 20];
    store.create("a", &bytes, "").unwrap();
    std::thread::scope(|s| {
        let writer = s.spawn(|| (1..20).for_each(|k| drop(store.commit("a", k, &bytes, ""))));
        while !writer.is_finished() {
            let head = store.head("a").unwrap();
            assert_eq!(store.read("a", head).unwrap().len(), bytes.len());
        }
    });
    assert_eq!(store.head("a").unwrap(), 20);
    fs::remove_dir_all(dir).unwrap();
}

fn thrown(store: &Store) -> Vec<(u32, u32)> {
    let all = store.discarded().unwrap().into_iter();
    all.map(|d| (d.number, d.rev)).collect()
}

fn whys(store: &Store) -> Vec<String> {
    let all = store.history("a").unwrap().into_iter();
    all.map(|n| n.why).collect()
}

#[test]
fn the_trash_gives_everything_back() {
    let dir = folder("corbeille");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "ancien").unwrap();
    store.commit("a", 1, b"deux", "ancien encore").unwrap();
    fs::write(dir.join("a/publie"), b"paquet").unwrap();

    let stale = store.discard("a", 1);
    assert!(matches!(stale, Err(StoreError::Conflict { head: 2 })));
    store.discard("a", 2).unwrap();
    assert!(store.list().unwrap().is_empty());
    assert!(matches!(store.head("a"), Err(StoreError::NotFound(_))));
    let twice = store.discard("a", 2);
    assert!(matches!(twice, Err(StoreError::NotFound(_))));
    assert_eq!(thrown(&store), [(1, 2)]);

    // Le nom est libre ; ce qui l'a repris n'est jamais écrasé, et n'a pas l'histoire de l'ancien.
    store.create("a", b"autre", "nouveau").unwrap();
    assert_eq!(whys(&store), ["nouveau"]);
    let taken = store.restore("a", None, 2);
    assert!(matches!(taken, Err(StoreError::Exists(_))));

    // Deux du même nom, le récent repris puis rejeté : chacun peut encore revenir.
    for _ in 0..2 {
        store.discard("a", 1).unwrap();
        let old = store.restore("a", None, 2);
        assert!(matches!(old, Err(StoreError::Conflict { head: 1 })));
        store.restore("a", None, 1).unwrap();
        assert_eq!(store.read("a", 1).unwrap(), b"autre");
    }
    store.discard("a", 1).unwrap();
    assert_eq!(thrown(&store), [(1, 2), (2, 1)]);
    store.restore("a", Some(1), 2).unwrap();
    assert_eq!(store.read("a", 1).unwrap(), b"un");
    assert_eq!(store.read("a", 2).unwrap(), b"deux");
    assert_eq!(fs::read(dir.join("a/publie")).unwrap(), b"paquet");
    let story = [
        "ancien",
        "ancien encore",
        "mis à la corbeille",
        "repris de la corbeille",
    ];
    assert_eq!(whys(&store), story);
    let gone = store.restore("a", Some(1), 2);
    assert!(matches!(gone, Err(StoreError::NotFound(_))));
    fs::remove_dir_all(dir).unwrap();
}

/// Les premières mises à la corbeille s'écrivaient sans leur numéro.
#[test]
fn the_story_of_an_old_trash_is_still_told() {
    let dir = folder("corbeille-ancienne");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "ancien").unwrap();
    store.discard("a", 1).unwrap();
    let lines = fs::read_to_string(dir.join(doc_store::JOURNAL)).unwrap();
    let old = lines.lines().map(|line| {
        let mut note: serde_json::Value = serde_json::from_str(line).unwrap();
        note.as_object_mut().unwrap().remove("trash");
        format!("{note}\n")
    });
    fs::write(dir.join(doc_store::JOURNAL), old.collect::<String>()).unwrap();
    store.restore("a", None, 1).unwrap();
    let story = ["ancien", "mis à la corbeille", "repris de la corbeille"];
    assert_eq!(whys(&store), story);
    fs::remove_dir_all(dir).unwrap();
}

/// Une création coupée laisse un dossier sans révision : il ne bloque rien, et reste sur le disque.
#[test]
fn a_leftover_does_not_block_the_trash() {
    let dir = folder("corbeille-reste");
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "essai").unwrap();
    store.discard("a", 1).unwrap();
    fs::create_dir_all(dir.join("a/rev")).unwrap();
    fs::write(dir.join("a/rev/.part"), b"coupe").unwrap();
    store.restore("a", None, 1).unwrap();
    assert_eq!(store.read("a", 1).unwrap(), b"un");
    assert_eq!(
        fs::read(dir.join(".trash/a@2/rev/.part")).unwrap(),
        b"coupe"
    );
    assert!(thrown(&store).is_empty());
    // Le reste ne cache pas non plus la carte jetée ensuite.
    store.discard("a", 1).unwrap();
    store.restore("a", None, 1).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_linked_trash_is_refused() {
    let (dir, away) = (folder("corbeille-lien"), folder("corbeille-ailleurs"));
    let store = Store::open(&dir).unwrap();
    store.create("a", b"un", "essai").unwrap();
    symlink(&away, dir.join(".trash")).unwrap();
    assert!(matches!(store.discard("a", 1), Err(StoreError::Unsafe(_))));
    assert_eq!(store.read("a", 1).unwrap(), b"un");
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(away).unwrap();
}
