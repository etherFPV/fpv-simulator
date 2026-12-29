//! Appui, glissement et cas limites dans un décor de triangles et de câbles.
mod common;
use common::*;
use drone_core::*;
use drone_params::DroneParams;
use dscol::Scene;
use glam::{DQuat, DVec3, dvec3};

fn load(scene: &Scene) -> World {
    World::from_scene(scene).unwrap()
}
fn run(s: &mut State, p: &DroneParams, i: &Inputs, world: &World, seconds: f64) {
    for _ in 0..(seconds / SUBSTEP_S).round() as usize {
        step(s, p, i, world, SUBSTEP_S);
    }
}
fn floor(n: u32, step: f64) -> Scene {
    let mut scene = scene();
    // Décalé pour que le drone soit à cheval sur plusieurs triangles.
    let offset = dvec3(0.031, 0.017, 0.0);
    place(
        &mut scene,
        sheet(n, step, |_, _| 0.0),
        7,
        offset,
        DQuat::IDENTITY,
    );
    scene
}

/// Posé 10 s, vérifie qu'il n'a pas bougé.
fn stays(scene: &Scene, up: DVec3) {
    let p = params();
    let world = load(scene);
    let tilt = DQuat::from_rotation_arc(DVec3::Z, up);
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
    s.position = tilt * s.position;
    s.attitude = tilt * DQuat::from_rotation_z(0.7);
    let start = s;
    run(&mut s, &p, &vacuum(), &world, 10.0);
    let moved = (s.position - start.position).length();
    assert!(moved < 2e-4, "déplacé de {moved} m");
    assert!(s.attitude.angle_between(start.attitude) < 1e-3);
    assert!(lowest(&s, &p, up) > -2e-4, "{}", lowest(&s, &p, up));
    let weight = s.attitude * s.specific_force;
    assert!((weight - DVec3::Z * G).length() < 0.05, "{weight}");
}

#[test]
fn a_landed_drone_stays_put_on_triangles() {
    stays(&floor(1, 4.0), DVec3::Z);
    stays(&floor(40, 0.05), DVec3::Z);
}

#[test]
fn a_landed_drone_stays_put_on_a_15_degree_slope() {
    let tilt = DQuat::from_rotation_y(15f64.to_radians());
    let mut scene = floor(20, 0.1);
    scene.instances[0].rotation_wxyz = [tilt.w, tilt.x, tilt.y, tilt.z];
    scene.instances[0].position = [0.0; 3];
    stays(&scene, tilt * DVec3::Z);
}

#[test]
fn a_drone_balances_on_a_narrow_beam_and_on_two_cables() {
    let mut beam = scene();
    let half = dvec3(0.03, 1.0, 0.05);
    place(&mut beam, block(half), 1, DVec3::Z * -0.05, DQuat::IDENTITY);
    let mut cables = scene();
    for x in [-0.06, 0.05] {
        let (a, b) = (dvec3(x, -1.0, -0.005), dvec3(x, 1.0, -0.005));
        cable(&mut cables, a, b, 0.005, 1);
    }
    let p = params();
    for scene in [beam, cables] {
        let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
        let start = s.position;
        run(&mut s, &p, &vacuum(), &load(&scene), 3.0);
        assert!((s.position - start).length() < 5e-4, "{}", s.position);
        assert!(s.attitude.angle_between(DQuat::IDENTITY) < 1e-2);
    }
}

#[test]
fn a_dropped_drone_comes_to_rest_without_sinking() {
    let p = params();
    let world = load(&floor(60, 0.1));
    for tilt in [DVec3::ZERO, dvec3(0.5, 0.3, 0.0), dvec3(3.0, 0.2, 0.0)] {
        let mut s = State::new(&p, dvec3(0.0, 0.0, 1.2), DQuat::from_scaled_axis(tilt));
        let mut deepest = 0.0f64;
        for _ in 0..20_000 {
            step(&mut s, &p, &vacuum(), &world, SUBSTEP_S);
            deepest = deepest.min(lowest(&s, &p, DVec3::Z));
        }
        assert!(deepest > -2e-3, "enfoncé de {deepest}");
        assert!(lowest(&s, &p, DVec3::Z) > -1.6e-3);
        assert!(s.velocity.length() < 1e-3, "{}", s.velocity);
        assert!(s.omega_body(&p).length() < 1e-2);
    }
}

