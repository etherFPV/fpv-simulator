//! Un drone de duel conduit par l'ordinateur : il s'arme, monte, joue, tombe et repart.
use crate::aim::{Eyes, Gaze};
use crate::duelist::{self, Around, Duelist};
use crate::hands::Hands;
use crate::hover::{self, Throttle};
use crate::pilot::{Order, Orders};
use crate::rates::Rates;
use crate::route::{Routes, area};
use crate::sight::Camera;
use crate::track::Track;
use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_power::BatteryAlert;
use drone_rules::{DuelDrone, DuelMode};
use drone_runtime::{
    Device, EventKind, HISTORY, Level, Phase, Pose, Session, SessionConfig, SimConfig, Snapshot,
};
use glam::DVec3;
use std::sync::Arc;

/// Un choc plus fort compte comme une chute si le drone s'arrête, comme dans les autres modes.
const CRASH_MPS: f64 = 2.0;
/// Après un choc, il coupe tout sous cette vitesse.
const DOWN_MPS: f64 = 0.5;
/// Le décor est plus près que cela du centre du drone : contact.
const TOUCH_M: f64 = 0.15;
/// Il monte d'abord ici, au-dessus du départ [supposé].
const CLIMB_M: f64 = 2.5;
/// Sur le dos et immobile pendant ce temps : il ne repartira pas seul.
const FLIPPED_S: f64 = 1.0;
/// Coincé contre le décor, compté comme une chute : trop penché pour s'armer, ou, pour l'ordinateur qui
/// ne se pose jamais exprès, sans pouvoir voler [supposé].
const STUCK_S: f64 = 3.0;
/// Betaflight refuse de s'armer plus penché que cela : `small_angle`, valeur d'usine.
const ARM_DEG: f64 = 25.0;

/// Ce que l'arbitre a besoin de savoir d'un drone, en plus de sa pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub speed_mps: f64,
    pub armed: bool,
    pub contact: bool,
    pub crashed: bool,
    pub empty_battery: bool,
    pub ready: bool,
    pub laser: [u8; 4],
}

impl Shape {
    /// Le drone vu par l'arbitre. `camera` : place de la caméra dans le drone.
    pub fn drone(&self, mode: &DuelMode, camera: DVec3, at: DVec3, turn: glam::DQuat) -> DuelDrone {
        DuelDrone {
            position: at,
            camera: at + turn * camera,
            axis: mode.axis(turn),
            speed_mps: self.speed_mps,
            armed: self.armed,
            contact: self.contact,
            crashed: self.crashed,
            empty_battery: self.empty_battery,
            ready: self.ready,
        }
    }
}

/// État d'un drone de duel, joueur ou adversaire, tiré de sa session.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watcher {
    crashed: bool,
    flipped_s: Option<f64>,
    tilted_s: Option<f64>,
}

impl Watcher {
    /// Un choc, à cette vitesse.
    pub fn shock(&mut self, speed_mps: f64) {
        self.crashed |= speed_mps > CRASH_MPS;
    }

    /// Tombé pour une autre raison qu'un choc.
    pub fn crash(&mut self) {
        self.crashed = true;
    }

    pub fn respawned(&mut self) {
        *self = Self::default();
    }

    /// Arrêté contre le décor sans pouvoir repartir : une chute, même sans choc. `up` : hauteur de son
    /// dessus, 1 à plat.
    fn lies(&mut self, stopped: bool, up: f64, time_s: f64) {
        let mut lasts = |since: &mut Option<f64>, there: bool, limit_s| {
            *since = there.then(|| since.unwrap_or(time_s));
            self.crashed |= since.is_some_and(|t| time_s - t > limit_s);
        };
        lasts(&mut self.flipped_s, stopped && up < 0.0, FLIPPED_S);
        let leans = up < ARM_DEG.to_radians().cos();
        lasts(&mut self.tilted_s, stopped && leans, STUCK_S);
    }

