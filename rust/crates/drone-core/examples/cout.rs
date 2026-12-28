//! Coût d'un pas de 1 ms : quatre sous-pas et les capteurs, en vol, au sol plan, puis dans une
//! ville synthétique d'un million de triangles et 10 000 instances. Mesure aussi son chargement.
//!
//! `cout budget` : les cas courants seulement, et un échec si l'un dépasse le budget.
//! `cout carte FICHIER.dscol` : chocs contre les objets d'une vraie carte, mêmes budgets.
use drone_core::*;
use drone_params::DroneParams;
use dscol::{Capsule, Instance, Material, Mesh, Scene};
use glam::{DQuat, DVec3, dvec3};
use std::alloc::{GlobalAlloc, Layout, System};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

static USED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
struct Counting;
// SAFETY: délègue tout à `System` ; les compteurs n'ont pas d'effet sur la mémoire rendue.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        PEAK.fetch_max(USED.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        USED.fetch_sub(l.size(), Relaxed);
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

/// Nappe de `n × n` carreaux d'altitude `z(x, y)`.
fn sheet(n: u32, step: f64, z: impl Fn(f64, f64) -> f64) -> Mesh {
    let half = 0.5 * f64::from(n) * step;
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (f64::from(i) * step - half, f64::from(j) * step - half);
            vertices.push([x as f32, y as f32, z(x, y) as f32]);
            if i < n && j < n {
                let k = j * (n + 1) + i;
                triangles.extend([[k, k + 1, k + n + 2], [k, k + n + 2, k + n + 1]]);
            }
        }
    }
    Mesh {
        triangle_materials: vec![0; triangles.len()],
        vertices,
        triangles,
    }
}

/// Terrain de 1 km, 60 façades détaillées posées 10 000 fois debout, 2 000 câbles.
fn city() -> Scene {
    let mut meshes = vec![sheet(500, 2.0, |x, y| {
        0.3 * (0.05 * x).sin() * (0.04 * y).cos()
    })];
    for k in 0..60 {
        // 8 192 triangles de 6 cm, en relief de 2 cm.
        let relief =
            move |x: f64, y: f64| 0.02 * ((4.0 + f64::from(k)) * x).sin() * (5.0 * y).cos();
        meshes.push(sheet(64, 0.0625, relief));
    }
    let up = DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let mut instances = vec![Instance {
        mesh: 0,
        object_id: 1,
        position: [0.0; 3],
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale: 1.0,
    }];
    for i in 1..10_000u32 {
        let turn = DQuat::from_rotation_z(f64::from(i % 4) * std::f64::consts::FRAC_PI_2) * up;
        instances.push(Instance {
            mesh: 1 + i % 60,
            object_id: u64::from(i) + 1,
            position: [
                f64::from(i % 100) * 8.0 - 400.0,
                f64::from(i / 100) * 8.0 - 400.0,
                1.8,
            ],
            rotation_wxyz: [turn.w, turn.x, turn.y, turn.z],
            scale: 1.0,
        });
    }
    let capsules = (0..2_000u32)
        .map(|i| {
            let y = f64::from(i) * 0.4 - 400.0;
            Capsule {
                ends: [[-400.0, y, 5.0], [400.0, y + 3.0, 6.0]],
                radius: 0.005,
                material: 0,
                object_id: 20_000 + u64::from(i),
            }
        })
        .collect();
    Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes,
        instances,
        capsules,
    }
}

