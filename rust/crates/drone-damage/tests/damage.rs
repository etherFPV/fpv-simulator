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
        all.extend(d.finish_step(p, &[0.0; 4]).changes.into_iter().flatten());
    }
    for _ in 0..quiet {
        all.extend(d.finish_step(p, &[0.0; 4]).changes.into_iter().flatten());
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
    whole.finish_step(&p, &[0.0; 4]);
    for t in &touches {
        cut.absorb(&p, t);
        cut.finish_step(&p, &[0.0; 4]);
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

fn realistic(p: &DroneParams) -> Damage {
    Damage::new(p, Level::Realistic, 1)
}

/// Réglage réaliste : aucun plancher. Trois pales parties, ni poussée ni couple, et il ne
/// reste que le moteur pour toucher le décor.
#[test]
fn a_lost_propeller_pushes_nothing_at_the_realistic_level() {
    let p = params();
    let mut worn = p.clone();
    let mut d = realistic(&p);
    for (gone, left) in [(1, 2.0 / 3.0), (2, 1.0 / 3.0), (3, 0.0)] {
        d.set_blade(2, gone - 1, 1.0);
        d.apply(&p, &mut worn);
        let (w, new) = (&worn.rotors[2].prop, &p.rotors[2].prop);
        for (w, new) in [
            (w.kf, new.kf),
            (w.kq, new.kq),
            (w.lambda, new.lambda),
            (w.kh, new.kh),
            (w.km, new.km),
        ] {
            assert!((w / new - left).abs() < 1e-12, "{gone} pales : {}", w / new);
        }
        let disc = if gone == 3 { 0.028 } else { new.diameter_m };
        assert_eq!(w.diameter_m, disc);
    }
    assert_eq!(worn.rotors[0], p.rotors[0]);
    d.renew(&p, Level::Realistic);
    d.apply(&p, &mut worn);
    assert_eq!(worn, p);
    assert_eq!(*d.faults(), Faults::default());
}

/// Tableau de la conception : force du balourd à 1 063 rad/s selon le bout manquant.
#[test]
fn unbalance_follows_the_missing_tip_and_equal_cuts_cancel() {
    let p = params();
    let mut worn = p.clone();
    let force = |cuts: [f64; 3]| {
        let mut d = realistic(&p);
        for (blade, x) in cuts.into_iter().enumerate() {
            d.set_blade(1, blade, x);
        }
        d.apply(&p, &mut p.clone());
        d.faults().rotors[1].unbalance.length() * 1063.0 * 1063.0
    };
    for (missing, newtons) in [(0.08, 5.5), (0.15, 10.0), (1.0, 36.0)] {
        let f = force([0.0, missing, 0.0]);
        assert!((f / newtons - 1.0).abs() < 0.01, "{missing} : {f} N");
    }
    assert!(force([0.15; 3]) < 1e-9);
    assert!(force([1.0, 1.0, 0.0]) > 30.0);
    // Le côté lourd est à l'opposé du bout parti, et la portance du côté des pales entières.
    let mut d = realistic(&p);
    d.set_blade(1, 0, 1.0);
    d.apply(&p, &mut worn);
    let f = d.faults().rotors[1];
    assert!(f.unbalance.x < 0.0 && f.unbalance.y.abs() < 1e-12);
    assert!(f.thrust_offset.x < -0.01 && f.thrust_offset.x > -0.0635);
    assert_eq!(d.faults().rotors[0], RotorFault::default());
}

/// Les réglages désactivé et simplifié ne créent aucun défaut de rotor.
#[test]
fn only_the_realistic_level_makes_rotor_faults() {
    let p = params();
    for level in [Level::Off, Level::Simplified] {
        let mut d = Damage::new(&p, level, 1);
        d.set_blade(0, 0, 1.0);
        let mut worn = p.clone();
        d.apply(&p, &mut worn);
        assert_eq!(*d.faults(), Faults::default());
        assert_eq!(worn.rotors[0].prop.diameter_m, p.rotors[0].prop.diameter_m);
    }
}

/// Mur à plat, hélices arrêtées : tableau de la conception, section 6.
#[test]
fn a_wall_breaks_more_and_more_of_the_drone() {
    let p = params();
    let after = |speed: f64| {
        let mut d = realistic(&p);
        let touches = shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * speed);
        let changes = play(&mut d, &p, &touches, 0);
        // Jamais deux fois la même hausse : la somme des hausses donne l'état.
        for part in [Part::Motor, Part::Arm, Part::Frame, Part::Strap] {
            let rise: f64 = changes
                .iter()
                .filter(|c| {
                    c.part == part
                        && c.rotor
                            == if part == Part::Frame || part == Part::Strap {
                                0
                            } else {
                                1
                            }
                })
                .map(|c| c.after - c.before)
                .sum();
            assert!(
                (rise - d.part(part, 1)).abs() < 1e-9,
                "{part:?} à {speed} m/s"
            );
        }
        d
    };
    let parts = [
        Part::Blade,
        Part::Motor,
        Part::Arm,
        Part::Frame,
        Part::Cells,
        Part::Strap,
    ];
    let state = |d: &Damage| parts.map(|part| d.part(part, 1));
    // 1 m/s : rien. 5 m/s : les pales seulement.
    assert_eq!(state(&after(1.0)), [0.0; 6]);
    let d = after(5.0);
    assert!(
        d.blades(1).iter().any(|x| *x > 0.5) && state(&d)[1..] == [0.0; 5],
        "{:?}",
        state(&d)
    );
    // 10 m/s : une pale perdue par hélice avant ; moteurs et bras abîmés, pas cassés.
    let d = after(10.0);
    let s = state(&d);
    assert!(d.blades(1).contains(&1.0) && d.blades(3).contains(&1.0));
    assert!(
        (0.05..0.95).contains(&s[1]) && (0.05..0.95).contains(&s[2]),
        "{s:?}"
    );
    assert!(s[3] < 0.1 && s[5] < 1.0, "{s:?}");
    assert_eq!((d.part(Part::Motor, 0), d.part(Part::Arm, 2)), (0.0, 0.0));
    // 20 m/s : moteurs et bras avant cassés, châssis très abîmé, batterie éjectée.
    let d = after(20.0);
    let s = state(&d);
    assert_eq!((s[1], s[2], s[5]), (1.0, 1.0, 1.0), "{s:?}");
    assert!(s[3] > 0.5, "{s:?}");
    let total = |d: &Damage| -> f64 { (0..4).map(|r| state_sum(d, r)).sum() };
    assert!(total(&after(5.0)) < total(&after(10.0)) && total(&after(10.0)) < total(&after(20.0)));
}

fn state_sum(d: &Damage, rotor: usize) -> f64 {
    [
        Part::Blade,
        Part::Motor,
        Part::Arm,
        Part::Frame,
        Part::Cells,
        Part::Strap,
    ]
    .iter()
    .map(|part| d.part(*part, rotor))
    .sum()
}

/// Chaque casse change la bonne grandeur, dans le bon sens.
#[test]
fn each_broken_part_has_its_own_effect() {
    let p = params();
    let mut worn = p.clone();
    let mut d = realistic(&p);
    play(
        &mut d,
        &p,
        &shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 10.0),
        0,
    );
    d.apply(&p, &mut worn);
    // Moteur avant droit abîmé : il consomme plus à vide ; bras fendu : le moteur penche vers
    // l'arrière, d'où vient le choc. Rien à l'arrière.
    let (hurt, f) = (&worn.rotors[1], d.faults().rotors[1]);
    assert!(
        hurt.motor.i0_a > p.rotors[1].motor.i0_a && hurt.motor.i0_a < 4.0 * p.rotors[1].motor.i0_a
    );
    assert!(
        f.lean.x < 0.0 && f.lean.length() < 3.01f64.to_radians(),
        "{f:?}"
    );
    assert!(!f.seized && !f.cut);
    assert_eq!(worn.rotors[0].motor, p.rotors[0].motor);
    assert_eq!(worn.body, p.body);

    let mut d = realistic(&p);
    play(
        &mut d,
        &p,
        &shock(&p, &wall(), DQuat::IDENTITY, DVec3::X * 20.0),
        0,
    );
    d.apply(&p, &mut worn);
    // Moteurs avant bloqués, bras rompus : plus de poussée. Batterie partie : tout est coupé,
    // le drone pèse 210 g de moins et son centre de gravité descend.
    assert!(d.faults().rotors[1].seized && d.faults().rotors.iter().all(|f| f.cut));
    assert_eq!((worn.rotors[1].prop.kf, worn.rotors[3].prop.kf), (0.0, 0.0));
    assert!(worn.rotors[0].prop.kf > 0.0);
    assert!((worn.body.mass_kg - 0.49).abs() < 1e-12);
    let lower = 0.012 * 0.21 / 0.49;
    assert!((worn.rotors[0].pos_m[2] - lower).abs() < 1e-12);
    assert!((worn.boxes[0].pos_m[2] - lower).abs() < 1e-12);
    for k in 0..3 {
        let (now, before) = (worn.body.inertia_kg_m2[k][k], p.body.inertia_kg_m2[k][k]);
        assert!(now < before && now > 0.5 * before);
    }
}