    pub fn shape(&mut self, s: &Snapshot, world: &World) -> Shape {
        let now = &s.poses[HISTORY - 1];
        let speed_mps = now.velocity.length();
        let contact = !world.is_clear(now.position, TOUCH_M);
        let stopped = contact && speed_mps < DOWN_MPS;
        self.lies(stopped, (now.attitude * DVec3::Z).z, s.time_s);
        Shape {
            speed_mps,
            armed: s.fc.armed,
            contact,
            crashed: self.crashed,
            empty_battery: s.alert == BatteryAlert::Empty,
            ready: s.phase == Phase::Flying && s.fc.seq > 0,
            laser: s.laser,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Au départ, depuis cette date.
    Ground(f64),
    Climb,
    Play,
    Down,
}

/// Tout ce qu'il faut pour faire jouer un drone.
pub struct SeatSetup {
    pub params: DroneParams,
    pub betaflight: SitlPaths,
    pub world: World,
    pub world_id: [u8; 32],
    pub mode: Arc<DuelMode>,
    /// Chocs, les mêmes pour les deux places ; le laser, lui, ne casse rien.
    pub damage: Level,
    /// debutant, moyen ou bon.
    pub level: String,
    pub seed: u64,
    /// Rang de son premier départ.
    pub start: usize,
}

pub struct Seat {
    pub session: Session,
    orders: Orders,
    mode: Arc<DuelMode>,
    world: World,
    duelist: Duelist,
    watcher: Watcher,
    start: usize,
    stage: Stage,
    /// Dernière fois où il volait librement, ou n'essayait pas.
    free_s: f64,
    /// Chocs, avec leur vitesse, et silences de Betaflight, avec leur date.
    pub shocks: Vec<f64>,
    pub silences_s: Vec<f64>,
}

impl Seat {
    /// Prépare le décor et le pilote, puis lance le vol.
    pub fn launch(o: SeatSetup) -> Result<Self, String> {
        let unknown = || format!("niveau inconnu : {}", o.level);
        let eyes = Eyes::named(&o.level).ok_or_else(unknown)?;
        let pace = duelist::pace(&o.level).ok_or_else(unknown)?;
        let env = Environment::default();
        let range = Throttle::read(&o.betaflight.settings)?;
        let steady =
            hover::hover(&o.params, &env, range).ok_or("drone trop lourd pour ses moteurs")?;
        let rates = Rates::read(&o.betaflight.settings)?;
        let c = &o.params.camera;
        let camera = Camera::new(c.pos_m.into(), o.mode.camera_deg, c.fov_h_rad);
        let hands = Hands::new(hover::table(&o.params), rates.clone());
        let start = o.mode.starts[o.start];
        let above = start.ground + DVec3::Z * CLIMB_M;
        let routes = Routes::new(&o.world, area(&o.mode), above);
        if routes.points.is_empty() {
            return Err("départ trop près du décor".into());
        }
        let world = o.world.clone();
        let stands = o.mode.stands.map(|s| s.center_m.into());
        let duelist = Duelist::new(&eyes, pace, camera, world.clone(), routes, stands, o.seed);
        let orders = Orders::default();
        let gravity = env.gravity;
        let pilot = orders.pilot(
            steady,
            range,
            Track::default(),
            rates,
            gravity,
            Device::Other,
        );
        let pilot = pilot.with_gaze(Gaze::new(hands, camera, eyes, o.seed));
        let config = SessionConfig {
            sim: SimConfig {
                params: o.params,
                world: o.world,
                env,
                wind: DVec3::ZERO,
                start: Pose {
                    ground: start.ground,
                    yaw: start.yaw,
                },
                seed: o.seed,
                damage: o.damage,
            },
            world_id: o.world_id,
            gates: vec![],
            betaflight: o.betaflight,
        };
        let session = Session::start(config, Box::new(pilot)).map_err(|e| e.to_string())?;
        Ok(Self {
            session,
            orders,
            mode: o.mode,
            world,
            duelist,
            watcher: Watcher::default(),
            start: o.start,
            stage: Stage::Ground(0.0),
            free_s: 0.0,
            shocks: vec![],
            silences_s: vec![],
        })
    }

    /// Repose le drone à ce départ, décidé par l'arbitre.
    pub fn respawn(&mut self, start: usize) -> Result<(), &'static str> {
        let place = self.mode.starts.get(start).ok_or("départ inconnu")?;
        self.session.reset_to(Pose {
            ground: place.ground,
            yaw: place.yaw,
        });
        self.respawned(start);
        Ok(())
    }

    /// L'arbitre vient de le reposer à ce départ : il désarme, puis recommence.
    pub fn respawned(&mut self, start: usize) {
        self.orders.set(Order::Disarmed);
        self.start = start;
        self.stage = Stage::Ground(self.session.snapshot().time_s);
        self.watcher.respawned();
        self.duelist.restart();
    }

    /// Joue un instant. `other` : place de l'autre drone. Erreur : ce vol ne peut plus continuer.
    pub fn tick(&mut self, other: Option<DVec3>, shot: Option<DVec3>) -> Result<Shape, String> {
        for e in self.session.poll_events() {
            match e.kind {
                EventKind::Impact(i) => {
                    self.watcher.shock(i.speed);
                    self.shocks.push(i.speed);
                }
                EventKind::Phase(Phase::Frozen) => {
                    self.silences_s.push(e.step as f64 * 1e-3);
                }
                EventKind::Unstable(_)
                | EventKind::Settings(_)
                | EventKind::FlightControllerCrashed(_)
                | EventKind::Failed(_) => return Err(format!("{:?}", e.kind)),
                _ => {}
            }
        }
        if !self.session.is_running() {
            return Err("vol arrêté".into());
        }
        let s = *self.session.snapshot();
        let mut shape = self.watcher.shape(&s, &self.world);
        let blocked = shape.contact && shape.speed_mps < DOWN_MPS && !self.duelist.repairs();
        let trying = matches!(self.stage, Stage::Climb | Stage::Play);
        if !(blocked && trying) {
            self.free_s = s.time_s;
        } else if s.time_s - self.free_s > STUCK_S {
            self.watcher.crash();
            shape.crashed = true;
        }
        let now = &s.poses[HISTORY - 1];
        let start = self.mode.starts[self.start];
        let above = start.ground + DVec3::Z * CLIMB_M;
        match self.stage {
            // Un état d'avant la réapparition peut encore arriver.
            Stage::Ground(since) if s.time_s > since + 0.1 && s.phase == Phase::Flying => {
                if s.fc.armed {
                    self.stage = Stage::Climb;
                } else if s.fc.seq > 0 && s.fc.blocks.is_empty() {
                    self.orders.set(Order::Armed);
                }
            }
            Stage::Ground(_) => {}
            Stage::Climb => {
                let nose = DVec3::new(start.yaw.cos(), start.yaw.sin(), 0.0);
                self.orders.set(Order::Go {
                    to: above,
                    pace_mps: 2.0,
                    look: above + nose * 10.0,
                });
                if now.position.distance(above) < 0.5 {
                    self.stage = Stage::Play;
                }
            }
            Stage::Play => self.orders.set(self.duelist.decide(&Around {
                time_s: s.time_s,
                position: now.position,
                attitude: now.attitude,
                velocity: now.velocity,
                other,
                shot_from: shot,
                laser: s.laser,
                contact: shape.contact,
                crashed: shape.crashed,
            })),
            Stage::Down => {}
        }
        let flying = matches!(self.stage, Stage::Climb | Stage::Play);
        if flying && (!shape.armed || shape.crashed && shape.contact && shape.speed_mps < DOWN_MPS)
        {
            self.orders.set(Order::Disarmed);
            self.stage = Stage::Down;
        }
        Ok(shape)
    }

    /// Ce qu'il fait, pour suivre un essai.
    pub fn doing(&self) -> String {
        match self.stage {
            Stage::Play => self.duelist.doing(),
            stage => format!("{stage:?}"),
        }
    }

    /// Le jeu est en pause : rien ne bouge, le temps de ce vol s'arrête.
    pub fn pause(&mut self, paused: bool) {
        self.session.set_paused(paused);
    }

    /// L'arbitre bride ou débride une hélice.
    pub fn laser(&mut self, rotor: u8, hits: u8) {
        self.session.set_laser(rotor, hits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Penché contre un mur, arrêté là sans choc : tombé après trois secondes, pas avant. À plat, jamais.
    #[test]
    fn leaning_on_a_wall_without_a_shock_is_a_fall() {
        let after = |lean_deg: f64, stopped: bool, seconds: f64| {
            let mut w = Watcher::default();
            for ms in 0..=(seconds * 1e3) as u32 {
                w.lies(stopped, lean_deg.to_radians().cos(), f64::from(ms) * 1e-3);
            }
            w.crashed
        };
        assert!(!after(30.0, true, 2.9));
        assert!(after(30.0, true, 3.1));
        assert!(!after(20.0, true, 60.0), "posé : il peut s'armer");
        assert!(!after(30.0, false, 60.0), "en vol");
        assert!(after(170.0, true, 1.1), "sur le dos");

        // Il s'est redressé entre-temps : le compte repart.
        let mut w = Watcher::default();
        for (time_s, up) in [(0.0, 0.8), (2.0, 1.0), (2.1, 0.8), (5.0, 0.8)] {
            w.lies(true, up, time_s);
        }
        assert!(!w.crashed);
    }
}
