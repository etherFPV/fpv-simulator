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

/// Touche sur l'hélice `rotor`, du côté `side` du moyeu, avec `energy` joules d'approche.
fn touch(
    p: &DroneParams,
    rotor: usize,
    side: DVec3,
    normal: DVec3,
    energy: f64,
    speed: f64,
) -> Touches {
    let r = &p.rotors[rotor];
    let mut t = Touches::default();
    t.add(Touch {
        part: p.boxes.len() + rotor,
        point: DVec3::from_array(r.pos_m) + side * (0.5 * r.prop.diameter_m),
        normal,
        speed,
        impulse: 1.0,
        energy,
        object_id: 1,
    });
    t
}

/// Une pale partie emporte son inertie : `m·R²/3` pour une pale entière, le reste pour un bout.
/// Il reste toujours la cloche et le moyeu.
#[test]
fn a_lost_blade_takes_its_inertia_away() {
    let p = params();
    let sheet = p.damage.as_ref().unwrap();
    let (new, radius) = (p.rotors[2].j_kg_m2, 0.5 * p.rotors[2].prop.diameter_m);
    let blade = sheet.blade_mass_kg * radius * radius / 3.0;
    let mut worn = p.clone();
    let mut d = realistic(&p);
    d.set_blade(2, 0, 0.08);
    d.apply(&p, &mut worn);
    let tip = blade * (1.0 - 0.92f64.powi(3));
    assert!((worn.rotors[2].j_kg_m2 - (new - tip)).abs() < 1e-12 * new);
    for gone in 1..=3 {
        d.set_blade(2, gone - 1, 1.0);
        d.apply(&p, &mut worn);
        let left = worn.rotors[2].j_kg_m2;
        assert!(
            (left - (new - gone as f64 * blade)).abs() < 1e-12 * new,
            "{gone} : {left}"
        );
        assert!(left > 0.1 * new);
    }
    assert_eq!(worn.rotors[0].j_kg_m2, new);
    // Une fiche dont les pales pèseraient plus que le rotor : il reste un dixième.
    let mut heavy = p.clone();
    heavy.damage.as_mut().unwrap().blade_mass_kg = 0.01;
    let mut d = realistic(&heavy);
    (0..3).for_each(|k| d.set_blade(1, k, 1.0));
    d.apply(&heavy, &mut worn);
    assert_eq!(worn.rotors[1].j_kg_m2, 0.1 * new);
    // Simplifié : rien ne change.
    let mut d = Damage::new(&p, Level::Simplified, 1);
    d.set_blade(2, 0, 1.0);
    d.apply(&p, &mut worn);
    assert_eq!(worn.rotors[2].j_kg_m2, new);
}

/// Conception, section 4 : l'énergie s'ajoute pendant 20 ms pour chaque pièce. Une autre pale
/// touchée entre-temps n'efface pas le choc de la première.
#[test]
fn each_blade_keeps_its_own_shock() {
    let p = params();
    let share = p.damage.as_ref().unwrap().blade_share;
    let mut d = realistic(&p);
    // Hélice arrêtée, obstacle du côté +x du moyeu : la pale 0 y est quand l'angle est nul.
    let hit = |d: &mut Damage, angle: f64| {
        d.faults_mut().phase[0] = angle;
        d.absorb(&p, &touch(&p, 0, DVec3::X, DVec3::NEG_X, 0.2 / share, 2.0));
        d.finish_step(&p, &[0.0; 4]).changes[0]
    };
    assert_eq!(hit(&mut d, 0.0), None);
    // La pale 1 passe devant l'obstacle, puis de nouveau la pale 0.
    assert_eq!(hit(&mut d, -2.0 * PI / 3.0), None);
    let again = hit(&mut d, 0.0).expect("0,4 J en 3 ms sur la pale 0");
    assert_eq!((again.blade, again.before), (0, 0.0));
    assert!((again.energy - 0.4).abs() < 1e-9, "{}", again.energy);
    assert_eq!(d.blades(0)[1], 0.0);
    // Après 20 ms sans rien, c'est un nouveau choc.
    (0..20).for_each(|_| assert!(!d.finish_step(&p, &[0.0; 4]).any()));
    let state = d.blades(0)[0];
    assert_eq!(hit(&mut d, 0.0), None);
    assert_eq!(d.blades(0)[0], state);
}

