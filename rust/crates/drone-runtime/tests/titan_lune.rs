//! Titan et la Lune, noyau seul : les nombres du plan, et ce que le vide interdit.
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use drone_runtime::environment;
use glam::{DQuat, DVec3};
use weather::Planet;

const TITAN: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml");
const MOON: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/lune.toml");
const FAR: World = World::flat(-1e6);

fn drone() -> DroneParams {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    DroneParams::from_toml(text).unwrap()
}

fn on(planet: &str, p: &DroneParams) -> Environment {
    environment(Some(&Planet::from_toml(planet).unwrap()), p).unwrap()
}

fn input(motor_cmd: [f64; 4], env: &Environment) -> Inputs {
    Inputs {
        motor_cmd,
        wind: [DVec3::ZERO; 5],
        env: env.clone(),
    }
}

fn steps(seconds: f64) -> u32 {
    (seconds / SUBSTEP_S).round() as u32
}

#[test]
fn free_fall_on_each_world() {
    let p = drone();
    for (planet, g) in [(TITAN, 1.35), (MOON, 1.62)] {
        // Sans traînée, pour ne juger que la gravité.
        let env = Environment {
            rho: 0.0,
            ..on(planet, &p)
        };
        let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        for _ in 0..steps(1.0) {
            step(&mut s, &p, &input([0.0; 4], &env), &FAR, SUBSTEP_S);
        }
        assert!((s.position.z + 0.5 * g).abs() < 1e-9, "{}", s.position);
    }
}

#[test]
fn moon_gives_no_thrust() {
    let p = drone();
    let env = on(MOON, &p);
    let ground = World::flat(0.0);
    let mut s = State::on_ground(&p, DVec3::ZERO, 0.0);
    let start = s.position.z;
    for _ in 0..steps(5.0) {
        step(&mut s, &p, &input([1.0; 4], &env), &ground, SUBSTEP_S);
        assert!(s.is_finite());
        assert!(s.position.z - start < 1e-3, "{}", s.position);
    }
    assert!(s.omega[0] > 1000.0);
    // En l'air, plus aucun contact : la moindre poussée se verrait.
    let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
    for _ in 0..steps(5.0) {
        step(&mut s, &p, &input([1.0; 4], &env), &FAR, SUBSTEP_S);
        assert_eq!(s.specific_force, DVec3::ZERO);
    }
}

/// Dans le vide, lancer les hélices fait tourner le châssis à l'envers, et rien d'autre.
#[test]
fn moon_keeps_angular_momentum() {
    let p = drone();
    let env = on(MOON, &p);
    let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
    let mut biggest = 0.0_f64;
    for _ in 0..steps(2.0) {
        let command = [0.2, 0.6, 0.4, 0.3];
        step(&mut s, &p, &input(command, &env), &FAR, SUBSTEP_S);
        for (r, w) in p.rotors.iter().zip(s.omega) {
            biggest = biggest.max(r.j_kg_m2 * w);
        }
        assert!(s.angular_momentum.length() <= 1e-9 * biggest, "{s:?}");
    }
    assert!(s.omega_body(&p).z.abs() > 1.0, "{}", s.omega_body(&p));
}

/// Vol établi : accélération dans le monde, puis régime, d'un drone tenu à cette attitude et cette vitesse.
fn held(
    p: &DroneParams,
    env: &Environment,
    attitude: DQuat,
    velocity: DVec3,
    command: f64,
) -> (DVec3, f64) {
    let mut s = State::new(p, DVec3::ZERO, attitude);
    for _ in 0..steps(0.5) {
        (s.velocity, s.attitude) = (velocity, attitude);
        s.angular_momentum = DVec3::ZERO;
        step(&mut s, p, &input([command; 4], env), &FAR, SUBSTEP_S);
    }
    let a = attitude * s.specific_force - DVec3::Z * env.gravity;
    (a, s.omega[0])
}

/// Où `f`, croissante, devient positive.
fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..25 {
        let middle = 0.5 * (low + high);
        if f(middle) < 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// Tableau du plan, calculé à part avant ce code.
#[test]
fn titan_five_inch_table() {
    let p = drone();
    let titan = on(TITAN, &p);
    let near = |name: &str, found: f64, plan: f64| {
        println!("{name} : {found:.4} pour {plan}");
        assert!(
            (found / plan - 1.0).abs() < 0.03,
            "{name} : {found}, {plan}"
        );
    };
    // Commande et régime en stationnaire, puissance, poussée/poids à 5,5 %, à 25 %, vitesse à 15°.
    let earth = [0.2514, 1062.6, 84.46, 0.0452, 0.990, 6.27];
    let far = [0.04998, 187.8, 2.055, 1.231, 18.84, 1.108];
    for (name, env, plan) in [
        ("Terre", Environment::default(), earth),
        ("Titan", titan.clone(), far),
    ] {
        let still = |c| held(&p, &env, DQuat::IDENTITY, DVec3::ZERO, c);
        let share = |c| 1.0 + still(c).0.z / env.gravity;
        let command = root(0.0, 1.0, |c| still(c).0.z);
        let omega = still(command).1;
        let power = 4.0 * env.rho / p.rho_ref * p.rotors[0].prop.kq * omega.powi(3);
        near(&format!("{name}, commande"), command, plan[0]);
        near(&format!("{name}, régime"), omega, plan[1]);
        near(&format!("{name}, puissance"), power, plan[2]);
        near(&format!("{name}, à 5,5 %"), share(0.055), plan[3]);
        near(&format!("{name}, à 25 %"), share(0.25), plan[4]);
        let lean = DQuat::from_rotation_y(15.0_f64.to_radians());
        let speed = root(0.0, 30.0, |v| {
            let at = |c| held(&p, &env, lean, DVec3::X * v, c).0;
            -at(root(0.0, 1.0, |c| at(c).z)).x
        });
        near(&format!("{name}, vitesse à 15°"), speed, plan[5]);
    }
    let low = held(&p, &titan, DQuat::IDENTITY, DVec3::ZERO, 0.03).0.z;
    near("Titan, à 3 %", 1.0 + low / titan.gravity, 0.2926);
}
