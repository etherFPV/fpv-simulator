//! Raser le toit et l'arête d'un cube de 10 m, dans son sillage, avec le vrai Betaflight.
use crate::{Options, Place, params, read, start_at};
use drone_core::World;
use drone_pilot::hover;
use drone_pilot::pilot::Order;
use drone_pilot::track::Track;
use drone_runtime::{Phase, Pose};
use dscol::{Instance, Material, Mesh, Scene};
use glam::{DVec3, dvec3};
use map_format::TracePoint;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;
use weather::{CELL_M, Scenario, WindMap};

const SPEED_MPS: f64 = 8.0;
/// Distance au toit et à l'arête.
const CLEAR_M: f64 = 0.6;

/// Cube de 10 m posé sur l'origine.
fn cube() -> Scene {
    let corner = |k: u32| {
        let side = |bit: u32| 10.0 * (k >> bit & 1) as f32;
        [side(0) - 5.0, side(1) - 5.0, side(2)]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let split = |[a, b, c, d]: [u32; 4]| [[a, b, c], [a, c, d]];
    Scene {
        materials: vec![Material {
            id: 2,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![Mesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads.into_iter().flat_map(split).collect(),
            triangle_materials: vec![0; 12],
        }],
        instances: vec![Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Scene::default()
    }
}

/// Ligne droite, prise à l'arrêt puis à vitesse constante.
fn line(from: DVec3, to: DVec3) -> Vec<TracePoint> {
    let direction = (to - from).normalize();
    let count = (from.distance(to) / 0.25) as u32;
    let point = |n: u32| {
        let along_m = 0.25 * f64::from(n);
        TracePoint {
            position_m: (from + along_m * direction).into(),
            direction: direction.into(),
            curvature: [0.0; 3],
            along_m,
            speed_mps: (2.0 * 4.0 * along_m).sqrt().min(SPEED_MPS),
            time_s: 0.0,
        }
    };
    (0..=count).map(point).collect()
}

pub fn run(o: &Options) -> Result<u8, String> {
    let path = o.weather.as_ref().ok_or("toit : donner --meteo FICHIER")?;
    let scenario = Scenario::from_toml(&read(path)?).map_err(|e| e.to_string())?;
    let scene = cube();
    let map = WindMap::new(&scene, &scenario, 0.0, CELL_M).map_err(|e| e.to_string())?;
    let map = Arc::new(map.ok_or("aucun obstacle au vent")?);
    // Au-dessus du toit, puis en descente au ras de l'arête, sous le vent.
    let slope = dvec3(1.0, 0.0, -0.25).normalize();
    let edge = dvec3(5.0, 0.0, 10.0) + CLEAR_M * dvec3(-slope.z, 0.0, slope.x);
    let level = |x: f64| dvec3(x, 0.0, 10.0 + CLEAR_M);
    let lines = [
        ("Toit", level(-55.0), level(30.0)),
        ("Arête", edge - 60.0 * slope, edge + 18.0 * slope),
    ];
    let mut failures = 0;
    for (name, from, to) in lines {
        for wind in [None, Some(map.clone())] {
            let around = if wind.is_some() {
                "sillage"
            } else {
                "vent ouvert"
            };
            let params = params(o)?;
            let throttle = hover::table(&params);
            let place = Place {
                world: World::from_scene(&scene).map_err(|e| e.to_string())?,
                id: [0; 32],
                start: Pose {
                    ground: from.with_z(0.0),
                    yaw: 0.0,
                },
                gates: vec![],
                game: None,
                wind,
            };
            let points = line(from, to);
            let mut f = start_at(o.clone(), params, place, |rates| {
                Track::new(&points, 1.0, throttle, rates.clone())
            })?;
            // Le mode Angle s'incline trop peu pour tenir dans ce vent : le drone dérive en montant,
            // puis le suivi en Acro le ramène sur la ligne, loin avant le cube.
            f.orders.set(Order::Disarmed);
            f.wait(15.0, |s| {
                s.phase == Phase::Flying && s.fc.seq > 0 && s.fc.blocks.is_empty()
            });
            f.orders.set(Order::Armed);
            f.wait(1.0, |s| s.fc.armed);
            f.orders.set(Order::Hold(from));
            if f.wait(15.0, |s| s.poses[7].position.z > from.z - 1.0)
                .is_none()
            {
                f.check("Décollage", false, format!("{:.1} m pas atteints", from.z));
                return Ok(1);
            }
            let begin = f.last().time_s;
            f.orders.set(Order::Follow);
            let direction = (to - from).normalize();
            let (mut off, mut lean, mut turn) = (0.0f64, [f64::MAX, f64::MIN], 0.0f64);
            let mut last = None;
            loop {
                sleep(Duration::from_millis(2));
                let s = f.last();
                let p = s.poses[7];
                if p.position.x > to.x - 3.0 || s.time_s - begin > 20.0 || !f.session.is_running() {
                    break;
                }
                // Du bord au vent jusqu'à une hauteur de cube derrière.
                if !(-6.0..15.0).contains(&p.position.x) {
                    continue;
                }
                let gap = p.position - from;
                off = off.max((gap - direction * gap.dot(direction)).length());
                let up = p.attitude * DVec3::Z;
                let tilt = up.x.atan2(up.z).to_degrees();
                lean = [lean[0].min(tilt), lean[1].max(tilt)];
                if let Some((step, before)) = last
                    && p.step > step
                {
                    let rate: f64 = (tilt - before) / ((p.step - step) as f64 * 1e-3);
                    turn = turn.max(rate.abs());
                }
                last = Some((p.step, tilt));
            }
            let done = f.last().poses[7].position.x > to.x - 3.0;
            f.orders.set(Order::Disarmed);
            f.check(
                &format!("{name}, {around}"),
                done,
                format!(
                    "inclinaison de {:.1} à {:.1}°, {turn:.0}°/s au plus, {off:.2} m d'écart au tracé",
                    lean[0], lean[1]
                ),
            );
            failures += f.failures;
        }
    }
    Ok(u8::from(failures > 0))
}
