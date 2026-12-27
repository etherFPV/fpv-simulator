use dscol::{Capsule, DscolError, Instance, Material, Mesh, Scene};

/// Petit décor qui utilise chaque sorte d'élément.
fn scene() -> Scene {
    Scene {
        materials: vec![Material {
            id: 7,
            restitution: 0.5,
            friction: 1.0,
        }],
        meshes: vec![Mesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            triangle_materials: vec![0],
        }],
        instances: vec![Instance {
            mesh: 0,
            object_id: 258,
            position: [1.0, 2.0, -2.0],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 2.0,
        }],
        capsules: vec![Capsule {
            ends: [[0.0, 0.0, 1.0], [0.0, 0.0, 2.0]],
            radius: 0.5,
            material: 0,
            object_id: 3,
        }],
    }
}

/// Refait l'empreinte, pour atteindre les contrôles placés derrière elle.
fn resign(bytes: &mut [u8]) {
    let hash = blake3::hash(&bytes[48..]);
    bytes[16..48].copy_from_slice(hash.as_bytes());
}

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .chars()
        .filter_map(|c| c.to_digit(16))
        .map(|d| d as u8)
        .collect();
    digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect()
}

#[test]
fn footprint_covers_everything_seen_from_above() {
    let near = |found: Option<[[f64; 2]; 2]>, expected: [[f64; 2]; 2]| {
        let gaps = found.unwrap().into_iter().flatten();
        let gaps = gaps.zip(expected.into_iter().flatten());
        gaps.for_each(|(a, b)| assert!((a - b).abs() < 1e-9, "{found:?}"));
    };
    // Triangle doublé, posé en (1, 2) ; câble vertical de 0,5 m de rayon à l'origine.
    let mut s = scene();
    near(s.footprint(), [[-0.5, -0.5], [3.0, 4.0]]);
    // Un quart de tour autour de z : x devient y, y devient -x.
    let h = 0.5f64.sqrt();
    s.instances[0].rotation_wxyz = [h, 0.0, 0.0, h];
    near(s.footprint(), [[-1.0, -0.5], [1.0, 4.0]]);
    // Un quart de tour autour de x : le triangle est debout.
    s.instances[0].rotation_wxyz = [h, h, 0.0, 0.0];
    near(s.footprint(), [[-0.5, -0.5], [3.0, 2.0]]);
    assert_eq!(Scene::default().footprint(), None);
}

#[test]
fn round_trip() {
    let mut s = scene();
    // Nombre impair de triangles et de sommets variés : le bourrage change.
    s.meshes.push(Mesh {
        vertices: vec![[0.1, -0.2, 0.3]; 4],
        triangles: vec![[0, 1, 2], [1, 2, 3]],
        triangle_materials: vec![0, 0],
    });
    assert_eq!(Scene::from_bytes(&s.to_bytes()), Ok(s));
    let empty = Scene::default();
    assert_eq!(Scene::from_bytes(&empty.to_bytes()), Ok(empty));
}

/// Le format est un contrat entre projets : si ce test casse, changer `VERSION`.
#[test]
fn frozen_bytes() {
    let body = hex("
        0100000000000000 0100000000000000 0100000000000000 0100000000000000
        07000000 00000000 000000000000e03f 000000000000f03f
        0300000000000000 0100000000000000
        00000000 00000000 00000000
        0000803f 00000000 00000000
        00000000 0000803f 00000000
        00000000 01000000 02000000
        00000000 00000000
        00000000 00000000 0201000000000000
        000000000000f03f 0000000000000040 00000000000000c0
        000000000000f03f 0000000000000000 0000000000000000 0000000000000000
        0000000000000040
        00000000 00000000 0300000000000000
        0000000000000000 0000000000000000 000000000000f03f
        0000000000000000 0000000000000000 0000000000000040
        000000000000e03f");
    let mut expected = hex("4453434f4c0d0a1a 01000000 00000000");
    expected.extend_from_slice(blake3::hash(&body).as_bytes());
    expected.extend_from_slice(&body);
    assert_eq!(scene().to_bytes(), expected);
}

#[test]
fn any_changed_byte_is_refused() {
    let good = scene().to_bytes();
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 1;
        assert!(Scene::from_bytes(&bad).is_err(), "octet {i}");
    }
}

#[test]
fn any_truncation_is_refused() {
    let good = scene().to_bytes();
    for len in 0..good.len() {
        let mut bad = good[..len].to_vec();
        assert!(Scene::from_bytes(&bad).is_err(), "longueur {len}");
        // Même avec une empreinte juste, la lecture ne doit pas déborder.
        if len >= 48 {
            resign(&mut bad);
            assert_eq!(
                Scene::from_bytes(&bad),
                Err(DscolError::Truncated),
                "longueur {len}"
            );
        }
    }
}

