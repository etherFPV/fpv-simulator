//! Contrôles physiques de la section 12 du document de conception.
use drone_core::*;
use drone_params::DroneParams;
use glam::{DMat3, DQuat, DVec3, dvec3};

const DT: f64 = 2.5e-4;
const G: f64 = 9.80665;
const EMPTY: World = World::empty();

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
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

/// Un courant d'air montant sous une seule hélice la soulève : le drone penche à l'opposé.
#[test]
fn each_propeller_feels_its_own_wind() {
    let p = params();
    for (k, rotor) in p.rotors.iter().enumerate() {
        let (_, mut s) = hover_command(&p);
        let mut i = inputs(0.26, Environment::default());
        i.wind[k] = DVec3::Z * 3.0;
        let before = s.omega_body(&p);
        run(&mut s, &p, &i, 0.02, DT);
        let turn = s.omega_body(&p) - before;
        let [x, y, _] = rotor.pos_m;
        assert!(
            turn.x * y.signum() > 0.05 && -turn.y * x.signum() > 0.05,
            "hélice {k} : {turn}"
        );
    }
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
    // Arrêt complet, et plus un ampère pour les moteurs : il ne reste que l'électronique.
    assert!(s.omega.iter().all(|w| *w < 1.0), "{:?}", s.omega);
    assert!(
        s.current < 2.0 * p.battery.electronics_w / s.battery.vb,
        "{} A",
        s.current
    );
}

