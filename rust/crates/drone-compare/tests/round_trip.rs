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
    let mut p = drone();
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
        raw.pose.1.push((s.position, s.attitude * capture));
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
