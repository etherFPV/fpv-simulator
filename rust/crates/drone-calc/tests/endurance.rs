mod common;

use common::Build;
use drone_calc::{
    Profile, endurance, flight_time, full_throttle, held, hover_range, level_throttle, pull, steady,
};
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

fn seconds(p: &DroneParams, profile: Profile) -> f64 {
    flight_time(p, &Air::default(), profile).unwrap()
}

#[test]
fn endurance_matches_core() {
    let mut p = shipped!("5inch-6s");
    p.battery.capacity_c = 0.3 * 3600.0;
    for (profile, limit) in [(Profile::Hover, 0.03), (Profile::Freestyle, 0.05)] {
        let (calc, core) = (seconds(&p, profile), flown(&p, profile));
        let gap = calc / core - 1.0;
        assert!(gap.abs() < limit, "{profile:?} : {calc} s, noyau {core} s");
    }
}

#[test]
fn range_is_ordered_and_stable() {
    let mut p = Build::generic().physics().params;
    let range = |p: &DroneParams, f| endurance(p, &Air::default(), f, [7; 32]).unwrap();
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
        seconds(&b.physics().params, Profile::Hover)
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
        let t = seconds(&p, f);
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
        let r = endurance(&p, &Air::default(), Profile::Hover, [7; 32]).unwrap();
        assert!(r.p95 > r.p05, "{field} : {r:?}");
    }
}

/// Batterie très résistante : la tension arrête le vol bien avant la capacité.
#[test]
fn low_voltage_stops_the_flight() {
    let mut p = shipped!("5inch-6s");
    p.battery.capacity_c = 0.3 * 3600.0;
    let easy = seconds(&p, Profile::Hover);
    p.battery.r1_ohm = 0.4;
    let (calc, core) = (seconds(&p, Profile::Hover), flown(&p, Profile::Hover));
    assert!(calc < 0.8 * easy, "{calc} s contre {easy} s");
    assert!((calc / core - 1.0).abs() < 0.05, "{calc} s, noyau {core} s");
}

/// Un drone lourd ne peut pas suivre le profil de course : il vole à son plein gaz.
#[test]
fn a_heavy_drone_flies_at_full_throttle_at_most() {
    let mut p = shipped!("5inch-6s");
    p.battery.capacity_c = 0.3 * 3600.0;
    p.body.mass_kg *= 3.0;
    let (calc, core) = (seconds(&p, Profile::Race), flown(&p, Profile::Race));
    assert!((calc / core - 1.0).abs() < 0.1, "{calc} s, noyau {core} s");
}

#[test]
fn too_heavy_never_flies() {
    let mut p = Build::generic().physics().params;
    p.body.mass_kg *= 20.0;
    let air = Air::default();
    for f in Profile::ALL {
        assert_eq!(flight_time(&p, &air, f), None);
        assert_eq!(endurance(&p, &air, f, [7; 32]), None);
    }
    assert_eq!(hover_range(&p, &air, 0.5, [7; 32]), None);
}

#[test]
fn the_current_limit_counts() {
    let mut p = shipped!("5inch-6s");
    let air = Air::default();
    let weight = p.body.mass_kg * Environment::default().gravity;
    assert!(steady(&p, &air, weight, 1.0).is_some());
    let free = full_throttle(&p, &air, false);
    for r in &mut p.rotors {
        r.motor.i_drive_max_a = 1.5;
    }
    let limited = full_throttle(&p, &air, true);
    assert!((limited.motor_a - 1.5).abs() < 1e-9 && free.motor_a > 30.0);
    // 1,5 A par moteur ne portent pas ce drone, même à faible commande.
    assert!(limited.thrust_n < weight);
    assert_eq!(steady(&p, &air, weight, 1.0), None);
    assert_eq!(flight_time(&p, &air, Profile::Hover), None);
}

/// Repères relus sur les quatre vols de calage du circuit : moyennes de T/P et de (T/P)^1,5.
#[test]
fn race_profile_is_the_measured_one() {
    let mean = |power: f64| -> f64 {
        let table = Profile::Race.table();
        table.iter().map(|(t, r)| t * r.powf(power)).sum()
    };
    assert!((mean(1.0) / 2.84 - 1.0).abs() < 0.01, "{}", mean(1.0));
    assert!((mean(1.5) / 5.19 - 1.0).abs() < 0.02, "{}", mean(1.5));
}

