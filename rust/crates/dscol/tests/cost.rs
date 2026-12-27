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

/// Pire cas permis. Lancer avec `--release --ignored --nocapture`.
#[test]
#[ignore = "mesure"]
fn cost_of_the_largest_scene() {
    let many = (0..5_000).map(|k| {
        place(
            k + 1,
            [(k % 70) as f64 * 3.0, (k / 70) as f64 * 3.0, 0.0],
            1.0,
        )
    });
    let s = scene(sheet(31, 0.08), many.collect());
    let start = std::time::Instant::now();
    s.check_cost().unwrap();
    let placed = s.meshes[0].triangles.len() * s.instances.len();
    println!("{placed} triangles posés : {:?}", start.elapsed());
    assert!(start.elapsed().as_secs_f64() < 2.0);
}
