//! Défauts des rotors : balourd, coup de pale, moteur bloqué ou coupé, bras fendu.
mod common;
use common::*;
use drone_core::*;
use drone_params::DroneParams;
use glam::{DQuat, DVec2, DVec3, dvec2};
use std::f64::consts::TAU;

/// Stationnaire du 5 pouces d'exemple, en rad/s.
const HOVER: f64 = 1063.0;

/// Dans le vide et sans gravité, rotors lancés : rien ne les charge.
fn floating(p: &DroneParams) -> (State, Inputs) {
    let mut s = State::new(p, DVec3::Z * 5.0, DQuat::IDENTITY);
    s.omega = [HOVER; 4];
    s.set_omega_body(p, DVec3::ZERO);
    let mut input = vacuum();
    input.env.gravity = 0.0;
    // Tension qui annule le courant à ce régime, frottement compris : le régime tient.
    let m = &p.rotors[0].motor;
    input.motor_cmd = [(HOVER / m.kv_rad_s_v + m.r_eff_ohm * m.i0_a) / s.battery.vb; 4];
    (s, input)
}

fn total_energy(s: &State, p: &DroneParams) -> f64 {
    let rotors = p.rotors.iter().zip(&s.omega);
    energy(s, p) + rotors.map(|(r, w)| 0.5 * r.j_kg_m2 * w * w).sum::<f64>()
}

#[test]
fn without_fault_the_flight_is_the_same_to_the_bit() {
    let p = params();
    let world = World::flat(0.0);
    let mut input = vacuum();
    input.env = Environment::default();
    input.motor_cmd = [0.3, 0.35, 0.3, 0.32];
    let start = State::new(&p, DVec3::Z * 0.6, DQuat::from_rotation_x(0.5));
    let (mut a, mut b) = (start, start);
    let (mut touches, mut faults) = (Touches::default(), Faults::default());
    let mut turned = false;
    for _ in 0..4_000 {
        let ra = step(&mut a, &p, &input, &world, SUBSTEP_S);
        let rb = step_faulty(
            &mut b,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut touches,
            &mut faults,
        );
        assert!(a == b && ra == rb);
        turned |= faults.phase[0] > 3.0;
    }
    assert!(a.position.z < 0.2 && turned);
    // Sens de rotation de chaque hélice.
    for (r, phase) in p.rotors.iter().zip(faults.phase) {
        assert!((0.0..TAU).contains(&phase));
        let mut one = Faults::default();
        let mut s = start;
        s.omega = [100.0; 4];
        input.motor_cmd = [0.0; 4];
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut touches,
            &mut one,
        );
        let ahead = one.phase[0].min(TAU - one.phase[0]);
        assert!(ahead > 0.01 && ahead < 0.03);
        let k = p.rotors.iter().position(|o| o == r).unwrap();
        assert_eq!(one.phase[k] < 1.0, r.spin > 0.0);
    }
}

/// Force tournante `m·r·Ω²` au moyeu, à la fréquence du rotor, à 1 % près.
#[test]
fn unbalance_is_a_turning_force_of_the_right_size_and_frequency() {
    let p = params();
    let (mut s, input) = floating(&p);
    let mut faults = Faults::default();
    let heavy = 3.175e-5; // une pale de 1 g entière en moins
    faults.rotors[1].unbalance = dvec2(heavy, 0.0);
    faults.rebase(1);
    let mut touches = Touches::default();
    let world = World::flat(0.0);
    let (mut turned, mut last) = (0.0, None::<DVec2>);
    let steps = 400;
    // Premier sous-pas : le balourd vient d'apparaître, sans à-coup.
    let mut first = s;
    step_faulty(
        &mut first,
        &p,
        &input,
        &world,
        SUBSTEP_S,
        &mut touches,
        &mut faults,
    );
    assert_eq!(first.specific_force, DVec3::ZERO);
    for _ in 0..steps {
        let omega = s.omega[1];
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut touches,
            &mut faults,
        );
        let force = s.specific_force * p.body.mass_kg;
        let expected = heavy * omega * omega;
        assert!(
            (force.length() / expected - 1.0).abs() < 0.01,
            "{force} pour {expected}"
        );
        assert!(force.z.abs() < 1e-9 && (omega / HOVER - 1.0).abs() < 0.01);
        let now = force.truncate();
        if let Some(before) = last {
            turned += before.angle_to(now);
        }
        last = Some(now);
    }
    // Rotor 1 : antihoraire. Tours faits par la force, contre ceux du rotor.
    let wanted = HOVER * SUBSTEP_S * (steps - 1) as f64;
    assert!(
        (turned / wanted - 1.0).abs() < 0.01,
        "{turned} rad pour {wanted}"
    );
    // Un moyeu à 110 mm du centre : le lacet oscille, 69 °/s d'amplitude d'après la conception.
    let yaw = s.omega_body(&p).z.abs().to_degrees();
    assert!(yaw < 2.0 * 69.0 * 1.05, "{yaw} °/s");
}