/// Une hélice qui tourne présente une pale toutes les 2 ms. Si la pale touchée casse sans
/// arrêter le drone, l'obstacle continue vers le moyeu et rencontre les suivantes. Hélice
/// arrêtée : une seule pale est devant l'obstacle.
#[test]
fn a_turning_propeller_meets_the_obstacle_blade_after_blade() {
    let p = params();
    let after = |energy: f64, speed: f64, omega: f64| {
        let mut d = realistic(&p);
        d.absorb(&p, &touch(&p, 1, DVec3::X, DVec3::NEG_X, energy, speed));
        let mut pulled = vec![];
        for _ in 0..40 {
            let out = d.finish_step(&p, &[omega; 4]);
            pulled.push(out.strikes[1].energy);
            assert_eq!(out.strikes[0].energy, 0.0);
        }
        let lost = d.blades(1).iter().filter(|x| **x >= 1.0).count();
        (lost, pulled, d)
    };
    // 10 m/s, 14 J sur cette hélice. Le moyeu est atteint en 5,7 ms : la deuxième pale arrive
    // après 3 ms (deux pales restantes, 1 063 rad/s), la troisième arriverait 6 ms plus tard.
    let (lost, pulled, d) = after(14.0, 10.0, 1063.0);
    assert_eq!(lost, 2, "{:?}", d.blades(1));
    let hits: Vec<usize> = (0..40).filter(|k| pulled[*k] > 0.0).collect();
    assert_eq!(hits, [0, 3]);
    // Le rotor ne donne jamais plus que son énergie du moment.
    assert!(pulled[0] <= 0.5 * p.rotors[1].j_kg_m2 * 1063.0 * 1063.0);
    // Même énergie à 5 m/s : 11,4 ms, les trois pales ont le temps de passer.
    let (lost, pulled, _) = after(14.0, 5.0, 1063.0);
    assert_eq!(lost, 3);
    assert_eq!(
        (0..40).filter(|k| pulled[*k] > 0.0).collect::<Vec<_>>(),
        [0, 3, 9]
    );
    // Même choc, hélice arrêtée : une pale, comme avant.
    assert_eq!(after(14.0, 10.0, 0.0).0, 1);
    // 2 m/s : la pale touchée est ébréchée, elle arrête l'obstacle. Rien ensuite.
    let (lost, pulled, d) = after(0.6, 2.0, 1063.0);
    assert_eq!(lost, 0);
    assert!(pulled[1..].iter().all(|e| *e == 0.0));
    assert_eq!(d.blades(1).iter().filter(|x| **x > 0.0).count(), 1);
    // L'énergie d'approche n'est comptée qu'une fois : pales, puis moteur, bras et châssis.
    let energy = |omega: f64| {
        let d = after(14.0, 10.0, omega).2;
        (d.part(Part::Motor, 1), d.part(Part::Arm, 1))
    };
    let (turning, stopped) = (energy(1063.0), energy(0.0));
    assert!(
        turning.0 <= stopped.0 && turning.1 <= stopped.1,
        "{turning:?} {stopped:?}"
    );
}

/// Choc par-dessous : le bras fendu plie vers le haut, le moteur penche vers le centre du
/// drone. Par-dessus : vers l'extérieur.
#[test]
fn a_vertical_shock_tilts_a_cracked_arm() {
    let p = params();
    for (normal, inward) in [(DVec3::Z, 1.0), (DVec3::NEG_Z, -1.0)] {
        let mut d = realistic(&p);
        d.absorb(&p, &touch(&p, 1, DVec3::ZERO, normal, 20.0, 8.0));
        d.finish_step(&p, &[0.0; 4]);
        let mut worn = p.clone();
        d.apply(&p, &mut worn);
        assert!((0.1..1.0).contains(&d.part(Part::Arm, 1)));
        let lean = d.faults().rotors[1].lean;
        let out = DVec3::from_array(p.rotors[1].pos_m).truncate().normalize();
        assert!(
            lean.length() > 1e-3 && (lean.normalize().dot(out) + inward).abs() < 1e-9,
            "{lean:?}"
        );
    }
}

/// Panne imposée, pour un essai ou une leçon : même effet qu'une pièce cassée par un choc.
#[test]
fn a_part_broken_on_purpose_acts_like_a_broken_one() {
    let p = params();
    let mut worn = p.clone();
    let mut d = Damage::new(&p, Level::Realistic, 1);
    assert_eq!(d.set_part(&p, Part::Motor, 2, 1.0), None);
    assert_eq!(d.set_part(&p, Part::Arm, 1, 1.0), None);
    d.apply(&p, &mut worn);
    assert!(d.faults().rotors[2].seized && !d.faults().rotors[0].seized);
    assert_eq!((d.thrust_left(1), d.thrust_left(0)), (0.0, 1.0));
    // La batterie part : le centre de gravité se déplace, une seule fois.
    let shift = d.set_part(&p, Part::Strap, 0, 1.0);
    assert!(shift.is_some_and(|s| s.length() > 1e-3));
    assert_eq!(d.set_part(&p, Part::Strap, 0, 1.0), None);
    d.apply(&p, &mut worn);
    assert!(d.faults().rotors.iter().all(|r| r.cut));
    assert!(worn.body.mass_kg < p.body.mass_kg - 0.2);
    // Une pale se règle par `set_blade` ; dégâts désactivés, rien ne change.
    assert_eq!(d.set_part(&p, Part::Blade, 0, 1.0), None);
    assert_eq!(d.blades(0), [0.0; 3]);
    let mut off = Damage::new(&p, Level::Off, 1);
    off.set_part(&p, Part::Frame, 0, 1.0);
    assert_eq!(off.part(Part::Frame, 0), 0.0);
}

