use drone_course::Course;
use map_format::{
    Check, CheckedDrone, Level, Origin, Package, PackageError, Problem, Report, Status,
};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("paquet-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Un câble, sans portique.
fn package(name: &str) -> Package {
    try_package(name, scene()).unwrap()
}

fn scene() -> dscol::Scene {
    dscol::Scene {
        materials: vec![dscol::Material {
            id: 0,
            restitution: 0.3,
            friction: 0.5,
        }],
        capsules: vec![dscol::Capsule {
            ends: [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
            radius: 0.1,
            material: 0,
            object_id: 5,
        }],
        ..Default::default()
    }
}

fn course() -> Course {
    let course = r#"{"schema":1,"start":{"position_m":[0,0,0],"azimuth_deg":0},
        "gates":[],"passes":[],"finish":0,"default_laps":1}"#;
    Course::from_json(course).unwrap()
}

fn try_package(name: &str, scene: dscol::Scene) -> Result<Package, PackageError> {
    let objects = BTreeMap::from([(5, "cable".into())]);
    Package::new(origin(name), &scene, &course(), &objects)
}

fn origin(name: &str) -> Origin {
    Origin {
        content_id: "local/a".into(),
        version: Some("1.0.0".into()),
        name: name.into(),
        build_id: "b_1".into(),
        quality: "final".into(),
        engine: "1.0.0".into(),
        profile: "standard".into(),
        seed: 1,
    }
}

fn report(level: Level) -> Report {
    Report {
        rules: "1".into(),
        map_hash: map_format::tagged(&package("a").map_hash),
        profile: "standard".into(),
        drone: CheckedDrone {
            id: "etherfpv.base/a".into(),
            class: "5in".into(),
            params_blake3: String::new(),
            radius_m: 0.17,
            felt_max_g: 2.0,
            speed_max_mps: 18.0,
            calibrated: false,
        },
        conditions: "Terre, sans vent".into(),
        free_flight: false,
        lap_m: 100.0,
        lap_s: 10.0,
        problems: vec![Problem {
            check: Check::Cable,
            level,
            object: "cable".into(),
            position_m: [0.0, 0.0, 1.0],
            measured: 2.0,
            allowed: 3.0,
            unit: "m".into(),
            message: String::new(),
        }],
        omitted: 0,
    }
}

#[test]
fn only_a_course_without_error_is_called_validated() {
    let make = |report| {
        let objects = BTreeMap::from([(5, "cable".into())]);
        Package::validated(origin("a"), &scene(), &course(), &objects, report)
    };
    let dir = folder("controle").join("1.0.0.dsmap");
    let p = make(report(Level::Warning)).unwrap();
    p.write(&dir).unwrap();
    let read = Package::read(&dir).unwrap();
    assert_eq!(read.status, Status::Validated);
    assert_eq!(read.report, Some(report(Level::Warning)));
    assert_eq!(package("a").status, Status::NotValidated);

    let other = Report {
        profile: "expert".into(),
        ..report(Level::Warning)
    };
    // Le paquet a des tours : il ne peut pas se dire contrôlé pour le vol libre.
    let free = Report {
        free_flight: true,
        ..report(Level::Warning)
    };
    // Le rapport d'une autre carte.
    let elsewhere = Report {
        map_hash: map_format::tagged(&[7; 32]),
        ..report(Level::Warning)
    };
    for bad in [report(Level::Error), other, free, elsewhere] {
        let e = make(bad).unwrap_err().to_string();
        assert!(e.contains("validation.json"), "{e}");
    }
}

/// Les cartes déjà livrées se lisent, et se réécriraient à l'identique.
#[test]
fn shipped_maps_keep_their_bytes() {
    let maps = "../../../extensions/etherfpv.base/data/maps";
    let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join(maps);
    for name in ["anneau-10/1.0.0", "bando/1.1.0", "piece/1.1.0"] {
        let p = Package::read(&maps.join(format!("{name}.dsmap"))).unwrap();
        // Ces deux parcours ont été corrigés pour passer le contrôle.
        assert_eq!(p.report.is_some(), !name.starts_with("anneau"), "{name}");
        let again = match p.report.clone() {
            Some(r) => Package::validated(p.origin.clone(), &p.scene, &p.course, &p.objects, r),
            None => Package::new(p.origin.clone(), &p.scene, &p.course, &p.objects),
        };
        assert_eq!(again.unwrap(), p);
    }
}

#[test]
fn a_published_version_never_changes() {
    let dir = folder("version").join("1.0.0.dsmap");
    let p = package("a");
    p.write(&dir).unwrap();
    assert_eq!(Package::read(&dir).unwrap(), p);
    p.write(&dir).unwrap();
    let other = package("b").write(&dir);
    assert!(matches!(other, Err(PackageError::VersionExists(_))));
    assert_eq!(Package::read(&dir).unwrap(), p);
    // Aucun reste à côté.
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
}

/// Un octet changé, un fichier absent, en trop ou remplacé par un lien : tout est vu.
#[test]
fn any_alteration_is_detected() {
    let root = folder("abime");
    let dir = root.join("a.dsmap");
    package("a").write(&dir).unwrap();
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(names.len(), 6);
    for path in &names {
        let good = fs::read(path).unwrap();
        for at in [0, good.len() / 2, good.len() - 2] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            fs::write(path, &bad).unwrap();
            let seen = Package::read(&dir);
            // Le nom de la carte, dans le manifeste, n'a pas d'empreinte propre.
            let harmless = path.ends_with("manifest.json") && seen.is_ok();
            assert!(harmless || seen.is_err(), "{} octet {at}", path.display());
        }
        fs::remove_file(path).unwrap();
        assert!(matches!(Package::read(&dir), Err(PackageError::Missing(_))));
        fs::write(root.join("copie"), &good).unwrap();
        symlink(root.join("copie"), path).unwrap();
        assert!(matches!(
            Package::read(&dir),
            Err(PackageError::Unexpected(_))
        ));
        fs::remove_file(path).unwrap();
        fs::write(path, &good).unwrap();
    }
    fs::write(dir.join("notes.txt"), "").unwrap();
    assert!(matches!(
        Package::read(&dir),
        Err(PackageError::Unexpected(_))
    ));
}