#[test]
fn trailing_bytes_and_padding_are_refused() {
    let mut long = scene().to_bytes();
    long.extend_from_slice(&[0; 8]);
    resign(&mut long);
    assert_eq!(Scene::from_bytes(&long), Err(DscolError::BadLayout));

    let mut padded = scene().to_bytes();
    padded[84] = 1; // zéro qui suit l'identifiant du matériau
    resign(&mut padded);
    assert_eq!(Scene::from_bytes(&padded), Err(DscolError::BadLayout));
}

#[test]
fn unknown_version_is_named() {
    let mut bytes = scene().to_bytes();
    bytes[8] = 2;
    assert_eq!(
        Scene::from_bytes(&bytes),
        Err(DscolError::UnknownVersion(2))
    );
}

/// Une réservation faite avant le contrôle ferait échouer ce test : elle
/// dépasserait la mémoire adressable.
#[test]
fn huge_counts_are_refused_before_allocation() {
    // Les quatre nombres de l'en-tête, puis sommets et triangles du maillage.
    for offset in [48, 56, 64, 72, 104, 112] {
        for count in [1 << 33, 1 << 60, u64::MAX] {
            let mut bytes = scene().to_bytes();
            bytes[offset..offset + 8].copy_from_slice(&u64::to_le_bytes(count));
            resign(&mut bytes);
            assert_eq!(
                Scene::from_bytes(&bytes),
                Err(DscolError::Truncated),
                "position {offset}, nombre {count}"
            );
        }
    }
}

#[test]
fn invalid_content_is_refused_and_named() {
    type Break = fn(&mut Scene);
    let cases: [(&str, Break); 26] = [
        ("materials[0].restitution", |s| {
            s.materials[0].restitution = 1.1
        }),
        ("materials[0].friction", |s| {
            s.materials[0].friction = f64::NAN
        }),
        ("materials[1].id", |s| {
            s.materials.push(s.materials[0].clone())
        }),
        ("meshes[0].triangles", |s| {
            s.meshes[0].triangles.clear();
            s.meshes[0].triangle_materials.clear();
        }),
        ("meshes[0].vertices[1]", |s| {
            s.meshes[0].vertices[1][2] = f32::NAN
        }),
        ("meshes[0].triangles[0]", |s| {
            s.meshes[0].triangles[0][1] = 3
        }),
        ("meshes[0].triangle_materials[0]", |s| {
            s.meshes[0].triangle_materials[0] = 1;
        }),
        ("instances[0].mesh", |s| s.instances[0].mesh = 1),
        ("instances[0].position", |s| {
            s.instances[0].position[0] = f64::INFINITY;
        }),
        ("instances[0].rotation_wxyz", |s| {
            s.instances[0].rotation_wxyz = [0.0; 4];
        }),
        ("instances[0].rotation_wxyz", |s| {
            s.instances[0].rotation_wxyz[0] = 1.01;
        }),
        ("instances[0].rotation_wxyz", |s| {
            s.instances[0].rotation_wxyz[3] = f64::NAN;
        }),
        ("instances[0].scale", |s| s.instances[0].scale = 0.0),
        ("instances[0].scale", |s| s.instances[0].scale = -1.0),
        ("instances[0].scale", |s| s.instances[0].scale = f64::NAN),
        ("instances[0].scale", |s| {
            s.instances[0].scale = f64::INFINITY
        }),
        ("capsules[0].ends", |s| s.capsules[0].ends[1][0] = f64::NAN),
        ("capsules[0].radius", |s| s.capsules[0].radius = 0.0),
        ("capsules[0].radius", |s| {
            s.capsules[0].radius = f64::INFINITY
        }),
        ("capsules[0].material", |s| s.capsules[0].material = 1),
        // Finies, mais sans mesure avec un décor.
        ("meshes[0].vertices[1]", |s| {
            s.meshes[0].vertices[1][2] = 1e38
        }),
        ("instances[0].position", |s| {
            s.instances[0].position[0] = -1e300
        }),
        ("instances[0].scale", |s| s.instances[0].scale = 1e300),
        ("instances[0].scale", |s| s.instances[0].scale = 1e-300),
        ("capsules[0].ends", |s| s.capsules[0].ends[1][0] = 1e300),
        ("capsules[0].radius", |s| s.capsules[0].radius = 1e300),
    ];
    for (expected, break_it) in cases {
        let mut s = scene();
        break_it(&mut s);
        match Scene::from_bytes(&s.to_bytes()) {
            Err(DscolError::Invalid { field, .. }) => assert_eq!(field, expected),
            other => panic!("{expected} : {other:?}"),
        }
    }
}

/// Cette erreur ne peut venir que de l'appelant : elle décalerait tout le fichier.
#[test]
fn one_material_per_triangle() {
    let mut s = scene();
    s.meshes[0].triangle_materials.push(0);
    assert!(s.validate().is_err());
}