/// Moteurs coupés en stationnaire : l'ESC ne freine pas (« Brake on stop » coupé par défaut),
/// les hélices en roue libre portent encore un instant, puis le drone tombe.
#[test]
fn cutting_the_motors_in_hover_lets_the_propellers_coast() {
    let p = params();
    let mut s = flying(&p);
    s.omega = [1063.0; 4];
    let i = inputs(0.0, Environment::default());
    let (mut t, mut rows) = (0.0, vec![]);
    for seconds in [0.05, 0.25, 0.5, 1.0, 2.0] {
        run(&mut s, &p, &i, seconds - t, DT);
        t = seconds;
        let (fall, free) = (100.0 - s.position.z, 0.5 * 9.80665 * t * t);
        println!(
            "CHUTE moteurs coupés, {t} s : {fall:.3} m (chute libre {free:.3}), {:.0} rad/s",
            s.omega[0]
        );
        rows.push((seconds, fall, free, s.omega[0]));
    }
    let at = |t: f64| *rows.iter().find(|r| r.0 == t).unwrap();
    assert!(at(0.05).3 > 800.0, "{}", at(0.05).3);
    assert!(at(0.25).1 < 0.8 * at(0.25).2, "{} m", at(0.25).1);
    assert!(
        at(1.0).3 == 0.0 && at(2.0).1 > 0.7 * at(2.0).2,
        "{:?}",
        at(2.0)
    );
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

/// Second calcul du modèle de la conception, écrit sans aucune fonction du noyau : équations
/// d'Euler dans le corps, moteurs vus comme des efforts, tension par dichotomie, Runge-Kutta 4.
/// Ordre : position, vitesse, quaternion (w, x, y, z), rotation du corps, régimes, charge, vp.
mod reference {
    use drone_params::DroneParams;

    pub type Y = [f64; 19];

    /// Table lue par interpolation, constante au-delà de ses bouts.
    fn table(points: &[[f64; 2]], x: f64) -> f64 {
        let last = points.len() - 1;
        if x <= points[0][0] {
            return points[0][1];
        }
        for k in 0..last {
            let ([a, u], [b, v]) = (points[k], points[k + 1]);
            if x < b {
                return u + (v - u) * (x - a) / (b - a);
            }
        }
        points[last][1]
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn slope(p: &DroneParams, y: &Y, cmd: [f64; 4]) -> Y {
        // Coefficients de `extensions/etherfpv.base/data/drones/5inch-6s/physics.toml`.
        const CT: [[f64; 2]; 5] = [
            [-0.3, 1.15],
            [0.0, 1.0],
            [0.45, 0.6],
            [0.9, 0.0],
            [1.5, -0.9],
        ];
        const CQ: [[f64; 2]; 5] = [
            [-0.3, 1.05],
            [0.0, 1.0],
            [0.45, 0.75],
            [0.9, 0.2],
            [1.5, -0.6],
        ];
        let mut d = [0.0; 19];
        let [w, x, z_y, z] = [y[6], y[7], y[8], y[9]];
        let r = [
            [
                1.0 - 2.0 * (z_y * z_y + z * z),
                2.0 * (x * z_y - w * z),
                2.0 * (x * z + w * z_y),
            ],
            [
                2.0 * (x * z_y + w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (z_y * z - w * x),
            ],
            [
                2.0 * (x * z - w * z_y),
                2.0 * (z_y * z + w * x),
                1.0 - 2.0 * (x * x + z_y * z_y),
            ],
        ];
        let v = [0, 1, 2].map(|k| (0..3).map(|i| r[i][k] * y[3 + i]).sum::<f64>());
        let spin = [y[10], y[11], y[12]];
        let om = [y[13], y[14], y[15], y[16]];

        // Tension : la batterie fournit ce que les moteurs et l'électronique consomment.
        let b = &p.battery;
        let motor = |i: usize, vb: f64| {
            let m = &p.rotors[i].motor;
            let e = om[i] / m.kv_rad_s_v;
            let c = ((cmd[i] * vb - e) / m.r_eff_ohm).clamp(-m.i_brake_max_a, m.i_drive_max_a);
            // Commande nulle : roue libre.
            let c = if cmd[i] > 0.0 { c } else { 0.0 };
            (c, (e + m.r_eff_ohm * c) * c)
        };
        let drawn = |vb: f64| (b.electronics_w + (0..4).map(|i| motor(i, vb).1).sum::<f64>()) / vb;
        let source = f64::from(b.cells) * p.ocv.at(y[17]) - y[18];
        let (mut low, mut high) = (0.6 * source, 1.4 * source);
        for _ in 0..45 {
            let middle = 0.5 * (low + high);
            if source - b.r0_ohm * drawn(middle) > middle {
                low = middle;
            } else {
                high = middle;
            }
        }
        let vb = 0.5 * (low + high);
        let current = drawn(vb);

        let (mut force, mut torque) = ([0.0; 3], [0.0; 3]);
        let (mut h, mut dh) = (0.0, 0.0);
        for i in 0..4 {
            let rotor = &p.rotors[i];
            let q = &rotor.prop;
            let turn = cross(spin, rotor.pos_m);
            let hub = [0, 1, 2].map(|k| v[k] + turn[k]);
            let j = hub[2] / (om[i] / std::f64::consts::TAU * q.diameter_m);
            let side = (hub[0] * hub[0] + hub[1] * hub[1]).sqrt();
            let kept = side.min(q.v_perp_max).min(0.25 * om[i] * q.diameter_m);
            let (kx, ky) = (hub[0] / side * kept, hub[1] / side * kept);
            let static_thrust = q.kf * om[i] * om[i];
            let ct = table(&CT, j);
            let lift = (q.kh * kept * kept).min(0.7 * static_thrust) * ct.clamp(0.0, 1.0);
            let f = [
                -q.lambda * om[i] * hub[0],
                -q.lambda * om[i] * hub[1],
                static_thrust * ct + lift,
            ];
            let drag = q.kq * om[i] * om[i] * table(&CQ, j);
            let arm = cross(rotor.pos_m, f);
            let own = [q.km * om[i] * ky, -q.km * om[i] * kx, -rotor.spin * drag];
            for k in 0..3 {
                force[k] += f[k];
                torque[k] += arm[k] + own[k];
            }
            let m = &rotor.motor;
            d[13 + i] = ((motor(i, vb).0 - m.i0_a) / m.kv_rad_s_v - drag) / rotor.j_kg_m2;
            h += rotor.spin * rotor.j_kg_m2 * om[i];
            dh += rotor.spin * rotor.j_kg_m2 * d[13 + i];
        }
        let turn = cross(spin, p.body.cop_m);
        let air = [0, 1, 2].map(|k| v[k] + turn[k]);
        let speed = air.iter().map(|c| c * c).sum::<f64>().sqrt();
        let drag = [0, 1, 2].map(|k| -0.5 * 1.225 * speed * p.body.cda_m2[k] * air[k]);
        let arm = cross(p.body.cop_m, drag);
        let rate = spin.iter().map(|c| c * c).sum::<f64>().sqrt();
        let inertia = p.body.inertia_kg_m2;
        let mut momentum = [0, 1, 2].map(|k| (0..3).map(|i| inertia[k][i] * spin[i]).sum::<f64>());
        momentum[2] += h;
        let gyro = cross(spin, momentum);
        let mut t = [0.0; 3];
        for k in 0..3 {
            force[k] += drag[k];
            t[k] = torque[k] + arm[k] - p.body.c2_n_m_s2 * rate * spin[k] - gyro[k];
        }
        t[2] -= dh;
        // Règle de Cramer.
        let det = |m: [[f64; 3]; 3]| {
            let c = cross(m[1], m[2]);
            m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2]
        };
        for k in 0..3 {
            let mut m = inertia;
            for (row, value) in m.iter_mut().zip(t) {
                row[k] = value;
            }
            d[10 + k] = det(m) / det(inertia);
            d[k] = y[3 + k];
            d[3 + k] = (0..3).map(|i| r[k][i] * force[i]).sum::<f64>() / p.body.mass_kg;
        }
        d[5] -= super::G;
        d[6] = -0.5 * (x * spin[0] + z_y * spin[1] + z * spin[2]);
        d[7] = 0.5 * (w * spin[0] + z_y * spin[2] - z * spin[1]);
        d[8] = 0.5 * (w * spin[1] + z * spin[0] - x * spin[2]);
        d[9] = 0.5 * (w * spin[2] + x * spin[1] - z_y * spin[0]);
        d[17] = -current / b.capacity_c;
        d[18] = (b.r1_ohm * current - y[18]) / b.tau1_s;
        d
    }

    pub fn fly(p: &DroneParams, y: &mut Y, cmd: [f64; 4], seconds: f64, dt: f64) {
        let moved = |y: &Y, d: &Y, dt: f64| -> Y { std::array::from_fn(|k| y[k] + dt * d[k]) };
        for _ in 0..(seconds / dt).round() as usize {
            let a = slope(p, y, cmd);
            let b = slope(p, &moved(y, &a, dt / 2.0), cmd);
            let c = slope(p, &moved(y, &b, dt / 2.0), cmd);
            let e = slope(p, &moved(y, &c, dt), cmd);
            for k in 0..19 {
                y[k] += dt / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + e[k]);
            }
        }
    }
}

/// Vol mouvementé d'une seconde, comparé au second calcul. Les limites valent pour la fiche
/// figée dans `reference.toml` : recaler le vrai drone ne doit pas les faire bouger.
#[test]
fn agrees_with_an_independent_calculation() {
    let mut p = DroneParams::from_toml(include_str!("reference.toml")).unwrap();
    p.battery.esc_delay_s = 0.0;
    const LEGS: [[f64; 4]; 2] = [[0.40, 0.35, 0.38, 0.36], [0.30, 0.34, 0.31, 0.35]];
    let mut y = [
        0.0, 0.0, 100.0, 12.0, -5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 2.0, -3.0, 1.5, 1200.0, 1300.0,
        1100.0, 1250.0, 0.8, 0.3,
    ];
    for cmd in LEGS {
        reference::fly(&p, &mut y, cmd, 0.5, 2e-4);
    }
    println!("référence : {y:?}");
    let fly = |dt: f64| {
        let mut s = flying(&p);
        s.velocity = dvec3(12.0, -5.0, 3.0);
        s.omega = [1200.0, 1300.0, 1100.0, 1250.0];
        s.set_omega_body(&p, dvec3(2.0, -3.0, 1.5));
        (s.battery.soc, s.battery.vp) = (0.8, 0.3);
        let mut i = inputs(0.0, Environment::default());
        for cmd in LEGS {
            i.motor_cmd = cmd;
            run(&mut s, &p, &i, 0.5, dt);
        }
        [
            (s.position - dvec3(y[0], y[1], y[2])).length(),
            (s.velocity - dvec3(y[3], y[4], y[5])).length(),
            s.attitude
                .angle_between(DQuat::from_xyzw(y[7], y[8], y[9], y[6]).normalize()),
            (s.omega_body(&p) - dvec3(y[10], y[11], y[12])).length(),
            (s.omega[1] - y[14]).abs() / y[14],
            (s.battery.vp - y[18]).abs(),
        ]
    };
    let (coarse, fine) = (fly(DT), fly(DT / 16.0));
    println!("écarts : {coarse:?} puis {fine:?}");
    // Au pas du jeu : 2 mm, 1 cm/s, 0,5°, 0,07 rad/s, régimes et tension à 1e-4.
    let limits = [3e-3, 1.2e-2, 1e-2, 0.08, 1e-4, 1e-4];
    assert!(coarse.iter().zip(limits).all(|(e, l)| *e < l));
    // Un pas 16 fois plus fin donne un écart 16 fois plus faible : même modèle, et seule
    // l'erreur de pas les sépare.
    for k in 0..4 {
        assert!(fine[k] < coarse[k] / 12.0);
    }
}

/// Le plus long retard admis par les paramètres est respecté en entier.
#[test]
fn the_longest_esc_delay_is_kept() {
    let mut p = params();
    p.battery.esc_delay_s = 0.002;
    let mut s = flying(&p);
    let i = inputs(0.5, vacuum());
    for k in 0..8 {
        step(&mut s, &p, &i, &EMPTY, DT);
        assert_eq!(s.omega, [0.0; 4], "obéit après {k} sous-pas");
    }
    step(&mut s, &p, &i, &EMPTY, DT);
    assert!(s.omega[0] > 0.0);
}
