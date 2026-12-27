use drone_core::*;
use drone_damage::*;
use drone_params::{DroneParams, ZoneKind};
use dscol::{Capsule, Instance, Material, Mesh, Scene};
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::{FRAC_PI_2, PI};

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
}

/// Vrai choc : le drone, sans gravité ni air, heurte `world` à la vitesse `v`.
fn shock(p: &DroneParams, world: &World, turn: DQuat, v: DVec3) -> Vec<Touches> {
    let mut s = State::new(p, DVec3::ZERO, turn);
    s.velocity = v;
    let input = Inputs {
        motor_cmd: [0.0; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment {
            gravity: 0.0,
            rho: 0.0,
            ..Environment::default()
        },
    };
    let mut all: Vec<Touches> = vec![];
    for _ in 0..8_000 {
        let mut t = Touches::default();
        step_touching(&mut s, p, &input, world, SUBSTEP_S, &mut t);
        if !all.is_empty() || !t.as_slice().is_empty() {
            all.push(t);
        }
        if all.len() == 40 {
            return all;
        }
    }
    panic!("aucun contact");
}

/// Mur plat à 20 cm devant.
fn wall() -> World {
    let mesh = Mesh {
        vertices: vec![
            [0.2, -9.0, -9.0],
            [0.2, 9.0, -9.0],
            [0.2, 9.0, 9.0],
            [0.2, -9.0, 9.0],
        ],
        triangles: vec![[0, 2, 1], [0, 3, 2]],
        triangle_materials: vec![0; 2],
    };
    scene(|s| {
        s.meshes.push(mesh);
        s.instances.push(Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        });
    })
}

fn scene(fill: impl FnOnce(&mut Scene)) -> World {
    let mut scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        ..Scene::default()
    };
    fill(&mut scene);
    World::from_scene(&scene).unwrap()
}

/// Un pas de 1 ms par groupe de quatre sous-pas, puis `quiet` pas sans rien.
fn play(d: &mut Damage, p: &DroneParams, touches: &[Touches], quiet: usize) -> Vec<Change> {
    let mut all = vec![];
    for group in touches.chunks(4) {
        group.iter().for_each(|t| d.absorb(p, t));
        all.extend(d.finish_step(p).into_iter().flatten());
    }
    for _ in 0..quiet {
        all.extend(d.finish_step(p).into_iter().flatten());
    }
    all
}

fn total(d: &Damage) -> f64 {
    (0..4).flat_map(|r| d.blades(r)).sum()
}

/// Vitesses du document : rien à 1 m/s, un peu à 3, beaucoup à 5, pales perdues à 10.
#[test]
fn a_wall_hurts_the_front_propellers_more_and_more() {
    let p = params();
    let mut last = 0.0;
    for (speed, low, high) in [
        (1.0, 0.0, 0.0),
        (3.0, 0.0, 0.4),
        (5.0, 0.5, 1.0),
        (10.0, 1.0, 1.0),
    ] {
        let mut d = Damage::new(&p, Level::Simplified, 1);
        play(
            &mut d,
            &p,
            &shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * speed),
            0,
        );
        for front in [1, 3] {
            let x = d.blades(front)[0];
            assert!((low..=high).contains(&x), "{speed} m/s : {x}");
        }
        assert_eq!((d.blades(0)[0], d.blades(2)[0]), (0.0, 0.0));
        assert!(total(&d) >= last);
        last = total(&d);
    }
}

#[test]
fn shocks_add_up_but_brushes_do_not() {
    let p = params();
    let hard = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 4.0);
    let mut d = Damage::new(&p, Level::Simplified, 1);
    play(&mut d, &p, &hard, 30);
    let once = d.blades(1)[0];
    play(&mut d, &p, &hard, 30);
    assert!(once > 0.1 && (d.blades(1)[0] - (2.0 * once).min(1.0)).abs() < 1e-9);

    let soft = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 1.0);
    let mut d = Damage::new(&p, Level::Simplified, 1);
    for _ in 0..1_000 {
        assert!(play(&mut d, &p, &soft, 30).is_empty());
    }
    // Les mêmes, sans pause : un seul long choc.
    for _ in 0..20 {
        play(&mut d, &p, &soft, 0);
    }
    assert!(total(&d) > 0.0);
}

/// Le découpage d'un choc dans le temps ne change pas le dégât.
#[test]
fn a_shock_cut_in_pieces_counts_once() {
    let p = params();
    let touches = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 4.0);
    let (mut whole, mut cut) = (
        Damage::new(&p, Level::Simplified, 1),
        Damage::new(&p, Level::Simplified, 1),
    );
    touches.iter().for_each(|t| whole.absorb(&p, t));
    whole.finish_step(&p);
    for t in &touches {
        cut.absorb(&p, t);
        cut.finish_step(&p);
    }
    assert!((total(&whole) - total(&cut)).abs() < 1e-9 && total(&cut) > 0.0);
}

