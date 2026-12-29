//! Vent derrière les bâtiments. Comparé à un cube plein ; ouvertures : [supposé], non comparé.
use dscol::{Instance, Material, Mesh, Scene};
use glam::{DQuat, DVec3, dvec2, dvec3};
use std::sync::Arc;
use weather::*;

const Z0: f64 = 0.03;

/// Vent de l'ouest : il souffle vers +x.
fn scenario(from_deg: f64) -> Scenario {
    Scenario {
        id: "essai".into(),
        seed: 1,
        turbulence_height_m: 3.0,
        sun: None,
        wind_mps: 10.0,
        wind_from_deg: from_deg,
        gust_mps: 10.0,
        gust_interval_s: 20.0,
        gust_length_m: 40.0,
        turbulence: 1.0,
        roughness_m: Z0,
        air: None,
        visibility_m: 20_000.0,
        cloud_cover: None,
        precipitation: None,
    }
}

/// Pavés fermés : coin bas, coin haut.
fn scene(blocks: &[(DVec3, DVec3)]) -> Scene {
    let mut scene = Scene {
        materials: vec![Material {
            id: 2,
            restitution: 0.3,
            friction: 0.5,
        }],
        ..Scene::default()
    };
    for (low, high) in blocks {
        let corner = |k: usize| {
            let pick = |a: usize| if k >> a & 1 == 0 { low[a] } else { high[a] };
            [pick(0) as f32, pick(1) as f32, pick(2) as f32]
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let split = |[a, b, c, d]: [u32; 4]| [[a, b, c], [a, c, d]];
        scene.instances.push(Instance {
            mesh: scene.meshes.len() as u32,
            object_id: scene.meshes.len() as u64,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        });
        scene.meshes.push(Mesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads.into_iter().flat_map(split).collect(),
            triangle_materials: vec![0; 12],
        });
    }
    scene.validate().unwrap();
    scene
}

fn map(blocks: &[(DVec3, DVec3)], from_deg: f64, cell: f64) -> WindMap {
    let made = WindMap::new(&scene(blocks), &scenario(from_deg), 0.0, cell);
    made.unwrap().expect("un bâtiment")
}

/// Hauteur du cube d'essai.
const H: f64 = 10.0;

fn cube(from_deg: f64, cell: f64) -> WindMap {
    let half = 0.5 * H;
    map(
        &[(dvec3(-half, -half, 0.0), dvec3(half, half, H))],
        from_deg,
        cell,
    )
}

/// Murs, sol et toit épais de 0,2 m autour d'une pièce de 12 × 12 × 6 m.
fn room() -> Vec<(DVec3, DVec3)> {
    vec![
        (dvec3(-6.0, -6.0, 0.0), dvec3(6.0, 6.0, 0.2)),
        (dvec3(-6.0, -6.0, 5.8), dvec3(6.0, 6.0, 6.0)),
        (dvec3(-6.0, -6.0, 0.0), dvec3(-5.8, 6.0, 6.0)),
        (dvec3(5.8, -6.0, 0.0), dvec3(6.0, 6.0, 6.0)),
        (dvec3(-6.0, -6.0, 0.0), dvec3(6.0, -5.8, 6.0)),
        (dvec3(-6.0, 5.8, 0.0), dvec3(6.0, 6.0, 6.0)),
    ]
}

/// Il ne pleut pas sous une dalle, mais il pleut par son trou et à côté.
#[test]
fn a_slab_keeps_the_rain_out() {
    let slab = |x: [f64; 2]| (dvec3(x[0], -4.0, 3.0), dvec3(x[1], 4.0, 3.2));
    let ground = (dvec3(-10.0, -10.0, -0.5), dvec3(10.0, 10.0, 0.0));
    let scene = scene(&[slab([-6.0, -1.0]), slab([1.0, 6.0]), ground]);
    let top = roofs(&scene, dvec2(-12.0, -12.0), 0.5, [49, 49]);
    let at = |x: f64, y: f64| {
        let node = |v: f64| ((v + 12.0) / 0.5) as usize;
        top[node(x) + 49 * node(y)]
    };
    assert_eq!((at(-3.0, 0.0), at(3.0, 3.5)), (3.2, 3.2));
    assert_eq!((at(0.0, 0.0), at(3.0, 5.0)), (0.0, 0.0));
    assert_eq!(at(-11.0, 0.0), f32::NEG_INFINITY);
}

/// Un filet laisse passer la pluie et le vent, même au-dessus et autour d'un bâtiment.
#[test]
fn a_net_stops_neither_rain_nor_wind() {
    let house = (dvec3(-4.0, -4.0, 0.0), dvec3(4.0, 4.0, 5.0));
    let net = [
        (dvec3(-15.0, -15.0, 8.0), dvec3(15.0, 15.0, 8.05)),
        (dvec3(-15.0, -15.0, 0.0), dvec3(-14.95, 15.0, 8.0)),
    ];
    let bare = scene(&[house]);
    let covered = made_of(&[(house, 2), (net[0], 20), (net[1], 20)]);
    let rain = |s: &Scene| roofs(s, dvec2(-20.0, -20.0), 0.5, [81, 81]);
    assert_eq!(rain(&covered), rain(&bare));
    let wind = |s: &Scene| WindMap::new(s, &scenario(270.0), 0.0, CELL_M).unwrap();
    assert!(wind(&covered) == wind(&bare));
    let alone = made_of(&net.map(|n| (n, 20)));
    assert_eq!(wind(&alone), None);
}

