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
    // 75 cm / 6,25 cm : 288 triangles à portée du drone.
    let one = scene(sheet(40, 0.0625), vec![place(7, [0.0, 0.0, 0.01], 1.0)]);
    assert_eq!(one.check_cost(), Ok(()));
    let mut two = one.clone();
    two.instances.push(place(9, [0.0, 0.0, 0.05], 1.0));
    match Scene::from_bytes(&two.to_bytes()) {
        Err(DscolError::TooDense { objects, count, .. }) => {
            assert_eq!(objects, [7, 9]);
            assert_eq!(count, 576);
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
        Err(DscolError::TooDense { objects, count, .. }) => {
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

/// Temps processeur de ce fil, en secondes : l'attente d'un cœur occupé ailleurs n'y compte pas.
fn cpu_s() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
    let nanoseconds: f64 = stat.split(' ').next().unwrap().parse().unwrap();
    nanoseconds * 1e-9
}

/// Des triangles immenses et serrés, partout : durée du refus. Lancer comme le suivant.
#[test]
#[ignore = "mesure"]
fn a_scene_too_long_to_check_is_refused() {
    let mut huge = hedges(5_000, |k| [0.02 * k as f64, 0.0, 0.0]);
    for i in &mut huge.instances {
        i.scale = 200.0;
    }
    let (start, cpu) = (std::time::Instant::now(), cpu_s());
    assert_eq!(huge.check_cost(), Err(DscolError::TooLong));
    let cpu = cpu_s() - cpu;
    println!("refus : {:?}, processeur {cpu:.2} s", start.elapsed());
    assert!(cpu < 4.0, "{cpu} s");
}

/// Mémoire de pointe de ce processus, en Mio.
fn peak_mib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u64>()
        .unwrap()
        / 1024
}

/// Petits triangles isolés, un par mètre : autant de cases que de triangles.
#[test]
#[ignore = "mesure"]
fn cost_of_the_most_scattered_scene() {
    let vertices = (0..10_000u32).flat_map(|k| {
        let [x, y] = [k % 100, k / 100].map(|i| i as f32);
        [[x, y, 0.0], [x + 0.1, y, 0.0], [x, y + 0.1, 0.0]]
    });
    let mesh = Mesh {
        vertices: vertices.collect(),
        triangles: (0..10_000).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect(),
        triangle_materials: vec![0; 10_000],
    };
    let many = (0..1_000u32).map(|k| {
        let [x, y] = [k % 32, k / 32].map(|i| 100.0 * f64::from(i));
        place(u64::from(k) + 1, [x, y, 0.0], 1.0)
    });
    let s = scene(mesh, many.collect());
    let (before, cpu) = (peak_mib(), cpu_s());
    s.check_cost().unwrap();
    let cpu = cpu_s() - cpu;
    println!(
        "isolés : processeur {cpu:.2} s, pointe {} Mio, dont {before} avant",
        peak_mib()
    );
    // Quatre secondes ici, comme pour compter les cases seules ; 82 s et 15,9 Go quand chaque case
    // en créait 26 autres.
    assert!(cpu < 10.0 && peak_mib() < 1024, "{cpu} s");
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
        let (start, cpu) = (std::time::Instant::now(), cpu_s());
        s.check_cost().unwrap();
        let cpu = cpu_s() - cpu;
        let placed = s.meshes[0].triangles.len() * s.instances.len();
        println!(
            "{placed} triangles posés, côté {step} m : {:?}, processeur {cpu:.2} s",
            start.elapsed()
        );
        assert!(cpu < 2.0, "{cpu} s");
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
        Err(DscolError::TooDense { objects, count, .. }) => {
            assert_eq!(count, 99);
            assert_eq!((objects.len(), objects[0]), (99, 1_000));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(cables(20, 0.0).check_cost(), Ok(()));
    assert_eq!(cables(5_000, 0.1).check_cost(), Ok(()));
}

/// Cube fermé de côté `size`.
fn cube(size: f32) -> Mesh {
    let vertices = (0..8)
        .map(|k| [0, 1, 2].map(|a| (k >> a & 1) as f32 * size))
        .collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let halves = quads
        .iter()
        .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]);
    Mesh {
        vertices,
        triangles: halves.collect(),
        triangle_materials: vec![0; 12],
    }
}

