//! Règles de la boucle (section 6), sans Betaflight ni horloge.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{
    ARM_CHANNEL, DamageRefused, Level, MAX_LASER, Phase, Pose, Sim, SimConfig, TickInput,
    TickOutput,
};
use glam::{DQuat, DVec3, dvec3};

fn config() -> SimConfig {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: dvec3(3.0, 4.0, 0.0),
            yaw: 0.5,
        },
        seed: 42,
        damage: Level::Off,
    }
}
fn sticks(armed: bool) -> [u16; 16] {
    let mut c = [1000; 16];
    c[..4].copy_from_slice(&[1500, 1500, 1000, 1500]);
    c[ARM_CHANNEL] = if armed { 2000 } else { 1000 };
    c
}
fn input(cmd: Option<f32>, armed: bool) -> TickInput {
    TickInput {
        motors: cmd.map(|c| [c; 4]),
        rc: Some(sticks(armed)),
        estimated_tilt: None,
    }
}
fn run(sim: &mut Sim, i: &TickInput, n: usize) -> TickOutput {
    (0..n).map(|_| sim.advance(i)).last().unwrap()
}
/// Drone en l'air, incliné, moteurs en marche.
fn airborne() -> Sim {
    let mut sim = Sim::new(config());
    run(&mut sim, &input(Some(0.0), false), 10);
    run(&mut sim, &input(Some(0.6), true), 400);
    assert!(sim.state().position.z > 0.5);
    sim
}

#[test]
fn waits_for_the_first_answer_with_the_clock_running() {
    let mut sim = Sim::new(config());
    let a = run(&mut sim, &input(None, false), 1);
    let b = run(&mut sim, &input(None, false), 500);
    assert_eq!(sim.phase(), Phase::Starting);
    assert!((b.fdm.time_s - a.fdm.time_s - 0.5).abs() < 1e-9);
    assert_eq!(b.fdm.specific_force[2].round(), 10.0);
    sim.advance(&input(Some(0.0), false));
    assert_eq!(sim.phase(), Phase::Flying);
}

#[test]
fn holds_the_command_20_ms_then_freezes_and_recovers() {
    let mut sim = airborne();
    let silent = input(None, true);
    run(&mut sim, &silent, 20);
    assert_eq!(sim.phase(), Phase::Flying);
    assert!(sim.state().omega[0] > 1000.0, "commande non gardée");
    let before = run(&mut sim, &silent, 1).fdm;
    assert_eq!(sim.phase(), Phase::Frozen);
    let held = *sim.state();
    let after = run(&mut sim, &silent, 1000).fdm;
    assert_eq!(*sim.state(), held);
    // L'horloge avance encore un peu : sinon Betaflight réveillé ne répondrait jamais.
    let moved = after.time_s - before.time_s;
    assert!((0.005..0.02).contains(&moved), "{moved}");
    sim.advance(&input(Some(0.5), true));
    assert_eq!(sim.phase(), Phase::Flying);
    assert_ne!(*sim.state(), held);
}

#[test]
fn pause_keeps_everything_still_but_the_packets_flow() {
    let mut sim = airborne();
    let before = sim.advance(&input(Some(0.5), true)).fdm;
    let held = *sim.state();
    sim.set_paused(true);
    // Moteurs et manches bougent pendant la pause : ignorés.
    let mut moved = input(Some(1.0), true);
    moved.rc.as_mut().unwrap()[2] = 2000;
    let out = run(&mut sim, &moved, 10_000);
    assert_eq!(sim.phase(), Phase::Paused);
    assert_eq!(*sim.state(), held);
    let elapsed = out.fdm.time_s - before.time_s;
    assert!((0.9e-5..1.1e-5).contains(&elapsed), "{elapsed}");
    let sent = [sim.advance(&moved).rc, sim.advance(&moved).rc];
    assert_eq!(sent.iter().flatten().next().unwrap()[2], 1000);
    sim.set_paused(false);
    sim.advance(&input(Some(0.5), true));
    assert_eq!(sim.phase(), Phase::Flying);
}

#[test]
fn sticks_go_out_at_500_hz_and_stop_without_radio() {
    let mut sim = airborne();
    let sent =
        |sim: &mut Sim, i: &TickInput| (0..100).filter(|_| sim.advance(i).rc.is_some()).count();
    assert_eq!(sent(&mut sim, &input(Some(0.3), true)), 50);
    let mut lost = input(Some(0.3), true);
    lost.rc = None;
    assert_eq!(sent(&mut sim, &lost), 0);
}