#[test]
fn an_empty_map_and_a_huge_one_have_no_wind_map() {
    let west = scenario(270.0);
    let flat = [(dvec3(-50.0, -50.0, -0.5), dvec3(50.0, 50.0, 0.0))];
    for blocks in [&[][..], &flat] {
        assert_eq!(WindMap::new(&scene(blocks), &west, 0.0, CELL_M), Ok(None));
        assert!(!WindMap::is_needed(&scene(blocks), &west, 0.0, CELL_M));
    }
    let log = wooden(&[(dvec3(0.0, 0.0, 0.0), dvec3(6.0, 2.5, 2.5))]);
    assert_eq!(WindMap::new(&log, &west, 0.0, CELL_M), Ok(None));
    let huge = [(dvec3(0.0, 0.0, 0.0), dvec3(5000.0, 5000.0, 50.0))];
    let refused = WindMap::new(&scene(&huge), &west, 0.0, CELL_M);
    assert_eq!(refused, Err(WindMapError::TooLarge));
    assert!(!WindMap::is_needed(&scene(&huge), &west, 0.0, CELL_M));
    assert!(WindMap::is_needed(&scene(&room()), &west, 0.0, CELL_M));
}

#[test]
fn no_air_moves_in_a_closed_room() {
    // Un bloc au loin décale la grille : un mur peut alors couper une case en deux.
    for (n, from_deg) in (0..360).step_by(15).enumerate() {
        let shift = 0.4 * (n % 5) as f64;
        let far = dvec3(-20.0 - shift, -20.0 - shift, 0.0);
        let mut blocks = room();
        blocks.push((far, far + 3.0));
        let map = map(&blocks, f64::from(from_deg), CELL_M);
        let steps =
            |low: f64, high: f64| (0..=20).map(move |n| low + (high - low) * f64::from(n) / 20.0);
        for x in steps(-5.7, 5.7) {
            for y in steps(-5.7, 5.7) {
                for z in steps(0.3, 5.7) {
                    let at = dvec3(x, y, z);
                    let wind = map.at(at);
                    assert_eq!(wind, Some((DVec3::ZERO, DVec3::ZERO)), "{from_deg}° {at}");
                }
            }
        }
        let (above, _) = map.at(dvec3(0.0, 0.0, 9.0)).unwrap();
        assert!(above.length() > 0.5, "{above}");
    }
}

#[test]
fn the_wind_turns_back_behind_a_cube() {
    let map = cube(270.0, CELL_M);
    let along = |back: f64| map.at(dvec3(0.5 * H + back, 0.0, 0.1 * H)).unwrap().0.x;
    assert!(along(0.5 * H) < 0.0);
    // Fin de la poche : là où le vent repart vers l'avant. Formule de Röckle : 1,45 H.
    let end = (10..400)
        .map(|n| 0.1 * f64::from(n))
        .find(|b| along(*b) > 0.0);
    let end = end.unwrap() / H;
    assert!((end - 1.45).abs() < 0.25 * 1.45, "{end} H");
    // Une turbulence plus forte qu'en terrain ouvert, et le vent d'avant loin devant.
    assert!(map.at(dvec3(H, 0.0, 0.5 * H)).unwrap().1.z > 1.5);
}

#[test]
fn a_hole_lets_the_wind_through() {
    let wall = |y: [f64; 2], z: [f64; 2]| (dvec3(0.0, y[0], z[0]), dvec3(0.2, y[1], z[1]));
    // Un sol, sinon le linteau passerait pour le sol.
    let ground = (dvec3(-6.0, -14.0, -0.2), dvec3(6.0, 14.0, 0.0));
    let whole = map(&[ground, wall([-10.0, 10.0], [0.0, 8.0])], 270.0, CELL_M);
    let holed = [
        ground,
        wall([-10.0, -3.0], [0.0, 8.0]),
        wall([3.0, 10.0], [0.0, 8.0]),
        wall([-3.0, 3.0], [6.0, 8.0]),
    ];
    let holed = map(&holed, 270.0, CELL_M);
    let behind = |m: &WindMap| m.at(dvec3(4.0, 0.0, 3.0)).unwrap().0.x;
    assert!(behind(&holed) > behind(&whole) + 0.1);
}

#[test]
fn the_wind_direction_only_turns_the_map() {
    // Vent de l'ouest, puis du sud : même bloc, hors de l'axe, un quart de tour plus loin.
    let west = [(dvec3(-5.0, 3.0, 0.0), dvec3(5.0, 13.0, H))];
    let south = [(dvec3(-13.0, -5.0, 0.0), dvec3(-3.0, 5.0, H))];
    let (west, south) = (map(&west, 270.0, CELL_M), map(&south, 180.0, CELL_M));
    let behind = west.at(dvec3(8.0, 8.0, 5.0)).unwrap().0.x;
    assert!(behind < 0.0, "{behind}");
    for (x, y, z) in [
        (8.0, 8.0, 1.0),
        (12.0, 4.0, 3.0),
        (20.0, 2.0, 9.0),
        (-9.0, 1.0, 2.0),
    ] {
        let a = west.at(dvec3(x, y, z)).unwrap().0;
        let b = south.at(dvec3(-y, x, z)).unwrap().0;
        assert!((a - dvec3(b.y, -b.x, b.z)).length() < 0.03, "{a} {b}");
    }
}