/// Les paquets publiés avant la règle d'identifiant se lisent encore ; on n'en écrit plus.
#[test]
fn an_old_identifier_is_read_but_never_written() {
    let dir = folder("ancien").join("a.dsmap");
    package("a").write(&dir).unwrap();
    let path = dir.join("manifest.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("local/a", "local/Bando")).unwrap();
    let old = Package::read(&dir).unwrap();
    assert_eq!(old.origin.content_id, "local/Bando");
    let again = Package::new(old.origin, &old.scene, &old.course, &old.objects);
    assert!(matches!(again, Err(PackageError::Invalid { .. })));
}

/// Un paquet reçu d'ailleurs ne doit pas emmener le jeu à l'infini.
#[test]
fn a_map_reaching_too_far_is_refused() {
    let refused = |scene| {
        let e = try_package("a", scene).err().unwrap();
        assert!(matches!(e, PackageError::Invalid { .. }), "{e}");
    };
    let mut far = scene();
    far.capsules[0].ends[1][0] = 1e25;
    refused(far);
    let mut triangle = scene();
    triangle.capsules.clear();
    triangle.meshes = vec![dscol::Mesh {
        vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![[0, 1, 2]],
        triangle_materials: vec![0],
    }];
    triangle.instances = vec![dscol::Instance {
        mesh: 0,
        object_id: 5,
        position: [0.0; 3],
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale: 1.0,
    }];
    try_package("a", triangle.clone()).unwrap();
    triangle.instances[0].scale = 1e25;
    refused(triangle);
}

/// Un serveur génère plusieurs cartes à la fois : même numéro de programme, même paquet.
#[test]
fn threads_writing_the_same_package_all_succeed() {
    let parent = folder("fils");
    let package = package("a");
    for round in 0..50 {
        let dir = parent.join(format!("{round}.dsmap"));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| package.write(&dir).unwrap());
            }
        });
    }
    // Aucun dossier temporaire oublié.
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 50);
}

/// Change un fichier et refait les empreintes, comme quelqu'un qui connaît le format.
fn forge(dir: &Path, name: &str, bytes: &[u8]) {
    let hash = |bytes: &[u8]| blake3::hash(bytes).to_hex().to_string();
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    let map = || {
        let hash = drone_course::map_hash(&read("decor.dscol"), &read("course.json"));
        blake3::Hash::from_bytes(hash).to_hex().to_string()
    };
    let (old, old_map) = (hash(&read(name)), map());
    fs::write(dir.join(name), bytes).unwrap();
    edit_manifest(dir, &old, &hash(bytes));
    if old_map != map() {
        edit_manifest(dir, &old_map, &map());
    }
}

fn edit_manifest(dir: &Path, from: &str, to: &str) {
    let path = dir.join("manifest.json");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(&path, text.replace(from, to)).unwrap();
}

/// Des objets sans fin débordaient la pile pendant la recherche des zones trop denses.
#[test]
fn an_endless_decor_is_refused_without_a_crash() {
    let dir = folder("sans-fin").join("a.dsmap");
    package("a").write(&dir).unwrap();
    let mut endless = scene();
    endless.capsules.clear();
    endless.meshes = vec![dscol::Mesh {
        vertices: vec![[-1e38; 3], [1e38, 0.0, 1e38], [0.0, 1e38, 0.0]],
        triangles: vec![[0, 1, 2]; 200],
        triangle_materials: vec![0; 200],
    }];
    endless.instances = vec![dscol::Instance {
        mesh: 0,
        object_id: 5,
        position: [0.0; 3],
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale: 1e300,
    }];
    forge(&dir, "decor.dscol", &endless.to_bytes());
    let e = Package::read(&dir).unwrap_err().to_string();
    assert!(e.contains("decor.dscol"), "{e}");
}

