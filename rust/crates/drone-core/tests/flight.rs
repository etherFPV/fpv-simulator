//! Contrôles physiques de la section 12 du document de conception.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DMat3, DQuat, DVec3, dvec3};

const DT: f64 = 2.5e-4;
const G: f64 = 9.80665;
const EMPTY: World = World { ground_z: None };

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!("../../../../config/drones/5inch-6s.toml")).unwrap()
}
fn vacuum() -> Environment {
    Environment {
        rho: 0.0,
        ..Environment::default()
    }
}
fn inputs(cmd: f64, env: Environment) -> Inputs {
    Inputs {
        motor_cmd: [cmd; 4],
        wind: [DVec3::ZERO; 5],
        env,
    }
}
fn flying(p: &DroneParams) -> State {
    State::new(p, dvec3(0.0, 0.0, 100.0), DQuat::IDENTITY)
}
fn run(s: &mut State, p: &DroneParams, i: &Inputs, seconds: f64, dt: f64) {
    for _ in 0..(seconds / dt).round() as usize {
        step(s, p, i, &EMPTY, dt);
    }
}
fn near(v: f64, reference: f64, tolerance: f64) {
    assert!(
        (v / reference - 1.0).abs() < tolerance,
        "{v} au lieu de {reference}"
    );
}
/// Tenseur plein : le corps de l'exemple, vu dans des axes tournés.
fn full_inertia(p: &mut DroneParams) {
    let r = DMat3::from_quat(DQuat::from_scaled_axis(dvec3(0.3, -0.4, 0.5)));
    let i = r * DMat3::from_diagonal(dvec3(1.6e-3, 2.1e-3, 3.1e-3)) * r.transpose();
    p.body.inertia_kg_m2 = (0.5 * (i + i.transpose())).to_cols_array_2d();
}
fn energy(s: &State, p: &DroneParams) -> f64 {
    let w = s.omega_body(p);
    let i = DMat3::from_cols_array_2d(&p.body.inertia_kg_m2);
    0.5 * p.body.mass_kg * s.velocity.length_squared()
        + p.body.mass_kg * G * s.position.z
        + 0.5 * w.dot(i * w)
}

#[test]
fn free_fall_is_exact() {
    let p = params();
    let mut s = flying(&p);
    run(&mut s, &p, &inputs(0.0, vacuum()), 1.0, DT);
    assert!((100.0 - s.position.z - 4.903325).abs() < 1e-9);
}

#[test]
fn flat_fall_reaches_terminal_speed() {
    let p = params();
    let mut s = flying(&p);
    // Rotors bloqués : seule la traînée du châssis agit.
    for _ in 0..60_000 {
        s.omega = [0.0; 4];
        step(&mut s, &p, &inputs(0.0, Environment::default()), &EMPTY, DT);
    }
    near(-s.velocity.z, 21.2, 5e-3);
}

/// Batterie tenue à 24 V et corps tenu immobile.
fn hover_command(p: &DroneParams) -> (f64, State) {
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut last = flying(p);
    for _ in 0..40 {
        let cmd = 0.5 * (lo + hi);
        let mut s = flying(p);
        let mut thrust = 0.0;
        for _ in 0..4000 {
            (s.velocity, s.battery.soc, s.battery.vp) = (DVec3::ZERO, 1.0, 1.2 - 0.032 * s.current);
            step(&mut s, p, &inputs(cmd, Environment::default()), &EMPTY, DT);
            thrust = s.specific_force.z;
        }
        if thrust < G {
            lo = cmd
        } else {
            hi = cmd
        }
        last = s;
    }
    (lo, last)
}

#[test]
fn hover_matches_the_document() {
    let p = params();
    let (cmd, s) = hover_command(&p);
    near(s.battery.vb, 24.0, 1e-3);
    near(s.omega[0], 1063.0, 2e-3);
    near(cmd, 0.26, 0.02);
    near(s.current, 5.8, 0.02);
}

#[test]
fn full_throttle_sags_like_the_document() {
    let p = params();
    let (_, mut s) = hover_command(&p);
    s.battery = drone_power::BatteryState::new(&p, 1.0);
    let mut elapsed = 0.0;
    for (t, expected) in [(0.5, 7.8), (2.0, 7.3), (10.0, 6.6)] {
        while elapsed < t {
            s.velocity = DVec3::ZERO;
            step(&mut s, &p, &inputs(1.0, Environment::default()), &EMPTY, DT);
            elapsed += DT;
        }
        near(s.specific_force.z / G, expected, 0.03);
        assert!(s.current < 4.0 * 45.0);
    }
}