#[test]
fn only_buildings_and_their_wakes_are_computed() {
    // Un grand sol autour du cube ne change rien au vent, et ne rend pas la carte trop grande.
    let half = 0.5 * H;
    let ground = (dvec3(-500.0, -300.0, -0.5), dvec3(500.0, 300.0, 0.0));
    let alone = (dvec3(-half, -half, 0.0), dvec3(half, half, H));
    let wide = map(&[ground, alone], 270.0, CELL_M);
    let behind = |back: f64| wide.at(dvec3(half + back, 0.0, 1.0)).map(|w| w.0.x);
    assert!(behind(5.0).unwrap() < 0.0);
    assert_eq!(behind(100.0), None);
}

/// Vent vécu en vol, avec ou sans les obstacles.
fn flown(scenario: Scenario, map: Option<WindMap>) -> Weather {
    let open = Weather::new(Setup {
        scenario,
        seed: 5,
        shelter: 0.0,
        ground_z_m: 0.0,
    });
    let open = open.unwrap();
    match map {
        Some(map) => open.with_map(Arc::new(map)),
        None => open,
    }
}

/// 10 m/s de vent, sans turbulence : 0,05 m/s par centimètre au plus en entrant dans la grille,
/// par chaque côté et par le haut. Dehors, le vent d'avant, au bit près.
#[test]
fn entering_the_grid_is_never_felt() {
    let mut steady = scenario(270.0);
    steady.turbulence = 0.0;
    let map = cube(270.0, CELL_M);
    let (with, open) = (
        flown(steady.clone(), Some(map.clone())),
        flown(steady, None),
    );
    let side = |way: DVec3, z: f64| (way * 150.0 + z * DVec3::Z, -way);
    let mut paths = vec![
        (dvec3(0.0, 0.0, 90.0), -DVec3::Z),
        (dvec3(20.0, 0.0, 90.0), -DVec3::Z),
    ];
    for way in [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y] {
        paths.extend([side(way, 2.0), side(way, 10.0)]);
    }
    for (from, way) in paths {
        let at = |n: u32| from + way * (0.01 * f64::from(n));
        let edge = (0..15_000).find(|n| map.at(at(*n)).is_some()).unwrap();
        for n in (0..edge).step_by(50) {
            assert_eq!(with.wind(0, at(n)), open.wind(0, at(n)));
        }
        // Raccord fini, et encore à plus d'une case des murs.
        for n in edge - 1..edge + 600 {
            let jump = (with.wind(0, at(n + 1)) - with.wind(0, at(n))).length();
            assert!(
                jump <= 0.05,
                "{from}, {} cm après le bord : {jump}",
                n - edge
            );
        }
    }
}

/// Au-dessus d'une barre, l'air dévié atteint le haut de la grille : 0,015 m/s de saut sans raccord.
#[test]
fn the_top_of_the_grid_starts_with_the_open_wind() {
    let mut steady = scenario(270.0);
    steady.turbulence = 0.0;
    let bar = [(dvec3(-5.0, -40.0, 0.0), dvec3(5.0, 40.0, 10.0))];
    let map = map(&bar, 270.0, CELL_M);
    let with = flown(steady.clone(), Some(map.clone()));
    let open = flown(steady, None);
    for x in (-15..=15).step_by(3) {
        let at = |n: u32| dvec3(f64::from(x), 0.3, 40.0 - 0.01 * f64::from(n));
        let edge = (0..4000).find(|n| map.at(at(*n)).is_some()).unwrap();
        let gap = (with.wind(0, at(edge)) - open.wind(0, at(edge))).length();
        assert!(gap < 0.001, "x = {x} m : {gap}");
    }
}

/// Autour de blocs, à 10 m/s, sur des lignes dans les trois sens : le vent varie, mais ne saute
/// pas. Une pente forte se partage entre les millimètres ; un saut tient dans un seul.
#[test]
fn the_wind_never_jumps_near_an_edge() {
    let aligned = vec![(dvec3(-5.0, -5.0, 0.0), dvec3(5.0, 5.0, 10.0))];
    // Bas, et de travers sur les cases.
    let astray = vec![(dvec3(-4.3, -5.6, 0.0), dvec3(5.4, 3.7, 4.7))];
    // Deux hauteurs de toit dans une même case.
    let step = vec![
        (dvec3(-6.0, -6.0, 0.0), dvec3(0.7, 6.0, 4.3)),
        (dvec3(0.7, -6.0, 0.0), dvec3(6.0, 6.0, 4.8)),
    ];
    for blocks in [aligned, astray, step] {
        let steepest = steepest(&map(&blocks, 270.0, CELL_M), &blocks);
        println!("pente la plus forte : {steepest:.3} m/s par cm");
    }
}