/// La portance inégale tord le drone autour du moyeu, sans force de plus.
#[test]
fn a_thrust_offset_only_adds_a_turning_torque() {
    let p = params();
    let world = World::flat(-100.0);
    let run = |offset: DVec2| {
        let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        s.omega = [HOVER; 4];
        s.set_omega_body(&p, DVec3::ZERO);
        let mut input = vacuum();
        input.env = Environment::default();
        input.motor_cmd = [0.3; 4];
        let mut faults = Faults::default();
        faults.rotors[0].thrust_offset = offset;
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut Touches::default(),
            &mut faults,
        );
        s
    };
    let (plain, bent) = (run(DVec2::ZERO), run(dvec2(0.04, 0.0)));
    assert_eq!(plain.velocity, bent.velocity);
    // Poussée décalée vers l'avant du moyeu : le nez monte, donc tangage négatif.
    let thrust = 1.52e-6 * HOVER * HOVER;
    let pitch = (bent.angular_accel - plain.angular_accel).y;
    let expected = -0.04 * thrust / 2.1e-3;
    assert!(
        (pitch / expected - 1.0).abs() < 0.03,
        "{pitch} pour {expected}"
    );
}

/// L'obstacle prend l'énergie au rotor ; le drone est tiré dans le sens de la pale arrêtée.
#[test]
fn a_blade_strike_slows_the_rotor_and_pulls_the_drone() {
    let p = params();
    for rotor in 0..4 {
        let r = &p.rotors[rotor];
        let hub = DVec3::from_array(r.pos_m);
        let mut s = State::new(&p, DVec3::Z * 5.0, DQuat::from_rotation_z(0.7));
        s.omega = [HOVER; 4];
        s.set_omega_body(&p, DVec3::ZERO);
        let before = s;
        // Bout de pale tout au bout du bras : arrêt net par rapport à l'obstacle. Le drone,
        // entraîné, garde à la pale moins de 1 % de son régime.
        let point = hub + hub.normalize() * 0.0635;
        let taken = brake_rotor(&mut s, &p, rotor, 100.0, point);
        assert!(s.omega[rotor] > 0.0 && s.omega[rotor] < 0.01 * HOVER);
        assert!((taken / (0.5 * r.j_kg_m2 * HOVER * HOVER) - 1.0).abs() < 1e-4);
        assert!(total_energy(&s, &p) < total_energy(&before, &p) - 0.9 * taken);
        // Impulsion de l'obstacle, et son moment : rien d'autre ne change le mouvement.
        let push = (s.velocity - before.velocity) * p.body.mass_kg;
        let size = r.j_kg_m2 * HOVER / 0.0635;
        assert!((push.length() / size - 1.0).abs() < 0.01 && push.z.abs() < 1e-12);
        let lever = s.attitude * point;
        let turn = s.angular_momentum - before.angular_momentum;
        assert!((turn - lever.cross(push)).length() < 1e-12);
        // 3 rad/s de lacet d'après la conception. Touchée à l'extérieur, la pale est repoussée
        // en arrière : le drone tourne à l'inverse de son hélice.
        let yaw = s.omega_body(&p).z;
        assert!(
            (yaw * r.spin + 3.0).abs() < 0.1,
            "rotor {rotor} : {yaw} rad/s"
        );
    }
    // Un coup partiel ne prend que ce qu'on lui demande ; sans rotation, rien.
    let mut s = State::new(&p, DVec3::Z, DQuat::IDENTITY);
    s.omega = [HOVER; 4];
    let point = DVec3::from_array(p.rotors[0].pos_m) + DVec3::X * 0.05;
    assert!((brake_rotor(&mut s, &p, 0, 0.8, point) - 0.8).abs() < 1e-12);
    assert!(s.omega[0] > 0.8 * HOVER && s.omega[0] < HOVER);
    s.omega[1] = 0.0;
    let still = s;
    assert_eq!(brake_rotor(&mut s, &p, 1, 0.8, point), 0.0);
    assert_eq!(brake_rotor(&mut s, &p, 0, f64::NAN, point), 0.0);
    assert!(s == still);
}

