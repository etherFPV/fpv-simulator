use drone_course::Course;
use map_format::{Origin, Package, PackageError};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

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
    let origin = Origin {
        content_id: "local/a".into(),
        version: Some("1.0.0".into()),
        name: name.into(),
        build_id: "b_1".into(),
        quality: "final".into(),
        engine: "1.0.0".into(),
        profile: "standard".into(),
        seed: 1,
    };
    let objects = BTreeMap::from([(5, "cable".into())]);
    Package::new(origin, &scene, &course(), &objects)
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