/// Glisse à plat et compare au sol plan, où aucun accrochage n'est possible.
fn slides_like_on_a_plane(scene: &Scene, speed: f64, seconds: f64) {
    let p = params();
    let world = load(scene);
    let mut s = State::on_ground(&p, dvec3(-4.0, 0.0, 0.0), 0.3);
    s.velocity = dvec3(speed, 0.1 * speed, 0.0);
    let mut reference = s;
    let mut worst = 0.0f64;
    for k in 0..(seconds / SUBSTEP_S) as usize {
        step(&mut s, &p, &vacuum(), &world, SUBSTEP_S);
        step(&mut reference, &p, &vacuum(), &World::flat(0.0), SUBSTEP_S);
        worst = worst.max((s.velocity - reference.velocity).length());
        assert!(
            worst < 0.02 * speed,
            "pas {k} : {} et {}",
            s.velocity,
            reference.velocity
        );
        assert!(s.velocity.z.abs() < 0.02, "pas {k} : {}", s.velocity);
    }
    assert!((s.position - reference.position).length() < 0.02);
}

#[test]
fn sliding_on_triangles_does_not_catch_on_edges() {
    slides_like_on_a_plane(&floor(200, 0.05), 5.0, 1.0);
    slides_like_on_a_plane(&floor(100, 0.1), 30.0, 0.25);
}

#[test]
fn sliding_across_separate_tiles_does_not_catch_either() {
    let mut tiles = scene();
    tiles.meshes.push(sheet(1, 0.25, |_, _| 0.0));
    for i in 0..40 {
        for j in 0..12 {
            tiles.instances.push(dscol::Instance {
                mesh: 0,
                object_id: i * 100 + j,
                position: [i as f64 * 0.25 - 5.0, j as f64 * 0.25 - 1.5, 0.0],
                rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: 1.0,
            });
        }
    }
    slides_like_on_a_plane(&tiles, 5.0, 1.0);
}

#[test]
fn a_drone_born_inside_the_scenery_gets_out() {
    let p = params();
    let mut room = floor(1, 6.0);
    let half = dvec3(0.005, 2.0, 2.0);
    place(
        &mut room,
        block(half),
        2,
        dvec3(0.5, 0.0, 1.9),
        DQuat::IDENTITY,
    );
    cable(
        &mut room,
        dvec3(-1.0, -1.0, 1.0),
        dvec3(-1.0, 1.0, 1.0),
        0.005,
        3,
    );
    let world = load(&room);
    let mut dice = Dice(5);
    for k in 0..150 {
        let around = [
            dvec3(0.5, 0.0, 1.0),
            dvec3(0.45, 0.2, 0.0),
            dvec3(-1.0, 0.0, 1.0),
        ];
        let at = around[k % 3] + dice.vector() * dvec3(0.08, 0.2, 0.02);
        let mut s = State::new(&p, at, DQuat::from_scaled_axis(dice.vector()));
        let mut e = f64::INFINITY;
        for n in 0..6_000 {
            step(&mut s, &p, &vacuum(), &world, SUBSTEP_S);
            assert!(s.is_finite(), "cas {k}");
            let now = energy(&s, &p);
            // Le premier pas sort le drone du décor ; ensuite, rien ne s'ajoute.
            assert!(
                now < e + 1e-3 * e.abs() + 2e-3,
                "cas {k}, pas {n} : {e} puis {now}"
            );
            e = now;
        }
        assert!(
            (s.position - at).length() < 3.0,
            "cas {k} éjecté : {}",
            s.position
        );
        assert!(lowest(&s, &p, DVec3::Z) > -2e-3, "cas {k}");
        // Entièrement d'un seul côté du mur.
        let sides = contact_points(&p).map(|r| (s.position + s.attitude * r).x - 0.5);
        let (low, high) = sides.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        assert!(low > 2e-3 || high < -2e-3, "cas {k} : de {low} à {high}");
    }
}

#[test]
fn full_throttle_into_a_corner_never_gets_through() {
    let p = params();
    let mut corner = floor(1, 4.0);
    let half = dvec3(0.005, 2.0, 2.0);
    place(
        &mut corner,
        block(half),
        2,
        dvec3(1.0, 0.0, 1.9),
        DQuat::IDENTITY,
    );
    let quarter = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    place(&mut corner, block(half), 3, dvec3(0.0, 1.0, 1.9), quarter);
    let world = load(&corner);
    let mut push = vacuum();
    push.env = Environment::default();
    for k in 0..6 {
        push.motor_cmd = [1.0, 0.9, 1.0, 0.8 + 0.03 * f64::from(k)];
        let tilt = DQuat::from_rotation_arc(DVec3::Z, dvec3(1.0, 1.0, 0.1).normalize());
        let mut s = State::new(&p, dvec3(0.5, 0.5, 0.5), tilt);
        for n in 0..8_000 {
            step(&mut s, &p, &push, &world, SUBSTEP_S);
            let c = s.position;
            assert!(s.is_finite());
            let inside =
                c.x < 0.995 && c.y < 0.995 && c.z > 0.0 || c.z > 3.8 || c.min_element() < -1.9;
            assert!(inside, "cas {k}, pas {n} : {c}");
            if !(c.z < 3.5 && c.min_element() > -1.5) {
                break; // sorti par le haut ou par les côtés ouverts
            }
        }
    }
}