#[test]
fn respawn_rotates_the_gyro_then_waits_for_the_pilot() {
    let mut sim = airborne();
    let tilted = DQuat::from_scaled_axis(dvec3(2.5, 0.8, -0.4));
    let mut state: State = *sim.state();
    state.attitude = tilted;
    sim.set_state(state);
    sim.advance(&input(Some(0.4), true)); // cette attitude est montrée à Betaflight
    let tilted = sim.state().attitude;
    sim.reset();
    let mut shown = tilted;
    for k in 0..200 {
        let out = sim.advance(&input(Some(0.4), true));
        // Le gyro intégré suit exactement l'attitude montrée.
        let turn = DVec3::from_array(out.fdm.gyro) * 1e-3;
        shown = (shown * DQuat::from_scaled_axis(turn)).normalize();
        let [w, x, y, z] = out.fdm.attitude_wxyz;
        assert!(
            shown.angle_between(DQuat::from_xyzw(x, y, z, w)) < 1e-3,
            "{k}"
        );
        assert!(out.rc.is_none_or(|c| c[ARM_CHANNEL] == 1000));
        assert_eq!(sim.phase(), Phase::Respawning);
    }
    assert!(shown.angle_between(DQuat::from_rotation_z(0.5)) < 1e-3);
    assert_eq!(sim.state().omega, [0.0; 4]);
    assert!((sim.state().position.truncate() - dvec3(3.0, 4.0, 0.0).truncate()).length() < 1e-9);

    // Betaflight se croit encore penché, puis à plat.
    let mut i = input(Some(0.0), true);
    i.estimated_tilt = Some(0.3);
    run(&mut sim, &i, 300);
    assert_eq!(sim.phase(), Phase::Respawning);
    i.estimated_tilt = Some(0.02);
    sim.advance(&i);
    assert_eq!(sim.phase(), Phase::Flying);

    // Interrupteur resté en haut : toujours désarmé, jusqu'au passage en bas.
    let arm = |sim: &mut Sim, up| {
        let i = input(Some(0.0), up);
        let sent = [sim.advance(&i).rc, sim.advance(&i).rc];
        sent.iter().flatten().next().unwrap()[ARM_CHANNEL]
    };
    assert_eq!(arm(&mut sim, true), 1000);
    assert_eq!(arm(&mut sim, false), 1000);
    assert_eq!(arm(&mut sim, true), 2000);
}

#[test]
fn respawn_works_during_a_pause_twice_and_without_attitude() {
    let mut sim = airborne();
    sim.set_paused(true);
    run(&mut sim, &input(None, true), 5);
    sim.reset();
    run(&mut sim, &input(Some(0.0), true), 100);
    sim.reset();
    run(&mut sim, &input(Some(0.0), true), 199);
    assert_eq!(sim.phase(), Phase::Respawning);
    // Aucune estimation reçue : on n'attend pas plus de deux secondes.
    run(&mut sim, &input(Some(0.0), true), 2_002);
    assert_eq!(sim.phase(), Phase::Flying);
}

#[test]
fn environment_changes_only_when_disarmed() {
    let mars = Environment {
        gravity: 3.72,
        rho: 0.017,
        ..Environment::default()
    };
    assert!(
        airborne()
            .set_environment(mars.clone(), DVec3::ZERO)
            .is_err()
    );
    let mut sim = Sim::new(config());
    run(&mut sim, &input(Some(0.0), false), 100);
    sim.set_environment(mars, DVec3::ZERO).unwrap();
    let out = run(&mut sim, &input(Some(0.0), false), 100);
    // Corrigé : Betaflight voit toujours 1 g au repos.
    assert!((out.fdm.specific_force[2] - 9.80665).abs() < 0.3);
}

#[test]
fn same_inputs_give_the_same_flight() {
    let fly = || {
        let mut sim = airborne();
        sim.reset();
        run(&mut sim, &input(Some(0.0), false), 2_500);
        let out = run(&mut sim, &input(Some(0.7), true), 700);
        (*sim.state(), out)
    };
    assert_eq!(fly(), fly());
}

#[test]
fn a_switch_lowered_during_the_respawn_counts() {
    let mut sim = airborne();
    sim.reset();
    let mut i = input(Some(0.0), true);
    run(&mut sim, &i, 100);
    i.rc = Some(sticks(false));
    i.estimated_tilt = Some(0.0);
    while sim.phase() == Phase::Respawning {
        sim.advance(&i);
    }
    let up = input(Some(0.0), true);
    let sent = [sim.advance(&up).rc, sim.advance(&up).rc];
    assert_eq!(sent.iter().flatten().next().unwrap()[ARM_CHANNEL], 2000);
}

