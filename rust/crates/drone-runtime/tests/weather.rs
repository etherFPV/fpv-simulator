//! Le vent de la météo agit sur le drone, et seulement comme prévu.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{ARM_CHANNEL, Level, Phase, Pose, Sim, SimConfig, TickInput, Weather};
use glam::{DQuat, DVec3, dvec3};
use std::sync::Arc;
use weather::{Fall, Precipitation, Scenario, Setup, Sun};

mod energie;

fn scenario(id: &str) -> Scenario {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../extensions/etherfpv.base/data/weather"
    );
    Scenario::from_toml(&std::fs::read_to_string(format!("{dir}/{id}.toml")).unwrap()).unwrap()
}

fn weather(scenario: Scenario) -> Option<Arc<Weather>> {
    let setup = Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: 0.0,
    };
    Some(Arc::new(Weather::new(setup).unwrap()))
}

fn sim(damage: Level) -> Sim {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    Sim::new(SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.5,
        },
        seed: 42,
        damage,
    })
}

fn input(command: f32) -> TickInput {
    TickInput {
        motors: Some([command; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    }
}

/// Soleil, nuages et pluie ne sont que de l'image.
#[test]
fn sun_and_clouds_never_change_the_flight() {
    let fly = |s: Scenario| {
        let mut sim = sim(Level::Simplified);
        sim.set_weather(weather(s)).unwrap();
        let start = State::new(sim.params(), 5.0 * DVec3::Z, DQuat::from_rotation_x(0.3));
        sim.set_state(start);
        for _ in 0..3_000 {
            sim.advance(&input(0.3));
        }
        (*sim.state(), *sim.wind())
    };
    let without = scenario("rafales");
    assert!(without.sun.is_none() && without.cloud_cover.is_none());
    let mut with = without.clone();
    with.sun = Some(Sun {
        elevation_deg: 5.0,
        azimuth_deg: 270.0,
    });
    with.cloud_cover = Some(1.0);
    with.precipitation = Some(Precipitation {
        kind: Fall::Rain,
        rate_mm_h: 50.0,
    });
    with.visibility_m = 1_000.0;
    assert_eq!(fly(with), fly(without));
}

/// Dix secondes de rebonds, hélices abîmées comprises.
#[test]
fn calm_weather_flies_like_none() {
    let fly = |w: Option<Arc<Weather>>| {
        let mut sim = sim(Level::Simplified);
        sim.set_weather(w).unwrap();
        let start = State::new(sim.params(), 3.0 * DVec3::Z, DQuat::from_rotation_x(1.4));
        sim.set_state(start);
        for k in 0..10_000 {
            let c = if k % 1_000 < 400 { 0.6 } else { 0.0 };
            sim.advance(&input(c));
        }
        assert!((0..4).any(|r| sim.damage().thrust_left(r) < 1.0));
        *sim.state()
    };
    let none = fly(None);
    assert_eq!(fly(weather(scenario("calme"))), none);
    assert_ne!(fly(weather(scenario("brise"))), none);
}

#[test]
fn each_propeller_gets_the_wind_at_its_place() {
    let mut sim = sim(Level::Off);
    let w = weather(scenario("venteux")).unwrap();
    sim.set_weather(Some(w.clone())).unwrap();
    let turn = DQuat::from_rotation_z(0.7) * DQuat::from_rotation_x(40f64.to_radians());
    let place = dvec3(12.0, -5.0, 6.0);
    sim.set_state(State::new(sim.params(), place, turn));
    sim.advance(&input(0.0));
    let rotors = sim.params().rotors.iter().map(|r| r.pos_m);
    let places = rotors.chain([sim.params().body.cop_m]);
    for (i, r) in places.enumerate() {
        let expected = w.wind(0, place + turn * DVec3::from_array(r));
        assert_eq!(sim.wind()[i], expected, "point {i}");
    }
    assert!((sim.wind()[0] - sim.wind()[3]).length() > 0.01);
}

/// Emporté par un vent constant, sans gravité ni moteur : la vitesse suit la formule exacte.
#[test]
fn drag_follows_the_formula() {
    let mut s = scenario("venteux");
    (s.gust_mps, s.turbulence, s.wind_from_deg) = (s.wind_mps, 0.0, 270.0);
    let wind = s.wind_mps;
    let mut sim = sim(Level::Off);
    let weightless = Environment {
        gravity: 0.0,
        ..Environment::default()
    };
    sim.set_environment(weightless, DVec3::ZERO).unwrap();
    sim.set_weather(weather(s)).unwrap();
    let start = State::new(sim.params(), 10.0 * DVec3::Z, DQuat::IDENTITY);
    sim.set_state(start);
    for _ in 0..5_000 {
        sim.advance(&input(0.0));
    }
    let body = &sim.params().body;
    let left = wind / (1.0 + 1.225 * body.cda_m2[0] * wind * 5.0 / (2.0 * body.mass_kg));
    let got = wind - sim.state().velocity.x;
    assert!(left < 0.95 * wind);
    assert!((got / left - 1.0).abs() < 1e-3, "{got} m/s, attendu {left}");
}

/// Il repart de zéro au départ, pour y retrouver les mêmes rafales ; ailleurs, l'épreuve continue.
#[test]
fn weather_time_only_runs_in_flight() {
    let mut sim = sim(Level::Off);
    sim.set_weather(weather(scenario("rafales"))).unwrap();
    let silent = TickInput {
        motors: None,
        ..input(0.0)
    };
    let mut flown = 0;
    let mut run = |sim: &mut Sim, i: &TickInput, n: usize| {
        for _ in 0..n {
            sim.advance(i);
            flown += u64::from(sim.phase() == Phase::Flying);
        }
        assert_eq!(sim.weather_steps(), flown, "{:?}", sim.phase());
    };
    run(&mut sim, &silent, 300);
    assert_eq!((sim.phase(), sim.weather_steps()), (Phase::Starting, 0));
    run(&mut sim, &input(0.0), 500);
    let before = sim.wind()[4];
    sim.set_paused(true);
    run(&mut sim, &input(0.0), 1_000);
    sim.set_paused(false);
    run(&mut sim, &input(0.0), 1);
    // Aucun saut à la reprise.
    assert!((sim.wind()[4] - before).length() < 0.05);
    run(&mut sim, &silent, 1_000);
    assert_eq!(sim.phase(), Phase::Frozen);
    run(&mut sim, &input(0.0), 100);
    let start = sim.config().start;
    sim.reset_to(start);
    run(&mut sim, &input(0.0), 100);
    assert!(sim.weather_steps() > 0);
    sim.reset();
    (0..100).for_each(|_| {
        sim.advance(&input(0.0));
    });
    assert_eq!((sim.phase(), sim.weather_steps()), (Phase::Respawning, 0));
}

#[test]
fn weather_changes_only_when_disarmed_and_can_be_removed() {
    let mut sim = sim(Level::Off);
    let uniform = dvec3(1.0, 2.0, 0.0);
    sim.set_environment(Environment::default(), uniform)
        .unwrap();
    sim.set_weather(weather(scenario("venteux"))).unwrap();
    // Le vent uniforme reste ce qui est demandé : le journal ne note jamais une rafale.
    sim.advance(&input(0.0));
    assert_eq!(sim.environment().1, uniform);
    assert_ne!(sim.wind()[0], uniform);
    let mut armed = input(0.0);
    armed.rc.as_mut().unwrap()[ARM_CHANNEL] = 2000;
    sim.advance(&armed);
    assert!(sim.set_weather(None).is_err() && sim.weather().is_some());
    sim.advance(&input(0.0));
    sim.set_weather(None).unwrap();
    sim.advance(&input(0.0));
    assert_eq!(sim.wind(), &[uniform; 5]);
    // Une météo nouvelle repart de zéro, un autre milieu la retire.
    sim.set_weather(weather(scenario("venteux"))).unwrap();
    assert_eq!(sim.weather_steps(), 0);
    sim.set_environment(Environment::default(), DVec3::ZERO)
        .unwrap();
    assert!(sim.weather().is_none());
}

/// À même régime, la poussée suit la densité ; un autre monde garde son air.
#[test]
fn cold_air_carries_more() {
    let thrust = |id: &str, gravity: f64| {
        let mut sim = sim(Level::Off);
        let env = Environment {
            gravity,
            ..Environment::default()
        };
        sim.set_environment(env, DVec3::ZERO).unwrap();
        let mut s = scenario(id);
        (s.wind_mps, s.gust_mps) = (0.0, 0.0);
        let rho = weather::air(&s.air.unwrap()).0;
        sim.set_weather(weather(s)).unwrap();
        let mut start = State::new(sim.params(), 50.0 * DVec3::Z, DQuat::IDENTITY);
        start.omega = [1000.0; 4];
        sim.set_state(start);
        sim.advance(&input(0.2));
        let s = sim.state();
        (s.specific_force.z / s.omega[0].powi(2), rho)
    };
    let earth = Environment::default().gravity;
    let (cold, hot) = (thrust("hiver", earth), thrust("canicule", earth));
    assert!(cold.1 / hot.1 > 1.1);
    let gap = (cold.0 / hot.0) / (cold.1 / hot.1) - 1.0;
    assert!(gap.abs() < 0.01, "{gap}");
    let (a, b) = (thrust("hiver", 3.7), thrust("canicule", 3.7));
    assert!((a.0 / b.0 - 1.0).abs() < 1e-3);
}

/// Position NaN : le drone revient au départ et le vol continue sous le même vent.
#[test]
fn a_lost_position_does_not_spread_through_the_wind() {
    let mut sim = sim(Level::Off);
    sim.set_weather(weather(scenario("rafales"))).unwrap();
    for bad in [f64::NAN, f64::INFINITY] {
        let mut s = *sim.state();
        s.position.x = bad;
        sim.set_state(s);
        assert!(sim.advance(&input(0.0)).unstable);
        for _ in 0..3_000 {
            let out = sim.advance(&input(0.0));
            assert!(!out.unstable && sim.wind().iter().all(|w| w.is_finite()));
        }
    }
}

/// Vent fort, réglage réaliste : une hélice entière perdue et une pale ébréchée.
fn broken_in_a_gale(height: f64) -> Sim {
    let mut gale = scenario("rafales");
    (gale.wind_mps, gale.gust_mps) = (12.0, 18.0);
    (gale.gust_interval_s, gale.gust_length_m) = (6.0, 20.0);
    let mut sim = sim(Level::Realistic);
    sim.set_weather(weather(gale)).unwrap();
    let mut start = State::new(sim.params(), height * DVec3::Z, DQuat::from_rotation_x(0.2));
    start.omega = [1063.0; 4];
    start.set_omega_body(sim.params(), DVec3::ZERO);
    sim.set_state(start);
    (0..3).for_each(|blade| sim.wear_blade(1, blade, 1.0));
    sim.wear_blade(2, 0, 0.3);
    sim
}

/// Reprise à chaque moment d'un vol dans les rafales, hélice perdue et balourd, jusqu'au choc
/// au sol : la suite est identique au bit près.
#[test]
fn a_broken_drone_in_a_gust_survives_every_checkpoint() {
    let mut sim = broken_in_a_gale(3.0);
    let mut points = vec![];
    let (mut calmest, mut strongest) = (f64::MAX, 0.0_f64);
    let mut hurt = 0;
    for k in 0..2_000 {
        if k % 40 == 0 {
            points.push((k, sim.checkpoint()));
        }
        hurt += usize::from(sim.advance(&input(0.3)).damage.iter().any(Option::is_some));
        let wind = sim.wind()[4].length();
        (calmest, strongest) = (calmest.min(wind), strongest.max(wind));
    }
    // L'essai vaut quelque chose : une rafale est passée, et le sol a cassé autre chose.
    assert!(
        strongest - calmest > 4.0 && hurt > 0,
        "{calmest} {strongest} {hurt}"
    );
    let end = sim.checkpoint();
    for (from, point) in points {
        // Un drone neuf, avec la même météo : le point de reprise apporte le reste.
        let mut again = self::sim(Level::Realistic);
        again.set_weather(sim.weather().cloned()).unwrap();
        again.restore(&point);
        assert_eq!(again.weather_steps(), from);
        (from..2_000).for_each(|_| {
            again.advance(&input(0.3));
        });
        assert!(again.checkpoint() == end, "reprise au pas {from}");
    }
}

/// Énergie dans le repère d'un air qui avance à `wind`, rotors compris.
fn energy_in_the_air(sim: &Sim, wind: DVec3) -> f64 {
    let (s, p) = (sim.state(), sim.worn());
    let w = s.omega_body(p);
    let inertia = glam::DMat3::from_cols_array_2d(&p.body.inertia_kg_m2);
    let rotors = p.rotors.iter().zip(&s.omega);
    p.body.mass_kg * (0.5 * (s.velocity - wind).length_squared() + 9.80665 * s.position.z)
        + 0.5 * w.dot(inertia * w)
        + rotors.map(|(r, w)| 0.5 * r.j_kg_m2 * w * w).sum::<f64>()
        + energie::unbalance_energy(sim, wind)
}

/// Moteurs coupés, l'air est la seule force avec le poids : vu de l'air, il ne fait que freiner.
/// Vent uniforme, sans contact, une hélice perdue et une pale ébréchée.
#[test]
fn the_wind_never_gives_energy_seen_from_the_air() {
    let wind = dvec3(12.0, -5.0, 0.0);
    for (roll, speed, spin, turn) in [
        (0.0, DVec3::ZERO, 1063.0, DVec3::ZERO),
        (1.2, dvec3(-15.0, 0.0, 0.0), 1800.0, dvec3(0.0, 5.0, 2.0)),
        (3.0, dvec3(0.0, 10.0, -8.0), 0.0, dvec3(8.0, 0.0, 0.0)),
        (-0.6, dvec3(20.0, -5.0, 6.0), 600.0, dvec3(0.0, 0.0, 15.0)),
    ] {
        let mut sim = sim(Level::Realistic);
        sim.set_environment(Environment::default(), wind).unwrap();
        let mut s = State::new(sim.params(), 200.0 * DVec3::Z, DQuat::from_rotation_x(roll));
        (s.velocity, s.omega) = (speed, [spin; 4]);
        s.set_omega_body(sim.params(), turn);
        sim.set_state(s);
        (0..3).for_each(|blade| sim.wear_blade(1, blade, 1.0));
        sim.wear_blade(2, 0, 0.3);
        // Un premier pas : la quantité de mouvement du balourd n'est connue qu'ensuite.
        sim.advance(&input(0.0));
        // Ce que le poids donne en hauteur est compté : seul l'air peut changer ce total.
        let mut last = energy_in_the_air(&sim, wind);
        let start = last;
        for k in 0..2_000 {
            sim.advance(&input(0.0));
            let now = energy_in_the_air(&sim, wind);
            assert!(now <= last, "pas {k}, roulis {roll} : {last} → {now} J");
            last = now;
        }
        assert!(
            last < start - 1.0,
            "l'air n'a rien freiné : {start} → {last} J"
        );
    }
}

/// Moteurs en marche dans la tempête, hélice perdue : tout reste fini et borné, choc compris.
#[test]
fn a_lost_propeller_in_a_gale_stays_finite() {
    let mut sim = broken_in_a_gale(20.0);
    for k in 0..6_000 {
        let out = sim.advance(&input(0.5));
        let s = sim.state();
        let sane = s.velocity.length() < 60.0 && s.omega_body(sim.worn()).length() < 400.0;
        assert!(!out.unstable && s.is_finite() && sane, "pas {k} : {s:?}");
    }
}