/// Pans de 50 m presque confondus, en éventail.
fn walls(count: u32) -> Scene {
    let mut scene = city();
    scene.meshes = vec![Mesh {
        vertices: vec![
            [0.0, -25.0, 0.0],
            [0.0, 25.0, 0.0],
            [0.0, 25.0, 4.0],
            [0.0, -25.0, 4.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        triangle_materials: vec![0; 2],
    }];
    scene.capsules.clear();
    scene.instances.truncate(count as usize);
    for (k, i) in (0..count).zip(&mut scene.instances) {
        let turn = DQuat::from_rotation_z(1e-4 * f64::from(k));
        i.mesh = 0;
        i.position = [0.1 * f64::from(k) / f64::from(count), 0.0, 0.0];
        i.rotation_wxyz = [turn.w, turn.x, turn.y, turn.z];
    }
    scene
}

/// Budgets du p99 (noyau de vol, section 12), en µs.
const FREE_BUDGET: f64 = 60.0;
const TOUCHING_BUDGET: f64 = 150.0;

/// Rend le p99 sans contact, puis avec ; NaN s'il y a trop peu de pas.
///
/// `restart` relance le drone tous les `every` pas : il passe ainsi son temps près du décor.
fn measure(
    name: &str,
    world: &World,
    cmd: f64,
    start: &State,
    every: u32,
    restart: impl Fn(u32, &mut State),
) -> [f64; 2] {
    let p = params();
    let mut s = *start;
    let mut sensors = Sensors::new(1, SensorNoise::default());
    let (mut free, mut touching) = (Vec::new(), Vec::new());
    for k in 0..20_000u32 {
        if k.is_multiple_of(every) {
            restart(k / every, &mut s);
        }
        let gust = dvec3((f64::from(k) * 0.01).sin(), 0.3, 0.0);
        let input = Inputs {
            motor_cmd: [cmd, cmd, cmd, cmd * 1.02],
            wind: [gust, -gust, gust, DVec3::ZERO, gust],
            env: Environment::default(),
        };
        let mut touched = false;
        let clock = Instant::now();
        for _ in 0..4 {
            touched |= step(&mut s, &p, &input, world, SUBSTEP_S).impact.is_some();
            sensors.accumulate(&p, &s, SUBSTEP_S);
        }
        std::hint::black_box(sensors.sample(&s, input.env.gravity));
        let us = clock.elapsed().as_secs_f64() * 1e6;
        if touched { &mut touching } else { &mut free }.push(us);
    }
    [("sans contact", free), ("avec contact", touching)].map(|(what, mut times)| {
        if times.len() < 100 {
            return f64::NAN;
        }
        times.sort_by(f64::total_cmp);
        let p99 = times[times.len() * 99 / 100];
        println!(
            "{name}, {what} : {} pas, médiane {:.1} µs, p99 {p99:.1} µs, max {:.1} µs",
            times.len(),
            times[times.len() / 2],
            times[times.len() - 1]
        );
        p99
    })
}

fn params() -> DroneParams {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    DroneParams::from_toml(text).expect("drone d'exemple")
}

/// Lance le drone à 15 m/s vers chaque objet posé, à 1,5 m de haut, sous un angle qui change.
fn map(path: &str) -> ExitCode {
    let bytes = std::fs::read(path).expect("fichier lisible");
    let scene = Scene::from_bytes(&bytes).expect("décor correct");
    let world = World::from_scene(&scene).expect("décor correct");
    let p = params();
    let start = State::new(&p, DVec3::Z * 1.5, DQuat::IDENTITY);
    let count = scene.instances.len();
    // Pas premier avec le nombre d'objets : les 500 lancers se répartissent dans la carte.
    let stride = (1..)
        .map(|k| count * 38 / 100 + k)
        .find(|k| gcd(*k, count) == 1);
    let stride = stride.expect("il en existe toujours un");
    let [free, touching] = measure(path, &world, 0.3, &start, 40, |k, s| {
        let target = scene.instances[k as usize * stride % count].position;
        let a = 2.4 * f64::from(k);
        let way = dvec3(a.cos(), a.sin(), 0.0);
        *s = start;
        s.position = DVec3::from_array(target) + DVec3::Z * 1.5 - way;
        s.velocity = way * 15.0;
    });
    let ok = free < FREE_BUDGET && touching < TOUCHING_BUDGET;
    println!(
        "{count} objets : {}",
        if ok {
            "✔ Budget tenu"
        } else {
            "✘ Budget dépassé, ou trop peu de chocs"
        }
    );
    ExitCode::from(u8::from(!ok))
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn main() -> ExitCode {
    if let [_, mode, path] = &std::env::args().collect::<Vec<_>>()[..]
        && mode == "carte"
    {
        return map(path);
    }
    let p = params();
    let at = |x: f64, y: f64, z: f64| State::new(&p, dvec3(x, y, z), DQuat::from_rotation_x(0.2));
    let [flight, _] = measure(
        "vol",
        &World::flat(0.0),
        0.3,
        &at(0.0, 0.0, 1000.0),
        200,
        |_, _| {},
    );
    measure(
        "sol plan",
        &World::flat(0.0),
        0.15,
        &at(0.0, 0.0, 0.1),
        200,
        |_, _| {},
    );

    let scene = city();
    let triangles: usize = scene.meshes.iter().map(|m| m.triangles.len()).sum();
    let before = USED.load(Relaxed);
    PEAK.store(before, Relaxed);
    let clock = Instant::now();
    let world = World::from_scene(&scene).expect("ville correcte");
    println!(
        "ville : {triangles} triangles, {} instances, chargée en {:.2} s, {:.0} Mo (pointe {:.0} Mo)",
        scene.instances.len(),
        clock.elapsed().as_secs_f64(),
        (USED.load(Relaxed) - before) as f64 / 1e6,
        (PEAK.load(Relaxed) - before) as f64 / 1e6,
    );
    let [above, _] = measure(
        "ville, au-dessus",
        &world,
        0.3,
        &at(1.0, 2.0, 100.0),
        200,
        |_, _| {},
    );
    let [_, landed] = measure(
        "ville, posé",
        &world,
        0.0,
        &at(2.0, 4.0, 0.6),
        200,
        |_, _| {},
    );
    let [_, crash] = measure(
        "ville, chocs à 20 m/s",
        &world,
        0.3,
        &at(0.0, 0.0, 0.0),
        200,
        |k, s| {
            // Vers la façade la plus proche, sous un angle qui change.
            let a = f64::from(k);
            let wall = dvec3(
                f64::from(k % 90) * 8.0 - 352.0,
                f64::from(k % 70) * 8.0 - 320.0,
                2.0,
            );
            let way = dvec3(a.sin(), a.cos(), 0.1 * (3.0 * a).sin());
            *s = at(wall.x - way.x, wall.y - way.y, wall.z);
            s.velocity = way * 20.0;
        },
    );
    let rub = |k: u32, s: &mut State| {
        // Poussé contre une façade, face à elle : il rebondit, frotte et tombe le long.
        let i = f64::from(k % 25) * 4.0 + 4.0;
        let row = f64::from(k % 60);
        *s = State::new(
            &p,
            dvec3(i * 8.0 - 400.0, row * 8.0 - 400.25, 2.6),
            DQuat::from_rotation_x(-1.2),
        );
        s.velocity = dvec3(0.5, 3.0, 0.0);
    };
    let start = at(0.0, 0.0, 0.0);
    let [_, rubbing] = measure(
        "ville, le long d'une façade",
        &world,
        0.35,
        &start,
        200,
        rub,
    );
    if std::env::args().nth(1).as_deref() == Some("budget") {
        // Écrit pour qu'un NaN échoue.
        let ok = [flight, above].iter().all(|t| *t < FREE_BUDGET)
            && [landed, crash, rubbing]
                .iter()
                .all(|t| *t < TOUCHING_BUDGET);
        let verdict = if ok {
            "✔ Budget tenu"
        } else {
            "✘ Budget dépassé"
        };
        println!(
            "{verdict} : p99 sous {FREE_BUDGET} µs en vol (hors façade frôlée, non jugée), {TOUCHING_BUDGET} µs au contact"
        );
        return ExitCode::from(u8::from(!ok));
    }

    let mut fine = city();
    fine.meshes = vec![sheet(400, 0.01, |x, y| {
        0.004 * (30.0 * x).sin() * (25.0 * y).cos()
    })];
    fine.instances.truncate(1);
    fine.capsules.clear();
    let world = World::from_scene(&fine).expect("nappe correcte");
    let slide = |_: u32, s: &mut State| {
        *s = at(-1.0, 0.1, 0.05);
        s.velocity = dvec3(5.0, 0.0, 0.0);
    };
    measure("triangles de 1 cm", &world, 0.0, &start, 200, slide);

    // Grands triangles superposés : `dscol` en limite le nombre par case de 25 cm.
    for count in [16, 32, 64, 128, 256] {
        let world = World::from_scene(&walls(count)).expect("murs corrects");
        measure(
            &format!("{} grands triangles superposés", 2 * count),
            &world,
            0.3,
            &start,
            200,
            |k, s| {
                let a = f64::from(k);
                *s = at(-0.5, 0.5 * a.sin(), 2.0 + 0.5 * a.cos());
                s.velocity = dvec3(10.0, 0.0, 0.0);
            },
        );
    }
    ExitCode::SUCCESS
}