/// Refuse un saut ; rend la pente la plus forte, en m/s par centimètre.
fn steepest(map: &WindMap, blocks: &[(DVec3, DVec3)]) -> f64 {
    // La place d'un mur est connue à 8 mm près.
    let inside = |p: DVec3| {
        let within = |(low, high): &(DVec3, DVec3)| {
            p.cmpgt(*low - 0.02).all() && p.cmplt(*high + 0.02).all()
        };
        blocks.iter().any(within)
    };
    let change = |a: DVec3, b: DVec3| match (map.at(a), map.at(b)) {
        (Some(from), Some(to)) if !inside(a) && !inside(b) => 10.0 * (to.0 - from.0).length(),
        _ => 0.0,
    };
    let mut steepest = 0.0f64;
    for (way, one, two) in [
        (DVec3::X, DVec3::Y, DVec3::Z),
        (DVec3::Y, DVec3::X, DVec3::Z),
        (DVec3::Z, DVec3::X, DVec3::Y),
    ] {
        for (i, j) in (0..20).flat_map(|i| (0..20).map(move |j| (i, j))) {
            let start = |axis: DVec3| if axis == DVec3::Z { 0.2 } else { -14.0 };
            let place = |axis: DVec3, n: i32| (start(axis) + 1.47 * f64::from(n)) * axis;
            let from = place(one, i) + place(two, j) + start(way) * way;
            for n in 0..2800 {
                let at = |mm: i32| from + 0.001 * f64::from(10 * n + mm) * way;
                let slope = change(at(0), at(10));
                steepest = steepest.max(slope);
                if slope > 0.05 {
                    let jump = (0..10)
                        .map(|k| change(at(k), at(k + 1)))
                        .fold(0.0, f64::max);
                    assert!(
                        jump < 0.02,
                        "{:.2} vers {way} : {jump:.3} m/s en 1 mm",
                        at(0)
                    );
                }
            }
        }
    }
    steepest
}

#[test]
fn gusts_stay_outside_a_closed_room_and_calm_ignores_the_map() {
    let mut gusty = scenario(270.0);
    gusty.gust_mps = 15.0;
    let room = map(&room(), 270.0, CELL_M);
    let with = flown(gusty.clone(), Some(room.clone()));
    let open = flown(gusty.clone(), None);
    assert!(with != open);
    let mut outside = 0.0f64;
    for step in (0..60_000).step_by(100) {
        assert_eq!(with.wind(step, dvec3(1.0, -2.0, 3.0)), DVec3::ZERO);
        outside = outside.max(with.wind(step, dvec3(-9.0, 0.0, 8.0)).length());
    }
    assert!(outside > 8.0, "{outside}");
    let mut calm = gusty;
    (calm.wind_mps, calm.gust_mps, calm.turbulence) = (0.0, 0.0, 0.0);
    let (with, open) = (flown(calm.clone(), Some(room)), flown(calm, None));
    assert!(with == open && !with.has_map());
}

/// Bâtiment et vent tournés de 30° ensemble : les murs coupent les cases de biais, le vent doit
/// rester le même. Seuil de la poche : celui du plan.
#[test]
fn a_turned_building_shelters_the_same() {
    let half = 0.5 * H;
    let mut turned = scene(&[(dvec3(-half, -half, 0.0), dvec3(half, half, H))]);
    let turn = DQuat::from_rotation_z(30f64.to_radians());
    turned.instances[0].rotation_wxyz = [turn.w, turn.x, turn.y, turn.z];
    let map = WindMap::new(&turned, &scenario(240.0), 0.0, CELL_M);
    let map = map.unwrap().expect("un bâtiment");
    let straight = cube(270.0, CELL_M);
    let ahead = turn * DVec3::X;
    let along = |back: f64| {
        map.at(turn * dvec3(half + back, 0.0, 0.1 * H))
            .unwrap()
            .0
            .dot(ahead)
    };
    assert!(along(0.5 * H) < 0.0);
    let end = (10..400)
        .map(|n| 0.1 * f64::from(n))
        .find(|b| along(*b) > 0.0);
    let end = end.unwrap() / H;
    assert!((end - 1.45).abs() < 0.25 * 1.45, "{end} H");
    // Dans l'axe et bien à côté. Les bords du sillage, trop nets, tombent sur d'autres cases.
    for p in [
        dvec3(8.0, 0.0, 5.0),
        dvec3(15.0, 0.0, 5.0),
        dvec3(25.0, 0.0, 5.0),
        dvec3(12.0, 12.0, 5.0),
        dvec3(0.0, 0.0, 15.0),
    ] {
        let (a, b) = (straight.at(p).unwrap().0, map.at(turn * p).unwrap().0);
        assert!(
            (turn * a - b).length() < 0.15,
            "{p} : {a} puis {}",
            turn.inverse() * b
        );
    }
}

#[test]
fn two_close_buildings_shelter_without_adding_up() {
    let half = 0.5 * H;
    let block = |x: f64, y: f64| (dvec3(x - half, y - half, 0.0), dvec3(x + half, y + half, H));
    // Côte à côte, 12 m entre eux : le vent passe dans la rue, et s'inverse derrière chacun.
    let street = map(&[block(0.0, -11.0), block(0.0, 11.0)], 270.0, CELL_M);
    let speed = |m: &WindMap, x: f64, y: f64| m.at(dvec3(x, y, 3.0)).unwrap().0.x;
    assert!(speed(&street, 0.0, 0.0) > 0.7);
    for y in [-11.0, 11.0] {
        assert!(speed(&street, 9.0, y) < 0.0);
    }
    // L'un derrière l'autre, 10 m entre eux : abrités tous deux, sans que les sillages s'ajoutent.
    let row = map(&[block(0.0, 0.0), block(20.0, 0.0)], 270.0, CELL_M);
    let alone = cube(270.0, CELL_M);
    for x in [9.0, 29.0] {
        let there = speed(&row, x, 0.0);
        assert!(
            there < 0.0 && there > speed(&alone, 9.0, 0.0) - 0.15,
            "{x} m : {there}"
        );
    }
}