#[test]
fn hover_range_covers_the_uncertainties() {
    let base = Build::generic().physics().params;
    let air = Air::default();
    let weight = base.body.mass_kg * Environment::default().gravity;
    let calc = steady(&base, &air, weight, 0.5).unwrap().command;
    for field in ["body.mass_kg", "motor.a.kv_rad_s_v", "prop.a.kf_n_s2"] {
        let mut p = base.clone();
        p.provenance.values_mut().for_each(|v| v.sigma = 0.0);
        p.provenance.get_mut(field).unwrap().sigma = 0.07;
        let [low, high] = hover_range(&p, &air, 0.5, [7; 32]).unwrap();
        assert!(
            low < 0.98 * calc && 1.02 * calc < high,
            "{field} : {low} à {high}"
        );
    }
}

/// Même règle quand c'est l'ESC qui bride : le profil de course devient un plein gaz bridé.
#[test]
fn a_limited_esc_flies_at_its_limit() {
    let mut p = shipped!("5inch-6s");
    p.battery.capacity_c = 0.3 * 3600.0;
    for r in &mut p.rotors {
        r.motor.i_drive_max_a = 8.0;
    }
    let (calc, core) = (seconds(&p, Profile::Race), flown(&p, Profile::Race));
    assert!((calc / core - 1.0).abs() < 0.1, "{calc} s, noyau {core} s");
}

/// Assez de poussée batterie pleine, plus à mi-charge : le vol s'arrête entre les deux.
#[test]
fn the_flight_stops_when_hover_fails() {
    let mut p = shipped!("5inch-6s");
    let air = Air::default();
    let holds = |p: &DroneParams, soc| {
        steady(
            p,
            &air,
            p.body.mass_kg * Environment::default().gravity,
            soc,
        )
        .is_some()
    };
    while holds(&p, 0.6) {
        p.body.mass_kg *= 1.01;
    }
    assert!(holds(&p, 1.0));
    let weight = p.body.mass_kg * Environment::default().gravity;
    let current = steady(&p, &air, weight, 1.0).unwrap().bus_a;
    let used = seconds(&p, Profile::Hover) * current / p.battery.capacity_c;
    assert!((0.05..0.55).contains(&used), "{used} de la batterie");
}

/// Plein gaz de `seconds` dans le noyau depuis l'état `s`, corps tenu droit ; le contrôleur, ici, cherche les
/// commandes qui annulent les couples. Rend l'état final.
fn climb(p: &DroneParams, mut s: State, seconds: f64) -> State {
    let world = World::empty();
    let mut cmd = [1.0; 4];
    for _ in 0..(seconds / DT) as usize {
        s.attitude = DQuat::IDENTITY;
        s.angular_momentum = DVec3::ZERO;
        let input = Inputs {
            motor_cmd: cmd,
            wind: [DVec3::ZERO; 5],
            env: Environment::default(),
        };
        step(&mut s, p, &input, &world, DT);
        let turn = s.angular_accel;
        for (c, r) in cmd.iter_mut().zip(&p.rotors) {
            let [x, y, _] = r.pos_m;
            // Pousser plus tourne vers +y·x̂, −x·ŷ et, par réaction, −spin·ẑ.
            *c -= 2e-6 * (turn.x * y.signum() - turn.y * x.signum() - turn.z * r.spin);
        }
        let most = cmd.iter().copied().fold(0.0, f64::max);
        cmd = cmd.map(|c| (c / most).clamp(0.0, 1.0));
    }
    s
}

#[test]
fn an_offset_load_slows_the_light_side() {
    let mut p = shipped!("5inch-6s");
    let air = Air::default();
    let source = f64::from(p.battery.cells) * p.ocv.at(1.0);
    let even = level_throttle(&p, &air, source, 0.0).unwrap();
    let full = full_throttle(&p, &air, true);
    assert!((even.bus_a / full.bus_a - 1.0).abs() < 1e-6, "{even:?}");
    // Centre de gravité 8 mm en avant.
    for r in &mut p.rotors {
        r.pos_m[0] -= 0.008;
    }
    let level = level_throttle(&p, &air, source, 0.0).unwrap();
    assert!(level.bus_a < 0.93 * full.bus_a, "{level:?} contre {full:?}");
    // Le noyau, 0,3 s après : même courant, à la montée près.
    let s = climb(&p, flying(&p).0, 0.3);
    let moving = level_throttle(&p, &air, source, s.velocity.z).unwrap();
    let gap = moving.bus_a / s.current - 1.0;
    assert!(gap.abs() < 0.04, "{moving:?} contre {} A", s.current);
    assert!(s.omega[0] < 0.96 * s.omega[1], "{:?}", s.omega);
    // Hors des quatre rotors, rien ne l'équilibre.
    for r in &mut p.rotors {
        r.pos_m[0] -= 0.1;
    }
    assert_eq!(level_throttle(&p, &air, source, 0.0), None);
}