#[test]
fn an_impossible_environment_is_refused() {
    let mut sim = Sim::new(config());
    let earth = Environment::default;
    for env in [
        Environment {
            gravity: f64::NAN,
            ..earth()
        },
        Environment {
            rho: -1.0,
            ..earth()
        },
        Environment {
            sound_speed: 0.0,
            ..earth()
        },
        Environment {
            rho: 1e3,
            ..earth()
        },
        Environment {
            gravity: 1e3,
            ..earth()
        },
    ] {
        assert!(sim.set_environment(env, DVec3::ZERO).is_err());
    }
    assert!(sim.set_environment(earth(), DVec3::Y * 1e3).is_err());
    assert!(
        sim.set_environment(earth(), DVec3::X * f64::INFINITY)
            .is_err()
    );
    assert!(sim.set_environment(earth(), DVec3::X).is_ok());
    // Mars, Titan, Lune, avec le vent le plus fort de la météo.
    for (gravity, rho) in [(3.71, 0.016), (1.35, 5.4), (1.62, 0.0)] {
        let world = Environment {
            gravity,
            rho,
            ..earth()
        };
        assert!(sim.set_environment(world, DVec3::X * 25.0).is_ok());
    }
}

/// Calcul qui déborde : rien d'illisible ne sort, et le drone repart du départ.
#[test]
fn an_impossible_state_brings_the_drone_home() {
    let spoils: [fn(&mut State); 4] = [
        |s| s.velocity.x = f64::NAN,
        |s| s.angular_momentum.y = 1e300,
        |s| s.battery.soc = f64::NAN,
        |s| s.omega[2] = f64::INFINITY,
    ];
    for (k, spoil) in spoils.into_iter().enumerate() {
        let mut flying = airborne();
        assert!(!flying.advance(&input(Some(0.5), true)).unstable);
        // Avant la première réponse de Betaflight aussi.
        for (mut sim, phase) in [
            (flying, Phase::Respawning),
            (Sim::new(config()), Phase::Starting),
        ] {
            let mut s = *sim.state();
            spoil(&mut s);
            sim.set_state(s);
            let out = sim.advance(&input(None, true));
            assert!(out.unstable, "cas {k}");
            assert_eq!(sim.phase(), phase);
            let mut ready = input(Some(0.0), false);
            ready.estimated_tilt = Some(0.0);
            for _ in 0..1_000 {
                let out = sim.advance(&ready);
                assert!(!out.unstable && out.fdm.is_finite(), "cas {k}");
            }
            assert!(out.fdm.is_finite() && sim.state().is_finite(), "cas {k}");
            run(&mut sim, &input(Some(0.6), true), 400);
            assert!(sim.state().position.z > 0.5, "cas {k}");
        }
    }
}

/// Un silence commencé avant le point de reprise continue de compter après.
#[test]
fn a_checkpoint_keeps_the_age_of_the_last_command() {
    let mut sim = airborne();
    let silent = input(None, true);
    run(&mut sim, &silent, 15);
    let mut restored = Sim::new(config());
    restored.restore(&sim.checkpoint());
    run(&mut restored, &silent, 5);
    assert_eq!(restored.phase(), Phase::Flying);
    restored.advance(&silent);
    assert_eq!(restored.phase(), Phase::Frozen);
}

/// Tombe sur le côté, à 10 m/s, moteurs arrêtés : deux hélices touchent.
fn crash(sim: &mut Sim) {
    fall(sim, 10.0);
}
fn fall(sim: &mut Sim, speed: f64) {
    let mut s = State::new(
        sim.params(),
        dvec3(0.0, 0.0, 1.0),
        DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
    );
    s.velocity = DVec3::NEG_Z * speed;
    sim.set_state(s);
    run(sim, &input(Some(0.0), false), 400);
}
/// Montée gagnée en 100 ms, gaz fixes, depuis un même état.
fn climb(sim: &mut Sim) -> f64 {
    let mut s = State::new(sim.params(), DVec3::Z * 50.0, DQuat::IDENTITY);
    s.omega = [1500.0; 4];
    sim.set_state(s);
    run(sim, &input(Some(0.4), true), 100);
    let v = sim.state().velocity.z;
    run(sim, &input(Some(0.0), false), 1);
    v
}
fn fragile(level: Level) -> Sim {
    let mut c = config();
    c.damage = level;
    Sim::new(c)
}