/// `per` cubes dans chaque case d'un bloc de 6 cases de côté.
fn crowd(per: u32, size: f32) -> Scene {
    let at = (0..216 * per).map(|k| {
        let (cell, n) = (k / per, f64::from(k % per));
        let [x, y, z] = [cell % 6, cell / 6 % 6, cell / 36].map(|i| f64::from(i) * 0.25 + 0.05);
        place(u64::from(k) + 1, [x + 0.001 * n, y, z], 1.0)
    });
    scene(cube(size), at.collect())
}

/// Le drone couvre plusieurs cases : chacune peut être acceptable, pas leur ensemble.
#[test]
fn neighbouring_cells_are_counted_together() {
    // 27 cases de 12 petits triangles, puis de 24.
    assert_eq!(crowd(1, 0.05).check_cost(), Ok(()));
    match crowd(2, 0.05).check_cost() {
        Err(DscolError::TooDense { objects, count, .. }) => {
            assert_eq!((objects.len(), count), (54, 648));
        }
        other => panic!("{other:?}"),
    }
    // Des petits et des grands, chacun sous la limite.
    let mut both = crowd(1, 0.05);
    let tall = |k: u32| Mesh {
        vertices: vec![[0.0, 0.0, 0.0], [0.0, 1.5, 0.0], [0.0, 1.5, 1.5 + k as f32]],
        triangles: vec![[0, 1, 2]],
        triangle_materials: vec![0],
    };
    for k in 0..60 {
        both.meshes.push(tall(k));
        let mut i = place(
            1_000 + u64::from(k),
            [0.6 + 0.001 * f64::from(k), 0.0, 0.0],
            1.0,
        );
        i.mesh = k + 1;
        both.instances.push(i);
    }
    match both.check_cost() {
        Err(DscolError::TooDense { objects, count, .. }) => {
            assert!(objects.iter().any(|o| *o < 1_000) && objects.iter().any(|o| *o >= 1_000));
            assert!(count > 350, "{count}");
        }
        other => panic!("{other:?}"),
    }
    both.instances.truncate(216 + 10);
    assert_eq!(both.check_cost(), Ok(()));
}

/// Une étendue sans fin ne se découpe pas : refus, sans déborder la pile.
#[test]
fn an_endless_scene_is_refused() {
    for scale in [1e9, 1e300] {
        let mut s = hedges(200, |k| [k as f64, 0.0, 0.0]);
        s.instances.iter_mut().for_each(|i| i.scale = scale);
        assert_eq!(s.check_cost(), Err(DscolError::TooLong), "{scale}");
    }
    // Infini moins infini : des sommets qui ne sont plus des nombres.
    let mut s = hedges(200, |k| [k as f64, 0.0, 0.0]);
    s.meshes[0].vertices.iter_mut().for_each(|v| *v = [1e38; 3]);
    let third = (1.0f64 / 3.0).sqrt();
    for i in &mut s.instances {
        (i.scale, i.rotation_wxyz) = (1e300, [0.0, third, third, third]);
    }
    assert_eq!(s.check_cost(), Err(DscolError::TooLong));
}

/// Trois cases voisines de 100 grands triangles : chacune est permise, le drone en touche 300 ;
/// avec 120, il en toucherait 360.
#[test]
fn large_triangles_of_neighbouring_cells_are_counted_together() {
    let walls = |per_cell: u32| {
        let wall = Mesh {
            vertices: vec![[0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 2.0]],
            triangles: vec![[0, 1, 2]],
            triangle_materials: vec![0],
        };
        let at = |k: u32| 0.25 * (f64::from(k) + 0.5) / f64::from(per_cell);
        let all = (0..3 * per_cell).map(|k| place(u64::from(k) + 1, [at(k), 0.0, 0.0], 1.0));
        scene(wall, all.collect()).check_cost()
    };
    assert_eq!(walls(100), Ok(()));
    match walls(120) {
        Err(DscolError::TooDense { objects, count, .. }) => {
            assert_eq!((objects.len(), count), (360, 360));
        }
        other => panic!("{other:?}"),
    }
}

/// Le message dit la taille de l'endroit compté : une case, ou tout ce que le drone touche.
#[test]
fn a_refusal_tells_the_size_of_the_place() {
    let same_cell = scene(sheet(40, 0.01), vec![place(1, [0.0; 3], 1.0)]);
    let text = |s: Scene| s.check_cost().unwrap_err().to_string();
    assert!(text(same_cell).contains("dans 25 cm"));
    assert!(text(crowd(2, 0.05)).contains("dans 75 cm"));
}