#[test]
fn impacts_name_the_object_and_use_its_material() {
    let p = params();
    let bounce = |restitution: f64, friction: f64| {
        let mut scene = floor(4, 1.0);
        scene.materials[0].restitution = restitution;
        scene.materials[0].friction = friction;
        let world = load(&scene);
        let mut s = State::on_ground(&p, DVec3::Z * 0.05, 0.0);
        s.velocity = dvec3(1.0, 0.0, -1.0);
        let impact = (0..1000)
            .find_map(|_| step(&mut s, &p, &vacuum(), &world, SUBSTEP_S).impact)
            .expect("aucun choc");
        assert_eq!(impact.object_id, 7);
        assert!((impact.speed - 1.4).abs() < 0.05, "{impact:?}");
        assert!((impact.normal - DVec3::Z).length() < 1e-9);
        assert!(impact.point.z.abs() < 2e-3, "{impact:?}");
        (s.velocity.z / impact.speed, s.velocity.x)
    };
    let (up, forward) = bounce(0.6, 0.0);
    assert!((up - 0.6).abs() < 0.05 && forward == 1.0, "{up} {forward}");
    let (up, forward) = bounce(0.0, 0.3);
    assert!(
        up.abs() < 0.05 && (forward - 0.58).abs() < 0.05,
        "{up} {forward}"
    );
}

#[test]
fn far_from_everything_the_scene_changes_nothing() {
    let p = params();
    let world = load(&floor(4, 1.0));
    let mut a = State::new(&p, dvec3(0.0, 0.0, 5.0), DQuat::from_rotation_x(0.4));
    a.set_omega_body(&p, dvec3(3.0, 2.0, 1.0));
    let mut b = a;
    run(&mut a, &p, &vacuum(), &world, 0.5);
    run(&mut b, &p, &vacuum(), &World::empty(), 0.5);
    assert_eq!(a, b);
}

#[test]
fn a_restored_state_replays_bit_for_bit() {
    let p = params();
    let mut scene = floor(60, 0.1);
    cable(
        &mut scene,
        dvec3(-1.0, 0.0, 0.3),
        dvec3(1.0, 0.1, 0.3),
        0.01,
        3,
    );
    let mut s = State::new(&p, dvec3(0.0, 0.0, 0.6), DQuat::from_rotation_x(0.4));
    s.velocity = dvec3(2.0, 1.0, -3.0);
    let world = load(&scene);
    run(&mut s, &p, &vacuum(), &world, 0.2);
    let mut again = s;
    run(&mut s, &p, &vacuum(), &world, 1.0);
    // Un autre décor préparé de la même façon, après d'autres calculs.
    run(&mut again, &p, &vacuum(), &load(&scene), 1.0);
    assert_eq!(s, again);
}

#[test]
fn odd_scenes_are_refused_or_harmless() {
    let mut bad = floor(1, 1.0);
    bad.materials[0].friction = f64::NAN;
    assert!(matches!(World::from_scene(&bad), Err(WorldError::Scene(_))));
    let mut far = floor(1, 1.0);
    far.instances[0].position[0] = 1e6;
    assert!(matches!(
        World::from_scene(&far),
        Err(WorldError::TooFar(_))
    ));

    // Triangles plats, en double, sommets inutiles, décor vide.
    let p = params();
    let mut odd = scene();
    let v = [DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0, DVec3::ZERO];
    let mut triangles = vec![[0, 0, 0], [0, 1, 1], [0, 3, 1]];
    place(
        &mut odd,
        mesh(v.into(), triangles.clone()),
        1,
        DVec3::ZERO,
        DQuat::IDENTITY,
    );
    triangles.extend([[0, 1, 2]; 50]);
    let doubled = mesh(v.into(), triangles);
    place(
        &mut odd,
        doubled,
        2,
        dvec3(-1.0, -1.0, 0.0),
        DQuat::IDENTITY,
    );
    cable(&mut odd, DVec3::Z * -1.0, DVec3::Z * -1.0, 0.1, 3);
    let mut s = State::new(&p, dvec3(0.0, 0.0, 0.2), DQuat::from_rotation_x(0.2));
    run(&mut s, &p, &vacuum(), &load(&odd), 1.0);
    assert!(s.is_finite() && lowest(&s, &p, DVec3::Z) > -2e-3);
    run(&mut s, &p, &vacuum(), &load(&scene()), 0.1);
    assert!(s.position.z < 0.0);
}