/// Moteur bloqué : son moment cinétique passe au châssis, 1,7 rad/s d'après la conception.
#[test]
fn a_seized_motor_gives_its_spin_to_the_frame() {
    let p = params();
    let (mut s, input) = floating(&p);
    let before = s.angular_momentum;
    let mut faults = Faults::default();
    let world = World::flat(0.0);
    let step = |s: &mut State, faults: &mut Faults| {
        let mut touches = Touches::default();
        step_faulty(s, &p, &input, &world, SUBSTEP_S, &mut touches, faults);
    };
    let mut healthy = s;
    (0..40).for_each(|_| step(&mut healthy, &mut faults));
    faults.rotors[2].seized = true;
    (0..40).for_each(|_| step(&mut s, &mut faults));
    assert_eq!(s.omega[2], 0.0);
    assert!((s.omega[0] / HOVER - 1.0).abs() < 0.01);
    assert!((s.angular_momentum - before).length() < 1e-12);
    // Rotor 2 : antihoraire.
    let yaw = s.omega_body(&p).z;
    assert!((yaw - 1.7).abs() < 0.05, "{yaw} rad/s");
    // Courant coupé par l'ESC : un moteur de moins à alimenter, hors électronique (0,4 A).
    let saved = healthy.current - s.current;
    let quarter = 0.25 * (healthy.current - 0.4);
    assert!((saved / quarter - 1.0).abs() < 0.1, "{saved} A");
}

/// ESC sans courant : le rotor ralentit seul, sans freiner ni recharger la batterie.
#[test]
fn a_cut_motor_coasts_whatever_the_command() {
    let p = params();
    let (mut s, mut input) = floating(&p);
    input.motor_cmd = [1.0; 4];
    let mut faults = Faults::default();
    faults.rotors.iter_mut().for_each(|f| f.cut = true);
    let world = World::flat(0.0);
    let mut last = HOVER;
    for _ in 0..400 {
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut Touches::default(),
            &mut faults,
        );
        assert!(s.omega[0] < last && s.current >= 0.0 && s.current < 1.0);
        last = s.omega[0];
    }
    assert!(last > 0.5 * HOVER, "freinage actif : {last} rad/s");
    assert_eq!(s.velocity, DVec3::ZERO);
}

/// Bras fendu : la poussée penche, sans grandir.
#[test]
fn a_leaning_motor_pushes_sideways() {
    let p = params();
    let world = World::flat(-100.0);
    let run = |lean: DVec2| {
        let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        s.omega = [HOVER; 4];
        s.set_omega_body(&p, DVec3::ZERO);
        let mut input = vacuum();
        input.env = Environment::default();
        input.motor_cmd = [0.3; 4];
        let mut faults = Faults::default();
        faults.rotors[3].lean = lean;
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut Touches::default(),
            &mut faults,
        );
        s.specific_force * p.body.mass_kg
    };
    let angle = 3f64.to_radians();
    let (plain, bent) = (run(DVec2::ZERO), run(dvec2(0.0, -angle)));
    let thrust = plain.z / 4.0;
    assert!(((bent - plain).y / (-thrust * angle.sin()) - 1.0).abs() < 1e-6);
    assert!(((plain - bent).z / (thrust * (1.0 - angle.cos())) - 1.0).abs() < 1e-6);
    assert!((bent - plain).x.abs() < 1e-12 && bent.length() < plain.length());
}