/// Batterie entamée par le début du vol, drone léger ou lourd : le calcul reste dans les écarts
/// permis au vol automatique, et une traînée × 20 en sort.
#[test]
fn pull_matches_core_on_a_used_battery() {
    const CHARGE: f64 = 0.87;
    let air = Air::default();
    for mass in [0.7, 1.0, 1.45] {
        let mut p = shipped!("5inch-6s");
        p.body.mass_kg = mass;
        let hover = steady(&p, &air, mass * 9.80665, CHARGE).unwrap().command;
        let (mut s, world) = flying(&p);
        s.battery.soc = CHARGE;
        for _ in 0..20_000 {
            s.battery.soc = CHARGE;
            still(&mut s, &p, hover, &world);
        }
        let calc = pull(&p, &air, CHARGE).unwrap();
        let (early, late) = (climb(&p, s, 0.2), climb(&p, s, 1.0));
        for (name, core, calc, allowed) in [
            ("régime", early.omega[0], calc.omega, 0.08),
            ("courant", early.current, calc.bus_a, 0.20),
            ("tension", early.battery.vb, calc.volt, 0.04),
            ("montée", late.velocity.z, calc.climb, 0.15),
        ] {
            let gap = core / calc - 1.0;
            println!(
                "{mass} kg, {name} : {core:.2} pour {calc:.2}, {:+.1} %",
                100.0 * gap
            );
            assert!(
                gap.abs() < allowed,
                "{mass} kg, {name} : {core} pour {calc}"
            );
        }
        p.body.cda_m2 = p.body.cda_m2.map(|c| 20.0 * c);
        let slow = climb(&p, s, 1.0).velocity.z;
        assert!(slow < 0.85 * calc.climb, "{mass} kg, freiné : {slow}");
        let braked = pull(&p, &air, CHARGE).unwrap().climb;
        assert!((slow / braked - 1.0).abs() < 0.15, "{slow} pour {braked}");
    }
}

/// Aux commandes calculées, un drone décalé dans le noyau tient sa hauteur sans tourner.
#[test]
fn held_balances_an_offset_drone_in_core() {
    const CHARGE: f64 = 0.9;
    let mut p = shipped!("5inch-6s");
    for r in &mut p.rotors {
        r.pos_m[0] -= 0.010;
        r.pos_m[1] += 0.005;
    }
    let calc = held(&p, &Air::default(), CHARGE).unwrap();
    let spread =
        |v: [f64; 4]| v.into_iter().fold(0.0, f64::max) / v.into_iter().fold(9e9, f64::min);
    assert!(spread(calc.omega) > 1.08, "{calc:?}");
    let (mut s, world) = flying(&p);
    for _ in 0..40_000 {
        s.battery.soc = CHARGE;
        s.velocity = DVec3::ZERO;
        s.attitude = DQuat::IDENTITY;
        s.angular_momentum = DVec3::ZERO;
        let input = Inputs {
            motor_cmd: calc.command,
            wind: [DVec3::ZERO; 5],
            env: Environment::default(),
        };
        step(&mut s, &p, &input, &world, DT);
    }
    let near = |v: f64, r: f64| assert!((v / r - 1.0).abs() < 5e-3, "{v} au lieu de {r}");
    for (calc, core) in calc.omega.into_iter().zip(s.omega) {
        near(calc, core);
    }
    near(calc.bus_a, s.current);
    near(calc.volt, s.battery.vb);
    near(s.specific_force.z, Environment::default().gravity);
    // Un gramme de déséquilibre au bout d'un bras donne déjà environ 0,4 rad/s².
    assert!(s.angular_accel.length() < 1.0, "{}", s.angular_accel);
}