/// Vent et turbulence devant, au-dessus, à côté et derrière un cube, vent oblique.
#[test]
fn golden_wind_around_a_wall() {
    let map = cube(250.0, CELL_M);
    let got = [
        dvec3(-9.0, 1.0, 2.0),
        dvec3(1.0, -1.0, 13.0),
        dvec3(2.0, 9.0, 4.0),
        dvec3(9.0, 2.0, 3.0),
        dvec3(22.0, 6.0, 5.0),
    ]
    .map(|p| {
        let (wind, gusts) = map.at(p).unwrap();
        [wind.to_array(), gusts.to_array()]
    });
    let written = [
        [
            [
                0.19638110316031443,
                0.2255295436681121,
                -0.011355147565190498,
            ],
            [1.5153831535879165, 1.7279198726210216, 2.3753665696804225],
        ],
        [
            [1.034154770453166, 0.3819296923540023, 0.03037163787514635],
            [1.0, 1.0, 1.0],
        ],
        [
            [
                0.8362986834656337,
                0.27238377948056985,
                0.010591102691146088,
            ],
            [1.0180367869880138, 1.0265914708368227, 1.056537932607522],
        ],
        [
            [
                -0.18592268087394012,
                -0.08137408443784402,
                0.012088015725785205,
            ],
            [2.761056127494607, 3.3427248231845956, 5.000247412376822],
        ],
        [
            [
                0.22793841988886399,
                0.14290260023125134,
                -0.051845923236459056,
            ],
            [1.8968602043172005, 2.2285605357095855, 3.2177819331244315],
        ],
    ];
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1.0);
    let pairs = got.as_flattened().as_flattened().iter();
    assert!(
        pairs
            .zip(written.as_flattened().as_flattened())
            .all(|(a, b)| same(*a, *b)),
        "le vent autour des murs a changé : si c'est voulu, augmenter PHYSICS_VERSION \
         (drone-core/src/lib.rs), puis écrire ici ces valeurs :\n{got:?}"
    );
}

#[test]
fn the_same_map_gives_the_same_wind() {
    assert!(cube(250.0, CELL_M) == cube(250.0, CELL_M));
}

#[test]
fn the_wind_never_jumps_in_the_open() {
    let map = cube(270.0, CELL_M);
    // À plus d'une case des murs, pour 10 m/s de vent, par centimètre.
    for (from, way) in [
        (dvec3(-14.0, 8.5, 4.0), DVec3::X),
        (dvec3(-14.0, 0.0, 13.0), DVec3::X),
        (dvec3(9.0, -14.0, 2.0), DVec3::Y),
    ] {
        let mut before = map.at(from).unwrap().0;
        for n in 1..2800 {
            let here = map.at(from + way * (0.01 * f64::from(n)));
            let Some((here, _)) = here else { break };
            assert!((here - before).length() * 10.0 < 0.05, "{from} + {n} cm");
            before = here;
        }
    }
}

/// Vitesses de Snyder et Lawson (1994), relues sur les figures de Singh, Pardyjak et Brown (AMS
/// 104607) : docs/etudes/2026-12-28-vent-obstacles.md. Distances en hauteurs de cube.
const ASIDE: [f64; 12] = [
    0.0, 0.13, 0.25, 0.38, 0.5, 0.6, 0.75, 0.88, 1.0, 1.25, 1.5, 2.0,
];
const UP: [f64; 13] = [
    0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0, 1.1, 1.2, 1.4, 1.6, 1.8,
];
type Profiles = (f64, [f64; 12], [f64; 13]);
/// Pour mettre au point.
const TUNING: [Profiles; 2] = [
    (
        0.5,
        [
            -0.39, -0.36, -0.21, 0.11, 0.46, 0.69, 0.82, 0.90, 0.94, 0.93, 0.93, 0.99,
        ],
        [
            -0.22, -0.22, -0.20, -0.17, -0.16, -0.12, 0.04, 0.49, 0.64, 0.75, 0.91, 0.98, 0.99,
        ],
    ),
    (
        1.0,
        [
            -0.20, -0.17, 0.02, 0.25, 0.45, 0.57, 0.72, 0.77, 0.79, 0.84, 0.86, 0.94,
        ],
        [
            -0.11, -0.09, -0.07, -0.03, 0.00, 0.05, 0.28, 0.59, 0.72, 0.81, 0.93, 0.97, 0.98,
        ],
    ),
];
/// Gardées pour juger : jamais pour régler.
const JUDGING: [Profiles; 1] = [(
    1.5,
    [
        0.09, 0.12, 0.24, 0.35, 0.50, 0.55, 0.63, 0.70, 0.77, 0.80, 0.88, 0.97,
    ],
    [
        0.06, 0.08, 0.11, 0.15, 0.20, 0.26, 0.43, 0.65, 0.73, 0.80, 0.93, 0.97, 0.99,
    ],
)];