/// Le balourd ne crée pas d'énergie. Régimes tenus, drone parti du repos : son énergie de
/// mouvement ne dépasse jamais celle de la vibration, et ne monte pas avec le temps.
#[test]
fn a_vibrating_drone_never_gains_energy() {
    let p = params();
    let (mut s, input) = floating(&p);
    let mut faults = Faults::default();
    let heavy = 3.175e-5;
    faults.rotors[1].unbalance = dvec2(heavy, 0.0);
    faults.rotors[2].unbalance = dvec2(0.0, -heavy);
    faults.rebase(1);
    faults.rebase(2);
    // Corps libre secoué par une force tournante `F` : vitesse `F/(m·Ω)`, rotation
    // `F·bras/(I·Ω)`. Le démarrage brusque double ces amplitudes, donc quadruple l'énergie.
    let (force, arm) = (heavy * HOVER * HOVER, 0.1103);
    let one = (force / HOVER).powi(2) * (0.5 / p.body.mass_kg + 0.5 * arm * arm / 1.6e-3);
    let shake = 4.0 * 2.0 * one;
    let world = World::flat(-100.0);
    let mut touches = Touches::default();
    for k in 0..40_000 {
        step_faulty(
            &mut s,
            &p,
            &input,
            &world,
            SUBSTEP_S,
            &mut touches,
            &mut faults,
        );
        // Sans gravité : énergie de mouvement du châssis seule.
        let moving = energy(&s, &p) - p.body.mass_kg * G * s.position.z;
        assert!(moving < shake, "pas {k} : {moving} J, pour {shake} admis");
        // Ni dérive : la vitesse reste celle de la vibration des deux balourds.
        let speed = s.velocity.length();
        let most = 2.0 * 2.0 * force / (p.body.mass_kg * HOVER);
        assert!(speed < most, "pas {k} : {speed} m/s pour {most} admis");
    }
}

/// L'obstacle est immobile : il ne peut que prendre de l'énergie. Une pale lente, dont le moyeu
/// recule plus vite qu'elle n'avance, ne doit donc rien recevoir de lui.
#[test]
fn a_still_obstacle_never_gives_energy_through_a_blade() {
    let p = params();
    for (spin, back, asked) in [
        (20.0, 5.0, 10.0),
        (200.0, 5.0, 10.0),
        (300.0, 30.0, 0.2),
        (HOVER, 3.0, 10.0),
        (HOVER, 0.0, 0.8),
    ] {
        for rotor in 0..4 {
            let r = &p.rotors[rotor];
            let lever = DVec3::X * 0.0635;
            let point = DVec3::from_array(r.pos_m) + lever;
            // Sens d'avance de la pale au point touché.
            let along = DVec3::Z.cross(DVec3::X) * r.spin;
            let mut s = State::new(&p, DVec3::Z * 5.0, DQuat::IDENTITY);
            s.omega = [spin; 4];
            s.set_omega_body(&p, DVec3::ZERO);
            s.velocity = -along * back;
            let before = total_energy(&s, &p);
            let taken = brake_rotor(&mut s, &p, rotor, asked, point);
            let after = total_energy(&s, &p);
            assert!(
                after <= before + 1e-12 && taken >= 0.0,
                "rotor {rotor}, {spin} rad/s, recul {back} m/s : {before} → {after} J"
            );
            // La pale n'est jamais renvoyée en arrière par rapport à l'obstacle.
            let hub = s.velocity + s.attitude * s.omega_body(&p).cross(DVec3::from_array(r.pos_m));
            let tip = s.omega[rotor] * 0.0635 + hub.dot(along);
            assert!(tip >= -1e-9 || taken == 0.0, "pale à {tip} m/s");
        }
    }
}

/// Même règle quand le drone tourne sur lui-même, dans un sens puis dans l'autre : le lacet
/// déplace le moyeu, et l'obstacle ne doit toujours rien donner.
#[test]
fn a_still_obstacle_gives_nothing_to_a_yawing_drone() {
    let p = params();
    for yaw in [-30.0, -5.0, 5.0, 30.0] {
        for (spin, asked) in [(20.0, 10.0), (300.0, 0.2), (HOVER, 0.8), (HOVER, 50.0)] {
            for rotor in 0..4 {
                let r = &p.rotors[rotor];
                let lever = DVec3::new(0.6, 0.8, 0.0) * 0.0635;
                let point = DVec3::from_array(r.pos_m) + lever;
                let mut s = State::new(&p, DVec3::Z * 5.0, DQuat::IDENTITY);
                s.omega = [spin; 4];
                s.set_omega_body(&p, DVec3::new(0.3, -0.2, yaw));
                let before = total_energy(&s, &p);
                let taken = brake_rotor(&mut s, &p, rotor, asked, point);
                let after = total_energy(&s, &p);
                assert!(
                    after <= before + 1e-12 && taken >= 0.0,
                    "rotor {rotor}, {spin} rad/s, lacet {yaw} rad/s : {before} → {after} J"
                );
            }
        }
    }
}
