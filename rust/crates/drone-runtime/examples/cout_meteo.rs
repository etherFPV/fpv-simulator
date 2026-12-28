//! Coût de la météo pour un pas de 1 ms, dans `venteux` : le vent en cinq points, à 20 m/s,
//! puis le pas entier du simulateur, en vol ; enfin le cas le plus chargé, dans `rafales` :
//! dégâts réalistes, drone abîmé, chutes sur un relief fin.
//!
//! `cout_meteo budget` : échoue si un p99 atteint son budget. À lancer par `scripts/mesurer.sh`.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Phase, Pose, Sim, SimConfig, TickInput, Weather};
use dscol::{Instance, Material, Mesh, Scene};
use glam::{DQuat, DVec3, dvec3};
use std::hint::black_box;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use weather::{CELL_M, Scenario, Setup, WindMap};

/// Part de la météo, puis pas entier sans contact (noyau de vol, section 12), en µs.
const WIND_BUDGET: f64 = 10.0;
const STEP_BUDGET: f64 = 60.0;
/// Lecture du vent de la carte en cinq points.
const MAP_BUDGET: f64 = 1.0;
/// Pas entier avec contact, même source.
const TOUCHING_BUDGET: f64 = 150.0;

/// Rend le p99.
fn report(name: &str, mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    let p99 = times[times.len() * 99 / 100];
    println!(
        "{name} : {} pas, médiane {:.1} µs, p99 {p99:.1} µs, max {:.1} µs",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );
    p99
}

