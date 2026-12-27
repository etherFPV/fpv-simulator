use dscol::*;

/// Nappe horizontale de `n` × `n` carrés de côté `step`.
fn sheet(n: u32, step: f32) -> Mesh {
    let side = n + 1;
    let vertices = (0..side * side)
        .map(|k| [(k / side) as f32 * step, (k % side) as f32 * step, 0.0])
        .collect();
    let triangles: Vec<_> = (0..n * n)
        .flat_map(|k| {
            let a = k / n * side + k % n;
            [[a, a + side, a + side + 1], [a, a + side + 1, a + 1]]
        })
        .collect();
    Mesh {
        vertices,
        triangle_materials: vec![0; triangles.len()],
        triangles,
    }
}

fn place(object_id: u64, position: [f64; 3], scale: f64) -> Instance {
    Instance {
        mesh: 0,
        object_id,
        position,
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale,
    }
}

fn scene(mesh: Mesh, instances: Vec<Instance>) -> Scene {
    Scene {
        materials: vec![Material {
            id: 0,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![mesh],
        instances,
        capsules: vec![],
    }
}

/// Deux objets acceptables seuls peuvent être trop fins ensemble, y compris au chargement.
#[test]
fn stacked_objects_are_counted_together() {
    // 25 cm / 2,5 cm : 200 triangles par case.
    let one = scene(sheet(40, 0.025), vec![place(7, [0.0, 0.0, 0.01], 1.0)]);
    assert_eq!(one.check_cost(), Ok(()));
    let mut two = one.clone();
    two.instances.push(place(9, [0.0, 0.0, 0.05], 1.0));
    match Scene::from_bytes(&two.to_bytes()) {
        Err(DscolError::TooDense { objects, count }) => {
            assert_eq!(objects, [7, 9]);
            assert!(count > 256, "{count}");
        }
        other => panic!("{other:?}"),
    }
    // Côte à côte : aucun souci.
    two.instances[1].position[0] = 5.0;
    assert_eq!(two.check_cost(), Ok(()));
}

#[test]
fn scale_and_rotation_are_taken_into_account() {
    let fine = |scale, rotation_wxyz| {
        let mut s = scene(sheet(60, 0.01), vec![place(1, [0.0; 3], scale)]);
        s.instances[0].rotation_wxyz = rotation_wxyz;
        s.check_cost()
    };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    for turn in [
        [1.0, 0.0, 0.0, 0.0],
        [half, 0.0, half, 0.0],
        [half, 0.0, 0.0, half],
    ] {
        assert!(matches!(fine(1.0, turn), Err(DscolError::TooDense { .. })));
        assert_eq!(fine(10.0, turn), Ok(()));
    }
}

#[test]
fn too_many_placed_triangles_are_refused() {
    let many = (0..60_000).map(|k| place(k + 1, [k as f64 * 10.0, 0.0, 0.0], 1.0));
    let s = scene(sheet(10, 0.5), many.collect());
    assert!(matches!(s.check_cost(), Err(DscolError::TooMany { .. })));
}

/// Haie de 50 m, posée debout.
fn hedges(count: u64, place_at: impl Fn(u64) -> [f64; 3]) -> Scene {
    let wall = Mesh {
        vertices: vec![
            [0.0, -25.0, 0.0],
            [0.0, 25.0, 0.0],
            [0.0, 25.0, 1.0],
            [0.0, -25.0, 1.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        triangle_materials: vec![0; 2],
    };
    scene(
        wall,
        (0..count).map(|k| place(k + 1, place_at(k), 1.0)).collect(),
    )
}

/// Peu de triangles, mais tous à portée du drone au même endroit.
#[test]
fn stacked_large_triangles_are_refused_and_named() {
    let same = hedges(300, |k| [1e-4 * k as f64, 0.0, 0.0]);
    match same.check_cost() {
        Err(DscolError::TooDense { objects, count }) => {
            assert!(objects.len() > 100 && count > 128, "{count}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(hedges(300, |k| [k as f64, 0.0, 0.0]).check_cost(), Ok(()));
    // Croisées en étoile : elles ne se rejoignent qu'en un point.
    let mut star = hedges(300, |_| [0.0; 3]);
    for (k, i) in star.instances.iter_mut().enumerate() {
        let half = k as f64 * std::f64::consts::PI / 600.0;
        i.rotation_wxyz = [half.cos(), 0.0, 0.0, half.sin()];
    }
    assert!(matches!(
        star.check_cost(),
        Err(DscolError::TooDense { .. })
    ));
}

/// Des triangles immenses et serrés, partout : le contrôle lui-même ne doit pas durer.
#[test]
fn a_scene_too_long_to_check_is_refused() {
    let mut huge = hedges(5_000, |k| [0.02 * k as f64, 0.0, 0.0]);
    for i in &mut huge.instances {
        i.scale = 200.0;
    }
    let start = std::time::Instant::now();
    // Le contrôle s'arrête : aucun objet n'est accusé à tort.
    assert_eq!(huge.check_cost(), Err(DscolError::TooLong));
    assert!(start.elapsed().as_secs_f64() < 4.0);
}

/// Pire cas permis. Lancer avec `--release --ignored --nocapture`.
#[test]
#[ignore = "mesure"]
fn cost_of_the_largest_scene() {
    // Petits triangles, puis grands.
    for step in [0.08, 0.3] {
        // Nappes posées côte à côte.
        let side = f64::from(step) * 38.0;
        let many = (0..5_000u32).map(|k| {
            let at = [f64::from(k % 70) * side, f64::from(k / 70) * side, 0.0];
            place(u64::from(k) + 1, at, 1.0)
        });
        let s = scene(sheet(31, step), many.collect());
        let start = std::time::Instant::now();
        s.check_cost().unwrap();
        let placed = s.meshes[0].triangles.len() * s.instances.len();
        println!(
            "{placed} triangles posés, côté {step} m : {:?}",
            start.elapsed()
        );
        assert!(start.elapsed().as_secs_f64() < 2.0);
    }
}

/// Câbles de 50 cm, écartés de `gap`.
fn cables(count: u64, gap: f64) -> Scene {
    let mut s = hedges(1, |_| [100.0, 0.0, 0.0]);
    s.capsules = (0..count)
        .map(|k| Capsule {
            ends: [[0.0, gap * k as f64, 2.0], [0.5, gap * k as f64, 2.0]],
            radius: 0.01,
            material: 0,
            object_id: 1_000 + k,
        })
        .collect();
    s
}

/// Un câble coûte autant que quatre grands triangles.
#[test]
fn stacked_cables_are_refused_and_named() {
    match cables(99, 0.0).check_cost() {
        Err(DscolError::TooDense { objects, count }) => {
            assert_eq!(count, 99);
            assert_eq!((objects.len(), objects[0]), (99, 1_000));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(cables(20, 0.0).check_cost(), Ok(()));
    assert_eq!(cables(5_000, 0.1).check_cost(), Ok(()));
}