/// Part des points assez proches, puis erreur quadratique du calcul et du vent sans obstacle.
fn compare(profiles: &[Profiles], cell: f64) -> (f64, f64, f64) {
    let map = cube(270.0, cell);
    let free = |z: f64| (z / Z0).ln() / (10.0 / Z0).ln();
    let (mut close, mut count, mut ours, mut none) = (0.0, 0.0, 0.0, 0.0);
    let mut add = |got: f64, open: f64, measured: f64| {
        let gap = (got - measured).abs();
        close += f64::from(gap <= 0.25 * measured.abs() || gap <= 0.08);
        count += 1.0;
        ours += gap * gap;
        none += (open - measured).powi(2);
        println!("  mesuré {measured:5.2}  calculé {got:6.4}");
    };
    for (back, aside, up) in profiles {
        let wind = |y: f64, z: f64| {
            let at = dvec3(0.5 * H + back * H, y * H, z * H);
            // Hors de la grille, le vent est celui sans obstacle.
            map.at(at).map_or(free(z * H), |(wind, _)| wind.x)
        };
        // Comme la source : chaque profil divisé par sa valeur au bord.
        println!("x = {back} H, en travers");
        for (y, measured) in ASIDE.iter().zip(aside) {
            add(wind(*y, 0.1) / wind(2.5, 0.1), 1.0, *measured);
        }
        println!("x = {back} H, en hauteur");
        for (z, measured) in UP.iter().zip(up) {
            add(
                wind(0.0, *z) / wind(0.0, 2.0),
                free(z * H) / free(2.0 * H),
                *measured,
            );
        }
    }
    (close / count, (ours / count).sqrt(), (none / count).sqrt())
}

#[test]
fn the_tuning_profiles_are_followed() {
    for cell in [CELL_M, 1.0] {
        let (close, ours, none) = compare(&TUNING, cell);
        println!(
            "{cell} m : {:.0} % proches, écart {ours:.3} contre {none:.3}",
            100.0 * close
        );
        assert!(close >= 0.5 && ours <= 0.5 * none);
    }
}

/// Jugé une seule fois, le 28/12/2026 : 76 % et 0,156. Depuis, simple garde contre une régression.
#[test]
fn the_held_back_profile_is_predicted() {
    let (close, ours, none) = compare(&JUDGING, CELL_M);
    println!(
        "{:.0} % proches, écart {ours:.3} contre {none:.3}",
        100.0 * close
    );
    assert!(close >= 0.5 && ours <= 0.5 * none);
}

/// Distances au flanc ou au toit d'un bloc de L = 0,25 H, W = H, en hauteurs de bloc ; puis vitesses
/// du cas B de l'AIJ, sur le vent libre au toit : docs/etudes/2026-12-28-vent-obstacles.md.
const OFF: [f64; 6] = [0.25, 0.375, 0.5, 0.75, 1.0, 1.25];
const SIDE: [(f64, [f64; 6]); 3] = [
    (-0.12, [0.81, 0.74, 0.69, 0.66, 0.67, 0.65]),
    (0.0, [0.71, 0.68, 0.66, 0.66, 0.67, 0.67]),
    (0.12, [0.67, 0.72, 0.69, 0.68, 0.67, 0.67]),
];
const ROOF: [(f64, [f64; 4]); 3] = [
    (-0.12, [0.97, 1.03, 1.09, 1.15]),
    (0.0, [1.18, 1.19, 1.20, 1.24]),
    (0.12, [1.08, 1.12, 1.14, 1.17]),
];

/// Garde contre une régression, **pas une preuve** : à cette distance le bloc change peu le vent, et
/// le vent libre seul réussit 29 points sur 30. Plus près que 0,2 H, l'air décolle : le modèle
/// l'ignore. Limites fixées après avoir vu les valeurs.
#[test]
fn a_block_keeps_the_wind_beside_it() {
    let (low, high) = (
        dvec3(-0.125 * H, -0.5 * H, 0.0),
        dvec3(0.125 * H, 0.5 * H, H),
    );
    let e = 0.2;
    let shell = [
        (low, dvec3(high.x, high.y, e)),
        (dvec3(low.x, low.y, H - e), high),
        (low, dvec3(low.x + e, high.y, H)),
        (dvec3(high.x - e, low.y, 0.0), high),
        (low, dvec3(high.x, low.y + e, H)),
        (dvec3(low.x, high.y - e, 0.0), high),
    ];
    let free = |z: f64| (z.max(1.0) / Z0).ln() / (10.0 / Z0).ln();
    for blocks in [&[(low, high)][..], &shell] {
        let map = map(blocks, 270.0, CELL_M);
        let near = |p: DVec3, measured: f64| {
            let wind = map.at(p).map_or(free(p.z), |w| w.0.length()) / free(H);
            assert!((wind - measured).abs() < 0.25 * measured, "{p} : {wind:.2}");
        };
        for (x, all) in SIDE {
            for (off, measured) in OFF.iter().zip(all) {
                near(dvec3(x, 0.5 + off, 0.0625) * H, measured);
            }
        }
        for (x, all) in ROOF {
            for (off, measured) in OFF.iter().zip(all) {
                near(dvec3(x, 0.0, 1.0 + off) * H, measured);
            }
        }
    }
}

/// Forêt de Lee et Black (1993) : 575 troncs par hectare, de 0,20 m, arbres de 16,7 m. Vent de
/// l'ouest ; lisière en x = 0.
const TREE: f64 = 16.7;

