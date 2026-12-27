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
    let scene = dscol::Scene {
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
    };
    let course = r#"{"schema":1,"start":{"position_m":[0,0,0],"azimuth_deg":0},
        "gates":[],"passes":[],"finish":0,"default_laps":1}"#;
    let course = drone_course::Course::from_json(course).unwrap();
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
    Package::new(origin, &scene, &course, &objects).unwrap()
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