/// Temps pour faire 63 % du chemin de 3 200 à 1 600 rad/s.
fn braking_time(p: &DroneParams) -> f64 {
    let still = |s: &mut State, cmd: f64| {
        s.velocity = DVec3::ZERO;
        step(s, p, &inputs(cmd, Environment::default()), &EMPTY, DT);
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let cmd = 0.5 * (lo + hi);
        let mut s = flying(p);
        (0..2000).for_each(|_| still(&mut s, cmd));
        if s.omega[0] < 1600.0 {
            lo = cmd
        } else {
            hi = cmd
        }
    }
    let mut s = flying(p);
    s.omega = [3200.0; 4];
    let mut t = 0.0;
    while s.omega[0] > 3200.0 - 0.632 * 1600.0 {
        still(&mut s, lo);
        t += DT;
    }
    t
}

#[test]
fn active_braking_is_faster() {
    let mut p = params();
    near(braking_time(&p), 0.026, 0.05);
    p.rotors
        .iter_mut()
        .for_each(|r| r.motor.i_brake_max_a = 0.0);
    near(braking_time(&p), 0.039, 0.05);
}

#[test]
fn tumbling_conserves_energy_and_momentum() {
    let mut p = params();
    full_inertia(&mut p);
    let mut s = flying(&p);
    s.set_omega_body(&p, dvec3(12.0, -14.0, 9.5));
    let (e, l) = (energy(&s, &p), s.angular_momentum);
    run(&mut s, &p, &inputs(0.0, vacuum()), 10.0, DT);
    assert!((energy(&s, &p) / e - 1.0).abs() < 1e-5);
    assert!((s.angular_momentum - l).length() < 1e-12);
    assert!((s.attitude.length() - 1.0).abs() < 1e-12);
}

#[test]
fn rotation_is_second_order() {
    let mut p = params();
    full_inertia(&mut p);
    let end = |dt: f64| {
        let mut s = flying(&p);
        s.set_omega_body(&p, dvec3(12.0, -14.0, 9.5));
        run(&mut s, &p, &inputs(0.0, vacuum()), 1.0, dt);
        s.attitude
    };
    let exact = end(1e-5);
    let error = |dt| end(dt).angle_between(exact);
    let ratio = error(1e-3) / error(5e-4);
    assert!((3.6..4.4).contains(&ratio), "{ratio}");
}

/// Commandes Betaflight (arrière droit, avant droit, arrière gauche, avant gauche).
fn response(p: &DroneParams, cmd: [f64; 4]) -> DVec3 {
    let mut s = flying(p);
    let mut i = inputs(0.3, Environment::default());
    run(&mut s, p, &i, 0.2, DT);
    (s.angular_momentum, s.attitude) = (DVec3::ZERO, DQuat::IDENTITY);
    s.set_omega_body(p, DVec3::ZERO);
    i.motor_cmd = cmd;
    run(&mut s, p, &i, 0.05, DT);
    s.omega_body(p)
}

#[test]
fn axes_turn_the_right_way() {
    let p = params();
    let (a, b) = (0.25, 0.35);
    // Plus de poussée à gauche : roulis à droite, +x.
    assert!(response(&p, [a, a, b, b]).x > 1.0);
    // Plus de poussée à l'arrière : pique du nez, +y en FLU.
    assert!(response(&p, [b, a, b, a]).y > 1.0);
    // Les horaires accélèrent : le corps tourne à gauche, +z.
    let yaw = response(&p, [b, a, a, b]);
    assert!(yaw.z > 0.3 && yaw.x.abs() < 1e-6 && yaw.y.abs() < 1e-6);
    // Hélices inversées : lacet inversé.
    let mut q = p.clone();
    q.rotors.iter_mut().for_each(|r| r.spin = -r.spin);
    assert!((response(&q, [b, a, a, b]).z + yaw.z).abs() < 1e-9);
}

#[test]
fn neutral_factors_change_nothing_but_real_ones_do() {
    let p = params();
    let fly = |env: Environment| {
        let mut s = flying(&p);
        run(&mut s, &p, &inputs(0.4, env), 0.5, DT);
        s
    };
    let base = fly(Environment::default());
    let same = Environment {
        battery_r_factor: 1.0,
        thin_air_factor: 1.0,
        sound_speed: 200.0,
        mach_curve: None,
        ..Environment::default()
    };
    assert_eq!(fly(same), base);
    let cold = Environment {
        battery_r_factor: 2.0,
        ..Environment::default()
    };
    assert!(fly(cold).battery.vb < base.battery.vb);
}

#[test]
fn wind_pushes_and_a_steady_wind_is_only_a_moving_frame() {
    let p = params();
    let mut i = inputs(0.3, Environment::default());
    let mut still = flying(&p);
    run(&mut still, &p, &i, 1.0, DT);
    let wind = dvec3(4.0, -2.0, 0.0);
    i.wind = [wind; 5];
    let mut moved = flying(&p);
    moved.velocity = wind;
    run(&mut moved, &p, &i, 1.0, DT);
    assert!((moved.velocity - wind - still.velocity).length() < 1e-9);
}

