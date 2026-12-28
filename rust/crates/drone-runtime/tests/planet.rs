//! Voler sur un autre monde, sans rien changer à la Terre.
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_runtime::*;
use glam::DVec3;
use std::path::PathBuf;
use std::sync::Arc;
use weather::{Planet, Scenario, Setup};

const EARTH_DRONE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
const MARS_DRONE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/mars-5kg/physics.toml");
const MARS: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml");
const TITAN: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml");
const MOON: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/lune.toml");
const WINTER: &str = include_str!("../../../../extensions/etherfpv.base/data/weather/hiver.toml");
const GROUND: World = World::flat(0.0);

fn drone(text: &str) -> DroneParams {
    DroneParams::from_toml(text).unwrap()
}

fn mars() -> Planet {
    Planet::from_toml(MARS).unwrap()
}

fn on_mars() -> Sim {
    on(&mars(), drone(MARS_DRONE))
}

fn on(planet: &Planet, params: DroneParams) -> Sim {
    Sim::new(SimConfig {
        world: GROUND,
        env: environment(Some(planet), &params).unwrap(),
        params,
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.3,
        },
        seed: 5,
        damage: Level::Off,
    })
}

fn input(command: f32) -> TickInput {
    TickInput {
        motors: Some([command; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    }
}

/// Un seul bit d'écart, et les records de la Terre ne vaudraient plus.
#[test]
fn earth_is_exactly_default() {
    let e = environment(None, &drone(EARTH_DRONE)).unwrap();
    let bits = |e: &Environment| {
        [
            e.gravity,
            e.rho,
            e.sound_speed,
            e.battery_r_factor,
            e.thin_air_factor,
        ]
        .map(f64::to_bits)
    };
    assert_eq!(bits(&e), bits(&Environment::default()));
    assert!(e.mach_curve.is_none());
}

#[test]
fn only_a_foreign_propeller_loses_thrust() {
    let of = |text| environment(Some(&mars()), &drone(text)).unwrap();
    assert_eq!(of(MARS_DRONE).thin_air_factor, 1.0);
    assert_eq!(of(EARTH_DRONE).thin_air_factor, 0.5);
    assert_eq!(of(EARTH_DRONE).gravity, 3.73);
}

#[test]
fn mars_drone_is_refused_on_earth() {
    let e = environment(None, &drone(MARS_DRONE)).unwrap_err();
    assert_eq!((e.made_for, e.here), (0.017, 1.225));
}

#[test]
fn mars_drone_is_refused_elsewhere() {
    for text in [TITAN, MOON] {
        let planet = Planet::from_toml(text).unwrap();
        let e = environment(Some(&planet), &drone(MARS_DRONE)).unwrap_err();
        assert_eq!((e.made_for, e.here), (0.017, planet.rho_kg_m3));
        // Le 5 pouces y est accepté, à pleine poussée sur Titan.
        let e = environment(Some(&planet), &drone(EARTH_DRONE)).unwrap();
        assert_eq!(e.rho, planet.rho_kg_m3);
        assert!(planet.rho_kg_m3 == 0.0 || e.thin_air_factor == 1.0);
    }
}

/// La météo d'hiver souffle sur Mars, mais n'y apporte pas l'air de la Terre.
#[test]
fn mars_ignores_weather_air() {
    let scenario = Scenario::from_toml(WINTER).unwrap();
    let winter = Weather::new(Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: 0.0,
    });
    let winter = Some(Arc::new(winter.unwrap()));
    let fly = |weather: Option<Arc<Weather>>| {
        let mut sim = on_mars();
        sim.set_weather(weather).unwrap();
        for _ in 0..2_000 {
            sim.advance(&input(0.9));
        }
        (sim.state().omega[0], sim.wind()[0].length())
    };
    let (calm, still) = fly(None);
    let (windy, wind) = fly(winter);
    assert_eq!(still, 0.0);
    assert!(wind > 0.5, "{wind}");
    // L'air de la Terre, 72 fois plus dense, freinerait ces hélices de plus de moitié.
    assert!((windy / calm - 1.0).abs() < 0.02, "{windy} pour {calm}");
}

/// Vol de 5 s, relu depuis le journal : mêmes bits.
fn replays(name: &str, mut sim: Sim, commands: [f32; 2]) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("vol.dsr");
    let _ = std::fs::remove_file(&path);
    let header = Header::new(sim.config(), [3; 32]);
    let (mut r, w) = Recorder::create(&path, &header).unwrap();
    for k in 0..5_000 {
        let input = input(commands[usize::from(k >= 3_000)]);
        r.tick(&mut sim, &input);
        sim.advance(&input);
    }
    drop(r);
    w.finish().unwrap();
    assert!(sim.state().position.z > 1.0, "{:?}", sim.state());
    let bytes = std::fs::read(&path).unwrap();
    let mut replay = Replay::new(&bytes, GROUND, [3; 32]).unwrap();
    assert_eq!(replay.run_to_end(), Ok(5_000));
    assert!(replay.sim().checkpoint() == sim.checkpoint());
}

#[test]
fn mars_journal_replays() {
    replays("mars", on_mars(), [0.9, 0.4]);
}

#[test]
fn titan_journal_replays() {
    let titan = Planet::from_toml(TITAN).unwrap();
    replays("titan", on(&titan, drone(EARTH_DRONE)), [0.08, 0.03]);
}