/// Repoussé d'un bloc dans l'autre, le drone bouge plusieurs fois dans le même pas. Le noyau
/// vérifie alors lui-même (`debug_assert`) qu'il ne reprend aucune distance d'une pose passée.
#[test]
fn a_drone_born_in_a_heap_of_blocks_forgets_old_distances() {
    let p = params();
    let mut dice = Dice(11);
    for k in 0..40 {
        let mut heap = scene();
        for id in 0..12 {
            let turn = DQuat::from_scaled_axis(dice.vector() * 3.0);
            let half = DVec3::splat(0.04);
            place(&mut heap, block(half), id, dice.vector() * 0.15, turn);
        }
        let world = load(&heap);
        let turn = DQuat::from_scaled_axis(dice.vector());
        let mut s = State::new(&p, dice.vector() * 0.05, turn);
        run(&mut s, &p, &vacuum(), &world, 0.01);
        assert!(s.is_finite(), "cas {k}");
    }
}

/// Vol au hasard dans une pièce fermée faite de simples nappes, avec câbles et poteau.
#[test]
fn a_wild_flight_never_leaves_a_closed_room() {
    wild_flights(4, 5.0);
}

#[test]
#[ignore = "long : 5 min de vol simulé"]
fn a_long_wild_flight_never_leaves_a_closed_room() {
    wild_flights(10, 30.0);
}

fn wild_flights(count: u64, seconds: f64) {
    let p = params();
    let mut room = scene();
    for turn in [
        DQuat::IDENTITY,
        DQuat::from_rotation_x(std::f64::consts::PI),
        DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
        DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2),
        DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
        DQuat::from_rotation_y(-std::f64::consts::FRAC_PI_2),
    ] {
        let wall = sheet(8, 0.25, |_, _| -1.0);
        place(&mut room, wall, 1, DVec3::ZERO, turn);
    }
    cable(
        &mut room,
        dvec3(-1.0, 0.3, 0.2),
        dvec3(1.0, -0.2, 0.4),
        0.005,
        2,
    );
    cable(
        &mut room,
        dvec3(0.5, 0.6, -1.0),
        dvec3(0.5, 0.6, 1.0),
        0.03,
        3,
    );
    place(
        &mut room,
        block(dvec3(0.1, 0.3, 0.2)),
        4,
        dvec3(-0.6, -0.5, -0.8),
        DQuat::IDENTITY,
    );
    let world = load(&room);
    for flight in 0..count {
        let mut dice = Dice(100 + flight);
        let mut s = State::new(&p, dvec3(0.0, -0.4, -0.4), DQuat::IDENTITY);
        let mut i = vacuum();
        i.env = Environment::default();
        for n in 0..(seconds / SUBSTEP_S) as usize {
            if n % 800 == 0 {
                i.motor_cmd = [0; 4].map(|_| 0.7 * dice.unit());
            }
            step(&mut s, &p, &i, &world, SUBSTEP_S);
            let furthest = contact_points(&p)
                .map(|r| (s.position + s.attitude * r).abs().max_element())
                .fold(0.0, f64::max);
            assert!(
                furthest < 1.0035,
                "vol {flight}, pas {n} : {furthest}, {s:?}"
            );
        }
    }
}

/// Le frottement ne retient pas un drone que rien ne pousse contre le mur.
#[test]
fn a_drone_thrown_at_a_wall_falls_down() {
    let p = params();
    let mut scene = scene();
    let half = dvec3(0.15, 6.0, 20.0);
    place(&mut scene, block(half), 1, DVec3::X * 0.15, DQuat::IDENTITY);
    let world = load(&scene);
    let mut random = Dice(11);
    for shot in 0..200 {
        let turn = DQuat::from_scaled_axis(random.direction() * 3.0 * random.unit());
        let mut s = State::new(&p, dvec3(-0.4, 0.0, 0.0), turn);
        s.velocity = dvec3(1.0 + 4.0 * random.unit(), 0.0, 0.0);
        run(&mut s, &p, &vacuum(), &world, 1.5);
        assert!(s.position.z < -5.0, "tir {shot} : resté à {}", s.position);
    }
}