#[test]
fn no_gravity_and_strange_states_stay_finite() {
    let p = params();
    // Générateur minimal : les états n'ont pas besoin d'être de bonne qualité.
    let mut seed = 1u64;
    let mut u = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    for k in 0..200 {
        let mut s = flying(&p);
        s.velocity = 80.0 * dvec3(u(), u(), u());
        s.attitude = DQuat::from_scaled_axis(3.0 * dvec3(u(), u(), u()));
        s.omega = [0; 4].map(|_| 2500.0 * (1.0 + u()));
        s.set_omega_body(&p, 35.0 * dvec3(u(), u(), u()));
        s.battery.soc = 0.5 + 0.5 * u();
        let mut i = inputs(0.0, Environment::default());
        i.motor_cmd = [0; 4].map(|_| 0.5 + 0.5 * u());
        i.env.gravity = if k % 2 == 0 { 0.0 } else { 25.0 };
        i.env.rho = [0.0, 0.017, 1.225, 5.4][k % 4];
        i.wind = [0; 5].map(|_| 20.0 * dvec3(u(), u(), u()));
        run(&mut s, &p, &i, 0.25, DT);
        assert!(s.is_finite(), "cas {k} : {s:?}");
        assert!(
            s.velocity.length() < 200.0,
            "cas {k} : {}",
            s.velocity.length()
        );
    }
}

#[test]
fn empty_battery_stops_the_motors() {
    let p = params();
    let mut s = flying(&p);
    s.battery = drone_power::BatteryState::new(&p, 0.002);
    run(&mut s, &p, &inputs(0.6, Environment::default()), 3.0, DT);
    assert!(s.battery.empty);
    assert!(s.omega.iter().all(|w| *w < 900.0), "{:?}", s.omega);
}

#[test]
fn esc_waits_before_obeying() {
    let p = params();
    let mut s = flying(&p);
    let i = inputs(0.5, vacuum());
    step(&mut s, &p, &i, &EMPTY, DT);
    assert_eq!(s.omega, [0.0; 4]); // retard de 0,25 ms
    step(&mut s, &p, &i, &EMPTY, DT);
    assert!(s.omega[0] > 0.0);
}

/// Vol mouvementé d'une seconde, comparé à un second calcul écrit à part : équations
/// d'Euler, moteurs vus comme des efforts, Runge-Kutta 4. Précision de la référence : 1e-5.
#[test]
fn agrees_with_an_independent_calculation() {
    let mut p = params();
    p.battery.esc_delay_s = 0.0;
    let fly = |dt: f64| {
        let mut s = flying(&p);
        s.velocity = dvec3(12.0, -5.0, 3.0);
        s.omega = [1200.0, 1300.0, 1100.0, 1250.0];
        s.set_omega_body(&p, dvec3(2.0, -3.0, 1.5));
        (s.battery.soc, s.battery.vp) = (0.8, 0.3);
        let mut i = inputs(0.0, Environment::default());
        for cmd in [[0.40, 0.35, 0.38, 0.36], [0.30, 0.34, 0.31, 0.35]] {
            i.motor_cmd = cmd;
            run(&mut s, &p, &i, 0.5, dt);
        }
        let q = DQuat::from_xyzw(0.4024766, 0.3772406, 0.7117681, -0.4348429);
        [
            (s.position - dvec3(7.8372883, -3.605169, 97.4264814)).length(),
            (s.velocity - dvec3(5.6169599, -5.004454, -5.6115893)).length(),
            s.attitude.angle_between(q),
            (s.omega_body(&p) - dvec3(-10.3765105, -21.5553769, -9.3635518)).length(),
            (s.omega[1] - 1321.3620601).abs() / 1321.0,
            (s.battery.vp - 0.2586203).abs(),
        ]
    };
    let (coarse, fine) = (fly(DT), fly(DT / 16.0));
    println!("écarts : {coarse:?} puis {fine:?}");
    // Au pas du jeu : 2 mm, 9 mm/s, 0,4°, 0,07 rad/s, régimes et tension à 1e-4.
    let limits = [3e-3, 1.2e-2, 1e-2, 0.08, 1e-4, 1e-4];
    assert!(coarse.iter().zip(limits).all(|(e, l)| *e < l));
    // Un pas 16 fois plus fin donne un écart 16 fois plus faible : même modèle, et seule
    // l'erreur de pas les sépare.
    for k in [0, 1, 3] {
        assert!(fine[k] < coarse[k] / 12.0);
    }
}
