//! Un vol fabriqué par notre modèle doit être relu sans erreur, malgré les défauts de mesure.
use drone_compare::fit::fit;
use drone_compare::flight::{Flight, Raw};
use drone_compare::replay::{Setup, replay};
use drone_compare::score::Score;
use drone_core::{Environment, Inputs, State, World, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3, dvec3};

const TII: &str = include_str!("../../../../config/calage/tii-racing.toml");
const OFFSET_S: f64 = 0.034;

fn drone() -> DroneParams {
    let mut p = DroneParams::from_toml(TII).unwrap();
    (p.battery.r0_ohm, p.battery.r1_ohm) = (1e-9, 0.0);
    p
}

/// Vol de 12 s, tenu par un pilote automatique simple, puis noté avec une horloge décalée, un
/// repère de capture basculé de `tilt` et un sens de rotation au choix.
fn recorded(tilt: DVec3, reversed: bool) -> Raw {
    recorded_by(drone(), DVec3::ZERO, tilt, reversed)
}

/// `p` est vu de son centre de gravité, que la capture suit de `cg` à côté.
fn recorded_by(mut p: DroneParams, cg: DVec3, tilt: DVec3, reversed: bool) -> Raw {
    if reversed {
        p.rotors.iter_mut().for_each(|r| r.spin = -r.spin);
    }
    let env = Environment {
        rho: 1.19,
        ..Environment::default()
    };
    let mut input = Inputs {
        motor_cmd: [0.3; 4],
        wind: [DVec3::ZERO; 5],
        env,
    };
    let mut s = State::new(&p, dvec3(0.0, 0.0, 50.0), DQuat::IDENTITY);
    let capture = DQuat::from_scaled_axis(tilt);
    let mut raw = Raw::default();
    let volts = f64::from(p.battery.cells) * p.ocv.at(1.0);
    for k in 0..12_000 {
        let t = f64::from(k) * 1e-3;
        s.battery.soc = 1.0;
        raw.pose.0.push(t);
        raw.pose
            .1
            .push((s.position - s.attitude * cg, s.attitude * capture));
        raw.gyro.0.push(t + OFFSET_S);
        raw.gyro.1.push(s.omega_body(&p));
        raw.voltage.0.push(t + OFFSET_S);
        raw.voltage.1.push(volts);
        let lean = dvec3(
            0.5 * (2.1 * t).sin(),
            0.6 * (1.3 * t).sin(),
            0.4 * (0.7 * t).sin(),
        );
        let gap = (s.attitude.inverse() * DQuat::from_scaled_axis(lean)).to_scaled_axis();
        let turn = (gap * 8.0 - s.omega_body(&p)) * dvec3(0.012, 0.012, 0.05);
        let lift = 0.3 + 0.1 * (3.0 * t).sin();
        input.motor_cmd = std::array::from_fn(|i| {
            let r = &p.rotors[i];
            let (x, y) = (r.pos_m[0].signum(), r.pos_m[1].signum());
            (lift + turn.x * y - turn.y * x - turn.z * r.spin).clamp(0.05, 1.0)
        });
        raw.command.0.push(t + OFFSET_S);
        raw.command.1.push(input.motor_cmd);
        step(&mut s, &p, &input, &World::empty(), 1e-3);
    }
    raw
}

#[test]
fn a_flight_of_our_own_model_is_read_back_without_error() {
    let tilt = dvec3(0.03, -0.02, 0.01);
    for reversed in [false, true] {
        let f = Flight::new("01a-essai", &recorded(tilt, reversed));
        assert!(
            (f.clock_offset - OFFSET_S).abs() < 1e-3,
            "horloge {}",
            f.clock_offset
        );
        assert!((f.tilt - tilt).length() < 2e-3, "bascule {}", f.tilt);
        assert_eq!(f.reversed, reversed);
        let score = Score::new(&f, &replay(&f, &Setup::new(drone())).six);
        let errors: [f64; 6] = std::array::from_fn(|i| score.percent(0, i));

        assert!(errors.iter().all(|e| *e < 1.0), "{errors:.2?}");
    }
}

/// Un journal fabriqué remplace gyro et commandes, à la même heure, sans toucher au recalage.
#[test]
fn another_log_keeps_the_clock_and_the_tilt() {
    let raw = recorded(dvec3(0.03, -0.02, 0.01), false);
    let f = Flight::new("01a-essai", &raw);
    let (zero, mut g) = (5.0, f.clone());
    let late = |t: &[f64]| t.iter().map(|t| t + zero).collect::<Vec<_>>();
    let doubled = raw.gyro.1.iter().map(|w| *w * 2.0).collect();
    let half = raw.command.1.iter().map(|u| u.map(|u| u / 2.0)).collect();
    g.relog(
        &(late(&raw.gyro.0), doubled),
        (late(&raw.command.0), half),
        zero,
    );
    assert_eq!((g.clock_offset, g.tilt), (f.clock_offset, f.tilt));
    let (u, v) = (f.commands(0.0), g.commands(0.0));
    for k in (1000..11_000).step_by(100) {
        assert!((g.rate[k] - f.rate[k] * 2.0).length() < 1e-9);
        assert!((v[k][0] - u[k][0] / 2.0).abs() < 1e-9);
    }
}