#[test]
fn thrust_never_falls_below_the_floor() {
    let p = params();
    let mut worn = p.clone();
    let mut d = Damage::new(&p, Level::Simplified, 1);
    let hard = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 20.0);
    for n in 1..=100 {
        play(&mut d, &p, &hard, 30);
        d.apply(&p, &mut worn);
        let (w, new) = (&worn.rotors[1].prop, &p.rotors[1].prop);
        let left = w.kf / new.kf;
        for (w, new) in [
            (w.kq, new.kq),
            (w.lambda, new.lambda),
            (w.kh, new.kh),
            (w.km, new.km),
        ] {
            assert!((w / new - left).abs() < 1e-9);
        }
        let expected = [2.0 / 3.0, 0.45][usize::from(n > 1)];
        assert!((left - expected).abs() < 1e-9, "après {n} chocs : {left}");
    }
    assert_eq!(worn.rotors[0], p.rotors[0]);
    d.renew(&p, Level::Simplified);
    d.apply(&p, &mut worn);
    assert_eq!(worn, p);
}

/// Autre vie ou autre graine : autre solidité, de 15 % au plus. Sinon, la même.
#[test]
fn strength_depends_on_seed_and_life_only() {
    let p = params();
    let touches = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 4.0);
    let wear = |seed, lives| {
        let mut d = Damage::new(&p, Level::Simplified, seed);
        (0..lives).for_each(|_| d.renew(&p, Level::Simplified));
        play(&mut d, &p, &touches, 0);
        d.blades(1)[0]
    };
    assert_eq!(wear(1, 0), wear(1, 0));
    let all: Vec<f64> = (0..50).map(|k| wear(k, k % 3)).collect();
    let (low, high) = all
        .iter()
        .fold((1.0f64, 0.0f64), |(l, h), x| (l.min(*x), h.max(*x)));
    assert!(
        high - low > 0.1 && low > 0.1 && high < 0.9,
        "{low} à {high}"
    );
}

#[test]
fn off_and_undescribed_drones_never_wear() {
    let p = params();
    let mut bare = p.clone();
    bare.damage = None;
    let hard = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 20.0);
    for (p, level) in [(&p, Level::Off), (&bare, Level::Simplified)] {
        let mut d = Damage::new(p, level, 1);
        assert!(!d.is_on() && play(&mut d, p, &hard, 0).is_empty());
        let mut same = p.clone();
        d.apply(p, &mut same);
        assert_eq!(&same, p);
    }
}

/// Boîte seule : les hélices, plus larges, toucheraient avant elle.
#[test]
fn shocks_find_the_right_zone() {
    let mut p = params();
    for r in &mut p.rotors {
        r.prop.diameter_m = 0.02;
        r.pos_m = r.pos_m.map(|x| x * 0.2);
    }
    let first = |world: &World, turn: DQuat, v: DVec3| {
        let all = shock(&p, world, turn, v);
        place(&p, &all[0].as_slice()[0])
    };
    let ahead = DVec3::X * 3.0;
    let turned = DQuat::from_rotation_z;
    let zone = Place::Zone;
    assert_eq!(
        first(&wall(), DQuat::IDENTITY, ahead),
        zone(ZoneKind::Camera)
    );
    let back = first(&wall(), turned(PI), ahead);
    assert!(matches!(
        back,
        Place::Zone(ZoneKind::VideoAntenna | ZoneKind::RadioAntenna)
    ));
    assert_eq!(first(&wall(), turned(FRAC_PI_2), ahead), Place::Frame);
    // Sur le dos, puis à plat.
    let down = DVec3::NEG_Z * 3.0;
    let floor = World::flat(-0.3);
    assert_eq!(
        first(&floor, DQuat::from_rotation_x(PI), down),
        zone(ZoneKind::Battery)
    );
    assert_eq!(first(&floor, DQuat::IDENTITY, down), Place::Frame);
    // Câble vertical, dans l'axe puis au coin de la boîte.
    let cable = |y: f64| {
        scene(|s| {
            s.capsules.push(Capsule {
                ends: [[0.2, y, -5.0], [0.2, y, 5.0]],
                radius: 0.005,
                material: 0,
                object_id: 2,
            });
        })
    };
    assert_eq!(
        first(&cable(0.0), DQuat::IDENTITY, ahead),
        zone(ZoneKind::Camera)
    );
    let corner = dvec3(3.0, 3.0, 0.0);
    assert_eq!(first(&cable(0.24), DQuat::IDENTITY, corner), Place::Frame);
}