/// Pas entier d'un drone en l'air, lâché de `from`, avec ou sans météo.
fn steps(weather: Option<Arc<Weather>>, from: DVec3) -> Vec<f64> {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let params = DroneParams::from_toml(text).expect("drone d'exemple");
    let start = State::new(&params, from, DQuat::IDENTITY);
    let mut sim = Sim::new(SimConfig {
        params,
        world: World::flat(0.0),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 1,
        damage: Level::Off,
    });
    sim.set_weather(weather).expect("drone au sol");
    let input = TickInput {
        motors: Some([0.28; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: Some(0.0),
    };
    (0..100_000)
        .map(|k| {
            // Retour en l'air avant de toucher le sol.
            if k % 1_000 == 0 {
                sim.set_state(start);
            }
            let clock = Instant::now();
            black_box(sim.advance(black_box(&input)));
            let us = clock.elapsed().as_secs_f64() * 1e6;
            assert!(k < 1_000 || sim.phase() == Phase::Flying);
            us
        })
        .collect()
}

/// Relief de 2 cm : 8 192 triangles de 6 cm, comme une façade de `drone-core/examples/cout.rs`.
fn relief() -> World {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for k in 0..65 * 65u32 {
        let (i, j) = (k % 65, k / 65);
        let (x, y) = (f64::from(i) * 0.0625 - 2.0, f64::from(j) * 0.0625 - 2.0);
        let z = 0.02 * (4.0 * x).sin() * (5.0 * y).cos();
        vertices.push([x as f32, y as f32, z as f32]);
        if i < 64 && j < 64 {
            triangles.extend([[k, k + 1, k + 66], [k, k + 66, k + 65]]);
        }
    }
    let scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![Mesh {
            triangle_materials: vec![0; triangles.len()],
            vertices,
            triangles,
        }],
        instances: vec![Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Default::default()
    };
    World::from_scene(&scene).expect("relief correct")
}

/// 400 chutes dans le vent, hélices en marche, une hélice perdue et une pale ébréchée. Rend les
/// pas sans contact, puis avec.
fn crashes(weather: Arc<Weather>) -> [Vec<f64>; 2] {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let mut sim = Sim::new(SimConfig {
        params: DroneParams::from_toml(text).expect("drone d'exemple"),
        world: relief(),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 1,
        damage: Level::Realistic,
    });
    sim.set_weather(Some(weather)).expect("drone au sol");
    let input = TickInput {
        motors: Some([0.3; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: Some(0.0),
    };
    let mut all = [Vec::new(), Vec::new()];
    for k in 0..400 {
        sim.reset();
        // Fin de la réapparition : le vol reprend, neuf.
        for _ in 0..3_000 {
            sim.advance(&input);
            if sim.phase() == Phase::Flying {
                break;
            }
        }
        assert_eq!(sim.phase(), Phase::Flying);
        let turn = DQuat::from_rotation_x(0.007 * f64::from(k));
        let mut s = State::new(sim.params(), DVec3::Z, turn);
        s.velocity = dvec3(0.0, 0.0, -8.0);
        s.omega = [1063.0; 4];
        sim.set_state(s);
        sim.wear_blade(0, 0, 0.08);
        (0..3).for_each(|blade| sim.wear_blade(3, blade, 1.0));
        for _ in 0..250 {
            let clock = Instant::now();
            let out = black_box(sim.advance(black_box(&input)));
            let us = clock.elapsed().as_secs_f64() * 1e6;
            all[usize::from(out.impulse > 0.0)].push(us);
        }
    }
    all
}

/// Vent du bando livré, dans cette météo.
fn bando(weather: &Weather) -> Arc<WindMap> {
    let scene = Scene::from_bytes(include_bytes!(
        "../../../../extensions/etherfpv.base/data/maps/bando/1.2.0.dsmap/decor.dscol"
    ));
    let scene = scene.expect("décor livré");
    let map = WindMap::new(&scene, &weather.setup().scenario, 0.0, CELL_M);
    Arc::new(map.expect("carte assez petite").expect("des murs"))
}

fn shipped(text: &str) -> Arc<Weather> {
    let scenario = Scenario::from_toml(text).expect("scénario livré");
    let setup = Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: 0.0,
    };
    Arc::new(Weather::new(setup).expect("scénario correct"))
}

fn main() -> ExitCode {
    let weather = shipped(include_str!(
        "../../../../extensions/etherfpv.base/data/weather/venteux.toml"
    ));
    let gusts = shipped(include_str!(
        "../../../../extensions/etherfpv.base/data/weather/rafales.toml"
    ));
    // Quatre hélices et le centre.
    let arms = [
        (0.1, 0.1),
        (0.1, -0.1),
        (-0.1, 0.1),
        (-0.1, -0.1),
        (0.0, 0.0),
    ]
    .map(|(x, y)| dvec3(x, y, 0.0));
    // `read` : lecture en un point, au pas donné.
    let five = |start: DVec3, read: &dyn Fn(u64, DVec3)| {
        let times = (0..100_000u32).map(|k| {
            // Aller-retour de 50 m.
            let along = (0.02 * f64::from(k) + 25.0).rem_euclid(100.0) - 50.0;
            let at = start + along.abs() * DVec3::X;
            let clock = Instant::now();
            for arm in arms {
                read(u64::from(k), black_box(at + arm));
            }
            clock.elapsed().as_secs_f64() * 1e6
        });
        times.collect::<Vec<f64>>()
    };
    let low = 3.0 * DVec3::Z;
    let wind = report(
        "vent, cinq points",
        five(low, &|k, at| {
            black_box(weather.wind(k, at));
        }),
    );
    let map = bando(&weather);
    // Au milieu du bando : la lecture vaut quelque chose seulement dans la grille.
    let inside = dvec3(95.0, 100.0, 3.0);
    let far = inside + 50.0 * DVec3::X;
    assert!(map.at(inside).is_some() && map.at(far).is_some());
    let read = report(
        "vent de la carte seul, cinq points",
        five(inside, &|_, at| {
            black_box(map.at(at));
        }),
    );
    let walled = shipped(include_str!(
        "../../../../extensions/etherfpv.base/data/weather/venteux.toml"
    ));
    let walled = Arc::into_inner(walled).expect("seul propriétaire");
    let walled = Arc::new(walled.with_map(map));
    let behind = report(
        "vent avec la carte, cinq points",
        five(inside, &|k, at| {
            black_box(walled.wind(k, at));
        }),
    );
    let high = 100.0 * DVec3::Z;
    report("pas entier, sans météo", steps(None, high));
    let step = report("pas entier, venteux", steps(Some(weather), high));
    let around = report(
        "pas entier, venteux, carte",
        steps(Some(walled), inside + 17.0 * DVec3::Z),
    );
    let [free, touching] = crashes(gusts);
    let free = report("rafales, dégâts réalistes, sans contact", free);
    let touching = report("rafales, dégâts réalistes, avec contact", touching);
    // Écrit pour qu'un NaN échoue.
    let ok = wind.max(behind) < WIND_BUDGET
        && read < MAP_BUDGET
        && step.max(around) < STEP_BUDGET
        && free < STEP_BUDGET
        && touching < TOUCHING_BUDGET;
    println!(
        "{} : p99 sous {WIND_BUDGET} µs pour le vent, {STEP_BUDGET} µs pour le pas, {TOUCHING_BUDGET} µs au contact",
        if ok {
            "✔ Budget tenu"
        } else {
            "✘ Budget dépassé"
        }
    );
    let judged = std::env::args().nth(1).as_deref() == Some("budget");
    ExitCode::from(u8::from(judged && !ok))
}