/// Ce que les empreintes des fichiers ne disent pas.
#[test]
fn a_well_signed_but_inconsistent_package_is_refused() {
    let root = folder("incoherent");
    type Break = fn(&Path);
    let cases: [(&str, &str, Break); 6] = [
        ("format", "format 2", |d| {
            edit_manifest(d, "\"format\": 1", "\"format\": 2")
        }),
        ("carte", "empreinte de carte", |d| {
            edit_manifest(d, "\"map_hash\": \"b3:", "\"map_hash\": \"b3:0")
        }),
        ("objets", "objects.json", |d| {
            forge(d, "objects.json", br#"{"0000000000000006":"cable"}"#)
        }),
        ("version", "version", |d| {
            edit_manifest(d, "\"1.0.0\",\n    \"name\"", "\"1.0\",\n    \"name\"")
        }),
        ("profil", "profil", |d| {
            edit_manifest(d, "standard", "facile")
        }),
        ("apercu", "aperçu", |d| {
            edit_manifest(d, "final", "preview")
        }),
    ];
    for (name, word, break_it) in cases {
        let dir = root.join(name);
        package("a").write(&dir).unwrap();
        break_it(&dir);
        let e = Package::read(&dir).expect_err(name).to_string();
        assert!(e.contains(word), "{name} : {e}");
    }
}

#[test]
fn a_giant_file_is_refused_before_reading() {
    let dir = folder("geant").join("a.dsmap");
    package("a").write(&dir).unwrap();
    // Un fichier creux : rien n'est écrit sur le disque.
    let giant = fs::File::create(dir.join("course.json")).unwrap();
    giant.set_len(33 << 20).unwrap();
    assert!(matches!(Package::read(&dir), Err(PackageError::TooBig(_))));
}

/// Le jeu peut lire pendant qu'un autre programme publie.
#[test]
fn a_reader_never_sees_half_a_package() {
    let root = folder("moitie");
    let package = package("a");
    std::thread::scope(|s| {
        let writer = s.spawn(|| {
            for k in 0..20 {
                package.write(&root.join(k.to_string())).unwrap();
            }
        });
        let mut k = 0;
        while !writer.is_finished() {
            let dir = root.join(k.to_string());
            if dir.exists() {
                Package::read(&dir).unwrap();
                k += 1;
            }
        }
    });
}

#[test]
fn leftovers_are_swept_but_never_a_write_in_progress() {
    let root = folder("restes");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7_200);
    let part = |name: &str| {
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("course.json"), "{}").unwrap();
        fs::File::open(dir).unwrap()
    };
    let dead = ".part-7-0-1.0.0.dsmap";
    part(dead).set_modified(old).unwrap();
    // Récent, tenu par son programme, ou nommé par quelqu'un d'autre.
    let kept = [
        ".part-7-1-1.0.0.dsmap",
        ".part-7-2-1.0.0.dsmap",
        ".part-mes-notes",
        ".part-7-notes.dsmap",
        ".part-7-3-notes",
    ];
    part(kept[0]);
    let slow = part(kept[1]);
    slow.set_modified(old).unwrap();
    slow.lock().unwrap();
    for name in &kept[2..] {
        part(name).set_modified(old).unwrap();
    }
    package("a").write(&root.join("a.dsmap")).unwrap();
    assert!(!root.join(dead).exists());
    for name in kept {
        assert!(root.join(name).join("course.json").exists(), "{name}");
    }
}

/// L'ouvrir attendrait son autre bout, sans fin.
#[test]
fn a_pipe_named_like_a_leftover_does_not_block() {
    let root = folder("tube");
    let pipe = root.join(".part-7-0-1.0.0.dsmap");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let (done, wait) = std::sync::mpsc::channel();
    let dir = root.join("a.dsmap");
    std::thread::spawn(move || done.send(package("a").write(&dir).is_ok()));
    let written = wait.recv_timeout(std::time::Duration::from_secs(3));
    assert_eq!(written, Ok(true));
    assert!(pipe.exists());
}

/// Sans ce verrou, une écriture lente passerait pour un reste.
#[test]
fn a_write_in_progress_holds_its_folder() {
    let root = folder("tenu");
    let package = package("a");
    // Vu une fois suffit : 200 écritures forcées sur un disque occupé dépassent le délai d'un essai.
    let seen = std::sync::atomic::AtomicBool::new(false);
    let held = std::thread::scope(|s| {
        let writer = s.spawn(|| {
            for k in (0..200).take_while(|_| !seen.load(Relaxed)) {
                package.write(&root.join(format!("{k}.dsmap"))).unwrap();
            }
        });
        let mut held = false;
        while !held && !writer.is_finished() {
            let entries = fs::read_dir(&root).unwrap().flatten();
            held = entries
                .filter(|e| e.file_name().to_string_lossy().starts_with(".part-"))
                .filter_map(|e| fs::File::open(e.path()).ok())
                .any(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)));
        }
        seen.store(true, Relaxed);
        held
    });
    assert!(held);
}