/// Non structurel : le drone, diminué, peut repartir tel quel.
#[test]
fn a_worn_drone_may_leave_as_it_is() {
    let p = params();
    let mut d = realistic(&p);
    assert_eq!(d.verdict(), Verdict::Fit);
    d.set_blade(0, 1, 0.4);
    d.set_blade(2, 0, 1.0);
    for (part, level) in [
        (Part::Motor, 0.6),
        (Part::Arm, 0.9),
        (Part::Frame, 0.5),
        (Part::Cells, 0.7),
        (Part::Strap, 0.8),
    ] {
        d.set_part(&p, part, 1, level);
    }
    assert_eq!(d.verdict(), Verdict::Fit);
}

/// Hélice sans aucune pale, batterie éjectée : cela se répare sur le terrain.
#[test]
fn a_bare_propeller_or_a_lost_battery_needs_a_field_repair() {
    let p = params();
    let mut d = realistic(&p);
    (0..3).for_each(|blade| d.set_blade(3, blade, 1.0));
    assert_eq!(d.verdict(), Verdict::Field);
    let mut d = realistic(&p);
    d.set_part(&p, Part::Strap, 0, 1.0);
    assert_eq!(d.verdict(), Verdict::Field);
    // Réglage simplifié : une hélice « perdue » pousse encore, on peut repartir.
    let mut d = Damage::new(&p, Level::Simplified, 1);
    (0..3).for_each(|blade| d.set_blade(3, blade, 1.0));
    assert_eq!(d.verdict(), Verdict::Fit);
}

/// Structurel : bras rompu, moteur bloqué, châssis cassé, batterie détruite.
#[test]
fn a_broken_structure_grounds_the_drone() {
    let p = params();
    for part in [Part::Arm, Part::Motor, Part::Frame, Part::Cells] {
        let mut d = realistic(&p);
        d.set_part(&p, part, 2, 0.99);
        assert_eq!(d.verdict(), Verdict::Fit, "{part:?}");
        d.set_part(&p, part, 2, 1.0);
        assert_eq!(d.verdict(), Verdict::Grounded, "{part:?}");
        // Changer les hélices n'y fait rien.
        d.mend(&p);
        assert_eq!(d.verdict(), Verdict::Grounded, "{part:?}");
    }
}

/// Réparation de terrain : hélices changées, batterie remise ; le reste demeure.
#[test]
fn a_field_repair_changes_the_propellers_and_puts_the_battery_back() {
    let p = params();
    let mut worn = p.clone();
    let mut d = realistic(&p);
    (0..3).for_each(|blade| d.set_blade(3, blade, 1.0));
    d.set_blade(1, 2, 0.3);
    d.set_part(&p, Part::Arm, 0, 0.5);
    d.set_part(&p, Part::Motor, 1, 0.4);
    d.set_part(&p, Part::Cells, 0, 0.6);
    d.set_part(&p, Part::Strap, 0, 1.0);
    d.apply(&p, &mut worn);
    assert!(worn.body.mass_kg < p.body.mass_kg && d.faults().rotors[0].cut);
    d.mend(&p);
    d.apply(&p, &mut worn);
    assert_eq!(d.verdict(), Verdict::Fit);
    assert!((0..4).all(|r| d.blades(r) == [0.0; 3]));
    assert_eq!(d.part(Part::Strap, 0), 0.0);
    assert_eq!(worn.body.mass_kg, p.body.mass_kg);
    assert!(!d.faults().rotors[0].cut && d.thrust_left(3) == 1.0);
    // Ce qui ne se change pas sur le terrain.
    assert_eq!(d.part(Part::Arm, 0), 0.5);
    assert_eq!(d.part(Part::Motor, 1), 0.4);
    assert_eq!(d.part(Part::Cells, 0), 0.6);
    assert!(worn.rotors[1].motor.i0_a > p.rotors[1].motor.i0_a);
    assert!(worn.battery.r0_ohm > p.battery.r0_ohm);
}

/// Une batterie détruite ne se remet pas : la sangle neuve n'y change rien.
#[test]
fn a_destroyed_battery_is_not_put_back() {
    let p = params();
    let mut d = realistic(&p);
    d.set_part(&p, Part::Cells, 0, 1.0);
    d.set_part(&p, Part::Strap, 0, 1.0);
    d.mend(&p);
    assert_eq!(d.part(Part::Strap, 0), 1.0);
    assert_eq!(d.verdict(), Verdict::Grounded);
}