#[test]
fn a_crash_costs_thrust_until_the_next_respawn() {
    let mut sim = fragile(Level::Simplified);
    let whole = climb(&mut sim);
    crash(&mut sim);
    let left: Vec<f64> = (0..4).map(|r| sim.damage().thrust_left(r)).collect();
    assert_eq!(left.iter().filter(|x| **x < 0.9).count(), 2, "{left:?}");
    assert!(climb(&mut sim) < whole - 0.1);
    sim.reset();
    assert!((0..4).all(|r| sim.damage().thrust_left(r) == 1.0));
    run(&mut sim, &input(Some(0.0), false), 3_000); // fin de la réapparition
    assert_eq!(climb(&mut sim), whole);
}

/// Éteint, le module ne change rien, que le drone soit décrit ou non.
#[test]
fn without_damage_a_crash_changes_nothing() {
    let mut sim = fragile(Level::Off);
    let mut bare = config();
    bare.params.damage = None;
    let mut bare = Sim::new(bare);
    for s in [&mut sim, &mut bare] {
        crash(s);
        climb(s);
        assert!((0..4).all(|r| s.damage().thrust_left(r) == 1.0));
    }
    assert!(sim.checkpoint() == bare.checkpoint());
}

/// Reprise à n'importe quel pas d'un choc : la suite est la même.
#[test]
fn a_shock_survives_a_checkpoint() {
    let mut sim = fragile(Level::Simplified);
    let quiet = input(Some(0.0), false);
    let mut s = State::new(sim.params(), DVec3::Z * 0.2, DQuat::from_rotation_x(1.4));
    s.velocity = DVec3::NEG_Z * 6.0;
    sim.set_state(s);
    let mut points = vec![];
    for _ in 0..60 {
        points.push(sim.checkpoint());
        run(&mut sim, &quiet, 1);
    }
    assert!((0..4).any(|r| sim.damage().thrust_left(r) < 1.0));
    let end = sim.checkpoint();
    for (k, point) in points.iter().enumerate() {
        let mut again = fragile(Level::Off);
        again.restore(point);
        run(&mut again, &quiet, 60 - k);
        assert!(again.checkpoint() == end, "reprise au pas {k}");
    }
}

#[test]
fn damage_orders_wait_for_a_safe_moment() {
    let mut sim = fragile(Level::Simplified);
    crash(&mut sim);
    let hurt = sim.damage().thrust_left(0) + sim.damage().thrust_left(1);
    assert!(hurt < 2.0);
    run(&mut sim, &input(Some(0.0), true), 1);
    assert_eq!(sim.set_damage(Level::Off), Err(DamageRefused::Armed));
    assert_eq!(sim.repair(), Err(DamageRefused::Armed));
    let mut s = *sim.state();
    s.velocity = DVec3::X;
    sim.set_state(s);
    run(&mut sim, &input(Some(0.0), false), 1);
    assert_eq!(sim.repair(), Err(DamageRefused::Moving));
    run(&mut sim, &input(Some(0.0), false), 4_000);
    // Le nouveau réglage attend la réapparition ; la réparation, non.
    sim.set_damage(Level::Off).unwrap();
    assert!(sim.damage().is_on());
    sim.repair().unwrap();
    assert_eq!(sim.damage().thrust_left(0), 1.0);
    assert!(sim.damage().is_on());
    sim.reset();
    assert!(!sim.damage().is_on());

    let mut c = config();
    c.params.damage = None;
    let mut bare = Sim::new(c);
    assert_eq!(
        bare.set_damage(Level::Simplified),
        Err(DamageRefused::Undescribed)
    );
}

/// Les modes de jeu comptent tout le choc, pas seulement son point le plus fort.
#[test]
fn the_step_reports_the_whole_impulse() {
    let mut sim = fragile(Level::Off);
    let mut s = State::new(sim.params(), DVec3::Z * 0.1, DQuat::IDENTITY);
    s.velocity = DVec3::NEG_Z * 3.0;
    sim.set_state(s);
    let quiet = input(Some(0.0), false);
    let total: f64 = (0..60).map(|_| sim.advance(&quiet).impulse).sum();
    // Arrêt, rebond de 0,3 et poids pendant l'essai.
    let expected = 0.7 * 3.0 * 1.3;
    assert!(
        (total / expected - 1.0).abs() < 0.15,
        "{total} pour {expected}"
    );
}

