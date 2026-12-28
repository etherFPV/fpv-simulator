//! Essai décisif du duel : le pilote touche-t-il une cible calculée, avec le vrai Betaflight ? Même
//! arbitre que dans une partie.
use crate::{Options, params, start_flat};
use drone_core::World;
use drone_pilot::aim::Eyes;
use drone_pilot::pilot::Order;
use drone_pilot::sight::Watch;
use drone_rules::{Cone, Duel, DuelDrone, DuelEvent, DuelEvents, DuelMode};
use drone_runtime::{EventKind, HISTORY, Phase};
use glam::{DVec3, dvec3};
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

/// Arène vide. Le second départ est le milieu du trajet de la cible.
const ARENA: &str = r#"
schema = 1
id = "essai"
kind = "duel"
map = "essai"
camera_deg = 10.0
duration_s = 180
cones_deg = { debutant = 6.0, normal = 4.0, expert = 3.0 }
start = [
  { ground_m = [0.0, 0.0, 0.0], azimuth_deg = 0.0 },
  { ground_m = [12.0, 0.0, 5.0], azimuth_deg = 180.0 },
]
stand = [
  { center_m = [0.0, 50.0, 0.0], radius_m = 1.0 },
  { center_m = [0.0, -50.0, 0.0], radius_m = 1.0 },
]
idle = { warn_s = 5.0, point_s = 10.0, hop_s = 1.0, height_m = 0.5, speed_mps = 0.5 }
"#;
pub const TILT_DEG: f64 = 10.0;
const RANGE_M: f64 = 10.0;
/// Temps permis à une cible immobile, puis à une cible qui bouge.
const STILL_S: f64 = 5.0;
const MOVING_S: f64 = 60.0;
/// La cible va et vient sur une ligne de cette demi-longueur ; le huit a ces demi-axes.
const LINE_M: f64 = 6.0;
const EIGHT_M: [f64; 2] = [6.0, 3.0];

#[derive(Clone, Copy, PartialEq)]
enum Path {
    Still,
    Line,
    Eight,
}

impl Path {
    /// Place par rapport au milieu, et vitesse.
    fn at(self, time_s: f64) -> (DVec3, DVec3) {
        match self {
            Self::Still => (DVec3::ZERO, DVec3::ZERO),
            Self::Line => {
                let gone = (3.0 * time_s + LINE_M).rem_euclid(4.0 * LINE_M);
                let (y, way) = if gone < 2.0 * LINE_M {
                    (gone - LINE_M, 1.0)
                } else {
                    (3.0 * LINE_M - gone, -1.0)
                };
                (DVec3::Y * y, DVec3::Y * 3.0 * way)
            }
            Self::Eight => {
                let [a, b] = EIGHT_M;
                // 5 m/s au plus, au croisement.
                let turn = 5.0 / f64::hypot(a, b);
                let place = |t: f64| {
                    let (s, c) = (turn * t).sin_cos();
                    dvec3(0.0, a * s, b * s * c)
                };
                let speed = (place(time_s + 1e-4) - place(time_s - 1e-4)) / 2e-4;
                (place(time_s), speed)
            }
        }
    }
}