#[test]
fn the_fit_finds_a_changed_coefficient() {
    let f = Flight::new("01a-essai", &recorded(DVec3::ZERO, false));
    let truth = Setup::new(drone());
    let mut wrong = truth.clone();
    for (name, factor) in [("kf", 0.8), ("lambda", 1.5), ("ix", 1.3)] {
        wrong.set(name, factor * truth.get(name).unwrap()).unwrap();
    }
    let found = fit(&[&f], &wrong, &["kf", "lambda", "ix"], &[1.0; 6]).unwrap();
    for name in ["kf", "lambda", "ix"] {
        let ratio = found.get(name).unwrap() / truth.get(name).unwrap();
        assert!((ratio - 1.0).abs() < 0.04, "{name} : {ratio}");
    }
}

/// Centrage et masse n'appartiennent qu'au montage du vol, ici le grand circuit piloté.
#[test]
fn balance_and_mass_are_found_for_their_own_rig_only() {
    let (cg, load) = (dvec3(0.004, -0.003, 0.02), 1.03);
    let mut p = drone();
    for r in &mut p.rotors {
        r.pos_m = (DVec3::from_array(r.pos_m) - cg).to_array();
    }
    p.body.cop_m = (DVec3::from_array(p.body.cop_m) - cg).to_array();
    p.body.mass_kg *= load;
    let f = Flight::new("13p-essai", &recorded_by(p, cg, DVec3::ZERO, false));
    let error = |setup: &Setup, i| Score::new(&f, &replay(&f, setup).six).percent(0, i);

    let mut elsewhere = Setup::new(drone());
    for rig in [0, 1, 2] {
        (elsewhere.cg[rig], elsewhere.load[rig]) = (cg, load);
    }
    assert!(error(&elsewhere, 2) > 2.0 && error(&elsewhere, 4) > 20.0);

    let names = ["cgx3", "cgy3", "cgz3", "load3"];
    let found = fit(&[&f], &Setup::new(drone()), &names, &[1.0; 6]).unwrap();
    assert!((found.cg[3] - cg).length() < 5e-4, "{}", found.cg[3]);
    assert!((found.load[3] - load).abs() < 2e-3, "{}", found.load[3]);
    assert!((0..6).all(|i| error(&found, i) < 1.0));
}

/// La forme essayée agit sur le tangage, et J₀ très grand redonne kM constant.
#[test]
fn trial_hub_moment_joins_the_constant_one() {
    use drone_compare::replay::Hub;
    let f = Flight::new("01a-essai", &recorded(DVec3::ZERO, false));
    let pitch = |hub: Hub, j0: f64| {
        let mut setup = Setup::new(drone());
        (setup.hub, setup.j0) = (hub, j0);
        replay(&f, &setup).six[4].clone()
    };
    let gap = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max)
    };
    let constant = pitch(Hub::Constant, 0.8);
    // La borne à 1 rend les deux égales pour J < 0 ; ailleurs l'écart suit 1/J₀.
    assert!(gap(&constant, &pitch(Hub::Line, 1e9)) < 1e-6);
    assert!(gap(&constant, &pitch(Hub::Grid, 0.8)) < 1e-9);
    assert!(gap(&constant, &pitch(Hub::Line, 0.6)) > 0.1);
}

/// Prédire toujours la moyenne vaut 100 % de la variation, quel que soit le poids du drone.
#[test]
fn the_error_without_gravity_is_judged_against_the_variation() {
    let f = Flight::new("01a-essai", &recorded(DVec3::ZERO, false));
    let axis: Vec<f64> = (0..f.used.len())
        .filter(|k| f.used[*k])
        .map(|k| f.target[2][k])
        .collect();
    let mean = axis.iter().sum::<f64>() / axis.len() as f64;
    let mut six = f.target.clone();
    six[2].iter_mut().for_each(|x| *x = mean);
    let score = Score::new(&f, &six);
    assert!((score.swing_percent() - 100.0).abs() < 1e-6);
    assert!(score.percent(0, 2) < 50.0);
}

/// Boucle fermée : un contrôleur qui tient la rotation du vol retrouve ses commandes, et une
/// hélice centrée ailleurs se voit dans l'écart avant/arrière.
#[test]
fn a_closed_loop_finds_the_commands_of_the_flight() {
    use drone_compare::replay::fly;
    let f = Flight::new("01a-essai", &recorded(DVec3::ZERO, false));
    let real = f.commands(0.0);
    let lean = |u: &[f64; 4]| (u[1] + u[3] - u[0] - u[2]) / 2.0;
    let gap = |setup: &Setup| {
        let flown = fly(&f, setup, |k, w| {
            // Commande du vol, plus un rappel vers la rotation mesurée.
            let turn = (f.rate[k] - w) * dvec3(0.3, 0.3, 0.6);
            Ok(std::array::from_fn(|i| {
                let r = &setup.drone.rotors[i];
                let (x, y) = (r.pos_m[0].signum(), r.pos_m[1].signum());
                real[k][i] + turn.x * y - turn.y * x - turn.z * r.spin
            }))
        })
        .unwrap();
        let used: Vec<usize> = (0..f.used.len()).filter(|k| f.used[*k]).collect();
        let mean =
            |x: &dyn Fn(usize) -> f64| used.iter().map(|k| x(*k)).sum::<f64>() / used.len() as f64;
        let off = mean(&|k| (flown.rate[k] - f.rate[k]).length());
        (mean(&|k| lean(&flown.command[k]) - lean(&real[k])), off)
    };
    let (same, off) = gap(&Setup::new(drone()));
    assert!(same.abs() < 2e-3 && off < 0.05, "{same} {off}");
    let mut heavy_nose = Setup::new(drone());
    heavy_nose.cg[0].x = 0.004;
    let (more, off) = gap(&heavy_nose);
    assert!(more > 0.005 && off < 0.2, "{more} {off}");
}
