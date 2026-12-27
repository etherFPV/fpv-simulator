mod common;

use common::Build;
use drone_calc::{Profile, endurance, flight_time, steady};
use drone_core::{Environment, Inputs, State, World, step};
use drone_params::DroneParams;
use drone_power::Air;
use glam::{DQuat, DVec3};

const DT: f64 = 2.5e-4;

macro_rules! shipped {
    ($name:literal) => {
        DroneParams::from_toml(include_str!(concat!(
            "../../../../extensions/etherfpv.base/data/drones/",
            $name,
            "/physics.toml"
        )))
        .unwrap()
    };
}

fn still(s: &mut State, p: &DroneParams, cmd: f64, world: &World) {
    s.velocity = DVec3::ZERO;
    s.attitude = DQuat::IDENTITY;
    s.angular_momentum = DVec3::ZERO;
    let input = Inputs {
        motor_cmd: [cmd; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    };
    step(s, p, &input, world, DT);
}

/// Loin du sol : le monde vide ne le touche jamais.
fn flying(p: &DroneParams) -> (State, World) {
    let s = State::new(p, DVec3::Z * 100.0, DQuat::IDENTITY);
    (s, World::empty())
}

#[test]
fn steady_matches_core() {
    for p in [
        shipped!("whoop-65-1s"),
        shipped!("5inch-6s"),
        shipped!("reference-5inch-6s"),
    ] {
        let weight = p.body.mass_kg * Environment::default().gravity;
        let e = steady(&p, &Air::default(), weight, 0.6).unwrap();
        let (mut s, world) = flying(&p);
        // Dix secondes à charge tenue : la chute lente de tension s'établit.
        for _ in 0..40_000 {
            s.battery.soc = 0.6;
            still(&mut s, &p, e.command, &world);
        }
        let near = |v: f64, r: f64| assert!((v / r - 1.0).abs() < 5e-3, "{v} au lieu de {r}");
        near(e.omega, s.omega[0]);
        near(e.bus_a, s.current);
        near(s.specific_force.z, Environment::default().gravity);
    }
}

/// Vol de `profile` dans le noyau, corps tenu immobile, jusqu'à la règle d'arrêt.
fn flown(p: &DroneParams, profile: Profile) -> f64 {
    let weight = p.body.mass_kg * Environment::default().gravity;
    let (mut s, world) = flying(p);
    let (mut t, mut low) = (0.0, 0.0);
    loop {
        for &(share, ratio) in profile.table() {
            // Commande revue à chaque tranche, comme le ferait un pilote.
            let at = |soc| steady(p, &Air::default(), ratio * weight, soc);
            let cmd = at(s.battery.soc).map_or(1.0, |e| e.command);
            for _ in 0..(4.0 * share / DT) as usize {
                still(&mut s, p, cmd, &world);
                t += DT;
                low += (s.battery.cell_voltage(p) - low) * DT / 5.0f64.min(t);
                if s.battery.soc <= 0.2 || (t > 5.0 && low < 3.3) {
                    return t;
                }
            }
        }
    }
}

#[test]
fn endurance_matches_core() {
    let mut p = shipped!("5inch-6s");
    p.battery.capacity_c = 0.3 * 3600.0;
    for (profile, limit) in [(Profile::Hover, 0.03), (Profile::Freestyle, 0.05)] {
        let (calc, core) = (
            flight_time(&p, &Air::default(), profile),
            flown(&p, profile),
        );
        let gap = calc / core - 1.0;
        assert!(gap.abs() < limit, "{profile:?} : {calc} s, noyau {core} s");
    }
}

#[test]
fn range_is_ordered_and_stable() {
    let mut p = Build::generic().physics().params;
    let range = |p: &DroneParams, f| endurance(p, &Air::default(), f, [7; 32]);
    let mut widths = vec![];
    for f in Profile::ALL {
        let r = range(&p, f);
        assert!(
            0.0 < r.p05 && r.p05 < r.p50 && r.p50 < r.p95,
            "{f:?} : {r:?}"
        );
        assert_eq!(r, range(&p, f));
        widths.push((r.p95 - r.p05) / r.p50);
    }
    for v in p.provenance.values_mut() {
        v.sigma *= 2.0;
    }
    for (f, before) in Profile::ALL.into_iter().zip(widths) {
        let r = range(&p, f);
        assert!((r.p95 - r.p05) / r.p50 > 1.3 * before, "{f:?}");
    }
}

#[test]
fn more_capacity_is_not_free() {
    let time = |ah: f64| {
        let mut b = Build::generic();
        b.set("battery/generic", "capacity_ah", ah);
        b.part("battery/generic").params.remove("mass_kg");
        flight_time(&b.physics().params, &Air::default(), Profile::Hover)
    };
    let (small, big) = (time(1.1), time(2.2));
    assert!(small < big && big < 2.0 * small, "{small} s puis {big} s");
}

#[test]
fn profiles_carry_the_weight() {
    let p = Build::generic().physics().params;
    let mut last = f64::INFINITY;
    for f in Profile::ALL {
        let time: f64 = f.table().iter().map(|s| s.0).sum();
        let lift: f64 = f.table().iter().map(|(t, r)| t * r).sum();
        assert!((time - 1.0).abs() < 1e-9);
        // La part verticale de la poussée porte le poids en moyenne.
        assert!(lift >= 1.0, "{f:?} : {lift}");
        let t = flight_time(&p, &Air::default(), f);
        assert!(t < last, "{f:?} : {t} s");
        last = t;
    }
}

#[test]
fn every_uncertainty_counts() {
    let base = Build::generic().physics().params;
    for field in [
        "body.mass_kg",
        "battery.capacity_c",
        "battery.r0_ohm",
        "battery.r1_ohm",
        "battery.electronics_w",
        "motor.a.kv_rad_s_v",
        "motor.a.r_eff_ohm",
        "motor.a.i0_a",
        "prop.a.kf_n_s2",
        "prop.a.kq_n_m_s2",
    ] {
        let mut p = base.clone();
        p.provenance.values_mut().for_each(|v| v.sigma = 0.0);
        p.provenance.get_mut(field).unwrap().sigma = 0.3;
        // Le stationnaire n'a pas d'incertitude de pilotage.
        let r = endurance(&p, &Air::default(), Profile::Hover, [7; 32]);
        assert!(r.p95 > r.p05, "{field} : {r:?}");
    }
}