fn forest() -> Scene {
    let mut number = numbers();
    let mut trees = Vec::new();
    for _ in 0..2300 {
        let at = dvec3(400.0 * number(), 100.0 * number() - 50.0, 0.0);
        trees.push((at - dvec3(0.1, 0.1, 0.0), at + dvec3(0.1, 0.1, TREE)));
    }
    wooden(&trees)
}

/// Pavés de bois : matériau de rang 16.
fn wooden(blocks: &[(DVec3, DVec3)]) -> Scene {
    let all: Vec<_> = blocks.iter().map(|b| (*b, 16)).collect();
    made_of(&all)
}

/// Pavés, chacun de son matériau.
fn made_of(blocks: &[((DVec3, DVec3), u32)]) -> Scene {
    let shapes: Vec<_> = blocks.iter().map(|b| b.0).collect();
    let mut scene = scene(&shapes);
    scene.materials = (0..=26)
        .map(|id| Material {
            id,
            restitution: 0.3,
            friction: 0.5,
        })
        .collect();
    for (mesh, (_, material)) in scene.meshes.iter_mut().zip(blocks) {
        mesh.triangle_materials.fill(*material);
    }
    scene
}

/// Coupé en deux, le bas en bois et la suite d'une matière d'arbre, un arbre freine comme entier ;
/// son haut est aussi large que le bas, puis plus mince.
#[test]
fn the_top_of_a_tree_goes_on_with_its_trunk() {
    for top_m in [0.25, 0.08] {
        let mut number = numbers();
        let (mut whole, mut cut) = (vec![], vec![]);
        let mut places = vec![];
        for n in 0..300 {
            let at = dvec3(60.0 * number(), 40.0 * number(), 0.0);
            let piece = |half: f64, low: f64, high: f64| {
                let half = dvec3(half, half, 0.0);
                (at - half + low * DVec3::Z, at + half + high * DVec3::Z)
            };
            let (low, high) = (piece(0.25, 0.0, 6.0), piece(top_m, 6.0, 16.0));
            whole.extend([(low, 16), (high, 16)]);
            cut.extend([(low, 16), (high, 21 + n % 6)]);
            places.push(at);
        }
        let (mut whole, mut cut) = (made_of(&whole), made_of(&cut));
        // L'arbre entier est un seul objet.
        for n in 0..places.len() {
            let high = whole.meshes[2 * n + 1].clone();
            let low = &mut whole.meshes[2 * n];
            let first = low.vertices.len() as u32;
            low.vertices.extend(high.vertices);
            let moved = high.triangles.iter().map(|t| t.map(|v| v + first));
            low.triangles.extend(moved);
            low.triangle_materials.extend(high.triangle_materials);
        }
        whole.instances.retain(|i| i.mesh % 2 == 0);
        // Comme dans une carte : le haut et le bas ont le même pied, chacun dans son repère.
        for (n, i) in cut.instances.iter_mut().enumerate() {
            let foot = places[n / 2].as_vec3();
            i.position = [foot.x.into(), foot.y.into(), 0.0];
            for v in &mut cut.meshes[i.mesh as usize].vertices {
                (v[0], v[1]) = (v[0] - foot.x, v[1] - foot.y);
            }
        }
        for from in [270.0, 35.0] {
            let map = |s: &Scene| WindMap::new(s, &scenario(from), 0.0, CELL_M).unwrap();
            let (one, two) = (map(&whole).unwrap(), map(&cut).unwrap());
            for z in [1.0, 5.0, 9.0, 15.0, 20.0] {
                for x in 0..90 {
                    let p = dvec3(f64::from(x), 20.3, z);
                    let near = match (one.at(p), two.at(p)) {
                        (Some(a), Some(b)) => (a.0 - b.0).length() + (a.1 - b.1).length() < 1e-4,
                        (a, b) => a == b,
                    };
                    let (one, two) = (one.at(p), two.at(p));
                    assert!(near, "haut de {top_m} m, {from}° {p} : {one:?} et {two:?}");
                }
            }
        }
    }
}