/// Sol, bloc tourné et agrandi, câble : distances calculées à la main.
#[test]
fn a_ray_stops_at_the_first_obstacle() {
    let mut scene = floor(20, 1.0);
    let turned = DQuat::from_rotation_z(45f64.to_radians());
    place(
        &mut scene,
        block(DVec3::splat(0.5)),
        1,
        dvec3(5.0, 0.0, 2.0),
        turned,
    );
    scene.instances[1].scale = 2.0;
    cable(
        &mut scene,
        dvec3(2.0, -1.0, 4.0),
        dvec3(2.0, 1.0, 4.0),
        0.1,
        2,
    );
    let world = load(&scene);
    let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-6, "{a:?} et {b}");
    let from = DVec3::Z * 2.0;
    near(world.ray(from, dvec3(9.0, 0.0, 2.0)), 5.0 - 2f64.sqrt());
    assert_eq!(world.ray(from, dvec3(3.5, 0.0, 2.0)), None);
    near(world.ray(from, dvec3(0.0, 0.0, -9.0)), 2.0);
    let above = dvec3(0.0, 0.0, 4.0);
    near(world.ray(above, above + DVec3::X * 6.0), 1.9);
    assert_eq!(world.ray(from, from), None);
    // Un trait qui passe entre deux obstacles.
    assert_eq!(world.ray(dvec3(0.0, 0.0, 3.3), dvec3(9.0, 0.0, 3.3)), None);

    let flat = World::flat(1.0);
    near(flat.ray(from, dvec3(3.0, 0.0, -2.0)), 1.25);
    assert_eq!(flat.ray(from, dvec3(3.0, 0.0, 1.5)), None);
    assert_eq!(flat.ray(from, from + DVec3::X), None);
    assert_eq!(World::empty().ray(from, DVec3::ZERO), None);
}

#[test]
fn a_clear_place_touches_neither_ground_nor_cable() {
    let mut scene = floor(20, 1.0);
    cable(
        &mut scene,
        dvec3(2.0, -1.0, 4.0),
        dvec3(2.0, 1.0, 4.0),
        0.1,
        2,
    );
    let world = load(&scene);
    for (at, radius, clear) in [
        (dvec3(0.0, 0.0, 1.1), 1.0, true),
        (dvec3(0.0, 0.0, 0.9), 1.0, false),
        (dvec3(3.0, 0.0, 4.0), 0.85, true),
        (dvec3(3.0, 0.0, 4.0), 0.95, false),
    ] {
        assert_eq!(world.is_clear(at, radius), clear, "{at} {radius}");
    }
    assert!(World::flat(1.0).is_clear(DVec3::Z * 2.1, 1.0));
    assert!(!World::flat(1.0).is_clear(DVec3::Z * 1.9, 1.0));
}

/// Le drone file vers la personne : il s'arrête sur les jambes, le buste et la tête, et un bras le
/// dévie ; juste au-dessus et juste à côté, il passe.
#[test]
fn a_person_stops_the_drone() {
    let p = params();
    let feet = dvec3(3.0, 1.0, 0.0);
    let empty = load(&floor(20, 1.0));
    let world = empty.with_person(feet);
    // Distance franchie après elle et objet touché, lancé vers l'est à cette hauteur.
    let fly = |world: &World, y: f64, z: f64| {
        let mut s = State::new(&p, dvec3(1.0, feet.y + y, z), DQuat::IDENTITY);
        s.velocity = DVec3::X * 15.0;
        let mut hit = None;
        for _ in 0..1_000 {
            hit = hit.or(step(&mut s, &p, &vacuum(), world, SUBSTEP_S).impact);
        }
        (s.position.x - feet.x, hit.map(|i| i.object_id))
    };
    for (y, z) in [(0.0, 0.5), (0.0, 1.2), (0.245, 1.2), (0.0, 1.65)] {
        let (past, hit) = fly(&world, y, z);
        let stopped = past < 0.0 || y != 0.0 && past < 0.5;
        assert!(
            stopped && hit == Some(PERSON_ID),
            "{y}, {z} : {past}, {hit:?}"
        );
        assert!(fly(&empty, y, z).0 > 1.0);
    }
    for (y, z) in [(0.0, 2.1), (0.7, 1.2)] {
        assert!(fly(&world, y, z).0 > 1.0, "{y}, {z}");
    }
    // Elle compte partout où le décor compte, et le décor d'origine n'a pas changé.
    let above = feet + DVec3::Z * 3.0;
    assert!((world.ray(above, feet).unwrap() - 1.25).abs() < 1e-9);
    assert!((empty.ray(above, feet - DVec3::Z).unwrap() - 3.0).abs() < 1e-6);
}