/// Après une réapparition et un choc, moteurs en marche : la reprise garde la poussée perdue
/// et la solidité tirée au sort.
#[test]
fn a_worn_drone_flies_on_after_a_checkpoint() {
    let mut sim = fragile(Level::Simplified);
    sim.reset();
    run(&mut sim, &input(Some(0.0), false), 3_000);
    crash(&mut sim);
    let point = sim.checkpoint();
    let mut again = fragile(Level::Simplified);
    again.restore(&point);
    assert_eq!(climb(&mut sim), climb(&mut again));
    // Choc moyen : la pale suivante s'abîme selon sa propre solidité.
    for s in [&mut sim, &mut again] {
        fall(s, 1.5);
    }
    let blades = sim.damage().blades(0);
    assert!(
        blades.iter().any(|x| (0.01..0.99).contains(x)),
        "{blades:?}"
    );
    assert!(sim.checkpoint() == again.checkpoint());
}

#[test]
fn a_spinning_drone_is_not_repaired() {
    let mut sim = fragile(Level::Simplified);
    run(&mut sim, &input(Some(0.0), false), 10);
    let mut s = State::new(sim.params(), DVec3::Z * 5.0, DQuat::IDENTITY);
    s.angular_momentum = dvec3(0.0, 0.0, 0.01);
    sim.set_state(s);
    assert_eq!(sim.repair(), Err(DamageRefused::Moving));
}

/// Ce qu'il reste des cinq coefficients de l'hélice.
fn left(sim: &Sim, rotor: usize) -> [f64; 5] {
    let of = |p: &DroneParams| {
        let p = &p.rotors[rotor].prop;
        [p.kf, p.kq, p.lambda, p.kh, p.km]
    };
    let (now, new) = (of(sim.worn()), of(sim.params()));
    std::array::from_fn(|k| now[k] / new[k])
}
fn near(got: [f64; 5], wanted: f64) {
    assert!(
        got.iter().all(|x| (x / wanted - 1.0).abs() < 1e-3),
        "{got:?} pour {wanted}"
    );
}

#[test]
fn a_laser_that_never_hits_changes_no_bit() {
    let (mut plain, mut duel) = (airborne(), airborne());
    for _ in 0..4 {
        for rotor in 0..4 {
            duel.set_laser(rotor, 0);
        }
        for s in [&mut plain, &mut duel] {
            run(s, &input(Some(0.6), true), 50);
        }
    }
    assert!(plain.checkpoint() == duel.checkpoint());
}

/// Ni réapparition, ni réparation, ni relance : le duel seul débride une hélice.
#[test]
fn a_laser_hit_survives_everything_but_the_duel() {
    let mut sim = fragile(Level::Simplified);
    let whole = climb(&mut sim);
    sim.set_laser(2, MAX_LASER);
    near(left(&sim, 2), 0.45);
    near(left(&sim, 1), 1.0);
    assert!(climb(&mut sim) < whole - 0.1);
    sim.reset();
    near(left(&sim, 2), 0.45);
    run(&mut sim, &input(Some(0.0), false), 3_000);
    assert_eq!(sim.repair(), Ok(()));
    near(left(&sim, 2), 0.45);
    sim.flight_controller_restarted();
    near(left(&sim, 2), 0.45);
    for (hits, share) in [(1, 0.85), (2, 0.65), (0, 1.0)] {
        sim.set_laser(2, hits);
        near(left(&sim, 2), share);
    }
    // Hors limites : rien.
    sim.set_laser(2, MAX_LASER + 1);
    sim.set_laser(4, 1);
    assert_eq!(sim.laser(), &[0; 4]);
}

#[test]
fn a_laser_hit_and_a_broken_blade_multiply() {
    for level in [Level::Simplified, Level::Realistic] {
        let mut sim = fragile(level);
        sim.wear_blade(0, 0, 0.5);
        let worn = sim.damage().thrust_left(0);
        assert!((0.3..0.95).contains(&worn), "{worn}");
        sim.set_laser(0, 2);
        near(left(&sim, 0), 0.65 * worn);
        // Une autre pale s'abîme ensuite : la touche reste.
        sim.wear_blade(0, 1, 0.3);
        near(left(&sim, 0), 0.65 * sim.damage().thrust_left(0));
    }
}

#[test]
fn a_laser_hit_survives_a_checkpoint() {
    let mut sim = airborne();
    sim.set_laser(1, 2);
    sim.set_laser(3, 1);
    let mut again = Sim::new(config());
    again.restore(&sim.checkpoint());
    assert_eq!(again.laser(), &[0, 2, 0, 1]);
    for s in [&mut sim, &mut again] {
        run(s, &input(Some(0.6), true), 200);
    }
    assert!(sim.checkpoint() == again.checkpoint());
}