pub fn run(path: &str, mut o: Options) -> Result<u8, String> {
    let path = match path {
        "immobile" => Path::Still,
        "ligne" => Path::Line,
        "huit" => Path::Eight,
        _ => return Err("viser : immobile, ligne ou huit".into()),
    };
    let eyes = Eyes::named(&o.level).ok_or("--niveau : debutant, moyen ou bon")?;
    let mode = Arc::new(DuelMode::from_toml(ARENA, "essai").map_err(|e| e.to_string())?);
    let mut duel = Duel::new(mode.clone(), Cone::Normal, o.seed);
    let params = params(&o)?;
    let camera = DVec3::from(params.camera.pos_m);
    let world = World::flat(0.0);
    o.gaze = Some(eyes);
    let mut f = start_flat(o, params)?;
    if !f.arm() {
        return Err("Décollage impossible".into());
    }
    let home = DVec3::Z * 3.0;
    f.orders.set(Order::Hold(home));
    let limit = if path == Path::Still {
        STILL_S
    } else {
        MOVING_S
    };
    let (mut last_step, mut start_s) = (0, None);
    let (mut inside, mut steps, mut silences) = (0u32, 0u32, 0);
    let mut touches: Vec<f64> = vec![];
    let mut watch = Watch::new(eyes.delay_s);
    let end = 'fly: loop {
        sleep(Duration::from_millis(2));
        for e in f.events() {
            match e.kind {
                EventKind::Impact(i) if start_s.is_some() => {
                    return Err(format!("Choc à {:.1} m/s", i.speed));
                }
                EventKind::Phase(Phase::Frozen) => silences += 1,
                _ => {}
            }
        }
        if !f.session.is_running() {
            return Err("Vol arrêté".into());
        }
        let s = f.last();
        let place = |time_s: f64| {
            let (at, velocity) = path.at(time_s);
            (mode.starts[1].ground + at, velocity)
        };
        for (k, p) in s.poses.iter().enumerate() {
            if p.step <= last_step {
                continue;
            }
            last_step = p.step;
            let time_s = s.time_s - 1e-3 * (HISTORY - 1 - k) as f64;
            let (target, velocity) = place(if start_s.is_some() { time_s } else { 0.0 });
            let drone = DuelDrone {
                position: p.position,
                camera: p.position + p.attitude * camera,
                axis: mode.axis(p.attitude),
                speed_mps: p.velocity.length(),
                armed: s.fc.armed,
                contact: p.position.z < 0.3,
                crashed: false,
                empty_battery: false,
                ready: true,
            };
            let other = DuelDrone {
                position: target,
                camera: target,
                axis: DVec3::Z,
                speed_mps: velocity.length(),
                armed: true,
                contact: false,
                ..drone
            };
            let mut out = DuelEvents::new();
            let clear = |a, b| world.ray(a, b).is_none();
            duel.step(&[drone, other], 0, clear, &mut out);
            if start_s.is_some() {
                steps += 1;
                let to = target - drone.camera;
                inside += u32::from(drone.axis.angle_between(to) < 4f64.to_radians());
            }
            let hit = |e: &DuelEvent| matches!(e, DuelEvent::Hit { seat: 1, .. });
            if out.iter().any(hit) {
                touches.push(time_s);
            }
            // Une cible immobile n'apprend plus rien ; les autres font demi-tour et tournent.
            if duel.end().is_some() || path == Path::Still && !touches.is_empty() {
                break 'fly time_s;
            }
        }
        let ready = duel.view().seats.iter().all(|s| !s.protected);
        if start_s.is_none() && ready && f.last().poses[HISTORY - 1].position.distance(home) < 0.5 {
            start_s = Some(s.time_s);
        }
        let Some(start) = start_s else {
            if last_step > 40_000 {
                return Err("Jamais en place".into());
            }
            continue;
        };
        if s.time_s - start > limit {
            break s.time_s;
        }
        // Il n'en sait que ce qu'il a vu, un peu plus tôt. Rien ne la cache ici.
        watch.look(s.time_s, Some(place(s.time_s).0));
        if let Some(seen) = watch.known(s.time_s) {
            f.orders.set(Order::Aim {
                seen,
                range_m: RANGE_M,
                floor_m: 1.0,
            });
        }
    };
    let share = 100.0 * f64::from(inside) / f64::from(steps.max(1));
    if silences > 0 {
        println!("  Silences de Betaflight : {silences}");
    }
    let begin = start_s.unwrap_or(end);
    let first = touches.first().map_or(f64::NAN, |t| t - begin);
    let count = touches.len();
    let detail = format!(
        "{count} en {:.1} s, la première après {first:.2} s",
        end - begin
    );
    println!("  Par minute : {:.1}", 60.0 * count as f64 / (end - begin));
    f.check(
        "Touche",
        count > 0,
        format!("{detail} ; cible dans le cône {share:.0} % du temps"),
    );
    Ok(u8::from(f.failures > 0))
}