/// Trop grande avec ses hauts durs, une forêt garde le vent de ses troncs et de ses bâtiments, et le dit.
#[test]
fn a_forest_too_large_with_its_tops_keeps_its_trunks() {
    let house = (dvec3(190.0, 190.0, 0.0), dvec3(202.0, 200.0, 5.0));
    let woods = |side_m: f64, solid: bool| {
        let mut blocks = vec![(house, 2)];
        for n in 0..100 {
            let at = side_m * dvec3(f64::from(n % 10) / 9.0, f64::from(n / 10) / 9.0, 0.0);
            let piece = |low: f64, high: f64| {
                let half = dvec3(0.25, 0.25, 0.0);
                (at - half + low * DVec3::Z, at + half + high * DVec3::Z)
            };
            blocks.push((piece(0.0, 7.0), 16));
            if solid {
                blocks.push((piece(7.0, 22.0), 21));
            }
        }
        let mut made = made_of(&blocks);
        // Le haut et le bas d'un arbre ont le même pied, comme dans une carte.
        for i in made.instances.iter_mut().filter(|_| solid).skip(1) {
            let n = (i.mesh - 1) / 2;
            let foot = [n % 10, n / 10].map(|k| (side_m * f64::from(k) / 9.0) as f32);
            i.position = [foot[0].into(), foot[1].into(), 0.0];
            for v in &mut made.meshes[i.mesh as usize].vertices {
                (v[0], v[1]) = (v[0] - foot[0], v[1] - foot[1]);
            }
        }
        made
    };
    let wind = scenario(225.0);
    let map = |s: &Scene| WindMap::new(s, &wind, 0.0, CELL_M).unwrap().unwrap();
    let large = woods(400.0, true);
    let (kept, trunks) = (map(&large), map(&woods(400.0, false)));
    assert!(kept.is_simplified() && !trunks.is_simplified());
    assert!(WindMap::is_needed(&large, &wind, 0.0, CELL_M));
    for (x, z) in (0..400).flat_map(|x| [1.0, 5.0, 9.0].map(|z| (f64::from(x), z))) {
        let p = dvec3(x, x + 3.0, z);
        let (a, b) = (kept.at(p).unwrap(), trunks.at(p).unwrap());
        let gap = (a.0 - b.0).length() + (a.1 - b.1).length();
        assert!(gap < 1e-4, "{p} : {a:?} et {b:?}");
    }
    // Derrière la maison, le vent est coupé.
    let behind = kept.at(dvec3(205.0, 204.0, 2.0)).unwrap().0;
    assert!(behind.length() < 0.4, "{behind}");
    assert!(!map(&woods(100.0, true)).is_simplified());
}

/// Suite de nombres entre 0 et 1, de qualité suffisante pour semer des arbres.
fn numbers() -> impl FnMut() -> f64 {
    let mut seed = 1u64;
    move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn trunks_slow_the_wind_little_by_little() {
    let map = WindMap::new(&forest(), &scenario(270.0), 0.0, CELL_M);
    let map = map.unwrap().expect("une forêt");
    let free = |z: f64| (z / Z0).ln() / (10.0 / Z0).ln();
    let mean = |x: f64, z: f64| {
        let points = (-10..=10).map(|y| map.at(dvec3(x, f64::from(y), z)).unwrap());
        points.map(|(wind, _)| wind.x).sum::<f64>() / 21.0
    };
    // Lee et Black : à 2 m, 0,40 fois le vent à 23 m, à plus de 9 hauteurs d'arbre de la lisière.
    for x in [160.0, 220.0, 300.0, 380.0] {
        let share = mean(x, 2.0) / free(23.0);
        println!(
            "{x} m : {share:.2} du vent à 23 m ; sans arbre {:.2}",
            free(2.0) / free(23.0)
        );
        assert!((share - 0.40).abs() < 0.10, "{x} m : {share}");
    }
    // Peu freiné à la lisière, libre au-dessus, et revenu loin derrière.
    let (edge, deep) = (mean(5.0, 8.0), mean(300.0, 8.0));
    println!(
        "à 8 m : lisière {edge:.2}, au fond {deep:.2}, libre {:.2}",
        free(8.0)
    );
    assert!(edge > 0.9 * free(8.0) && deep < 0.6 * free(8.0));
    assert!(mean(300.0, 25.0) > 0.95 * free(25.0));
    let behind = [410.0, 450.0, 500.0, 640.0].map(|x| mean(x, 8.0) / free(8.0));
    println!("derrière : {behind:.2?}");
    assert!(behind.is_sorted() && behind[3] > 0.93);
    // Écart type vertical : 0,30 fois le vent local. En terrain ouvert, 1,25 fois le frottement.
    let (wind, swirl) = map.at(dvec3(300.0, 0.0, 2.0)).unwrap();
    let vertical = swirl.z * 1.25 * 0.4 / (10.0 / Z0).ln() / wind.x;
    assert!((vertical - 0.30).abs() < 0.05, "{vertical}");
}

#[test]
fn the_forest_slows_the_wind_from_every_side() {
    let scene = forest();
    // Provenance du vent, point près de la lisière d'où il vient, point du côté opposé.
    for (from, first, last) in [
        (90.0, (390.0, 0.0), (10.0, 0.0)),
        (180.0, (200.0, -45.0), (200.0, 45.0)),
        (0.0, (200.0, 45.0), (200.0, -45.0)),
        (225.0, (200.0, -45.0), (200.0, 45.0)),
        // De biais : près du bout ouest, l'air vient de traverser moins d'arbres.
        (210.0, (12.0, 45.0), (200.0, 45.0)),
    ] {
        let map = WindMap::new(&scene, &scenario(from), 0.0, CELL_M);
        let map = map.unwrap().unwrap();
        let speed = |(x, y): (f64, f64)| {
            let points = (-10..=10).map(|n| map.at(dvec3(x + f64::from(n), y, 8.0)).unwrap());
            points.map(|(wind, _)| wind.length()).sum::<f64>() / 21.0
        };
        let (first, last) = (speed(first), speed(last));
        assert!(first > last + 0.15, "{from}° : {first} puis {last}");
        // Aucun saut entre les arbres, pour 10 m/s de vent, par centimètre.
        let along = |n: i32| {
            map.at(dvec3(150.0 + 0.01 * f64::from(n), 3.0, 8.0))
                .unwrap()
                .0
        };
        for n in 0..5000 {
            assert!(
                (along(n + 1) - along(n)).length() * 10.0 < 0.05,
                "{from}° + {n} cm"
            );
        }
    }
}
