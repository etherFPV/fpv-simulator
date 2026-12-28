//! Arbitre d'un duel laser, seul juge des touches : deux drones, une arène fermée, jeu fictif et
//! sportif. Il suit l'horloge du joueur et traite les deux places de la même façon, à un même pas.
//! Le laser bride des hélices ; seuls les chocs cassent.
use crate::game::STEP_NS;
use crate::mode::{SCHEMA, bad, probe};
use crate::{ModeError, Spot};
use arrayvec::ArrayVec;
use content_id::ContentId;
use glam::{DQuat, DVec3};
use serde::Deserialize;
use std::sync::Arc;

/// Le joueur, puis son adversaire.
pub const SEATS: usize = 2;
const STANDS: usize = 2;
const RANGE_M: f64 = 30.0;
// Durées en pas de 1 ms.
const GAUGE: u32 = 300;
const RELOAD: u32 = 1_500;
pub const RELOAD_NS: u64 = RELOAD as u64 * STEP_NS;
const SHOWN: u32 = 1_000;
const WAIT: u32 = 5_000;
/// Protection après le décollage, et au plus une fois le drone prêt au départ [Supposé].
const SHELTER: u32 = 2_000;
const READY: u32 = 10_000;
const REPAIR: u32 = 5_000;
pub const REPAIR_NS: u64 = REPAIR as u64 * STEP_NS;
/// [Supposé]
const STAND_REST: u32 = 20_000;
/// Fin de toute façon, protections comprises [Supposé].
const LONGEST: u32 = 480_000;
/// Points, touches et inactivité de l'autre réunies, pour gagner avant la fin du temps.
pub const TOUCHES: u32 = 5;
/// Une hélice touchée tant de fois est au plus bas et sort du tirage.
const LOWEST: u8 = 3;
/// Pose adverse trop ancienne pour toucher, pour jouer, puis adversaire perdu [Supposé].
const OLD_NS: u64 = 50_000_000;
const STALE_NS: u64 = 200_000_000;
const LOST_NS: u64 = 5_000_000_000;
/// En l'air : tant de pas sans contact. Posé : un contact au moins par tant de pas, et immobile.
const AIRBORNE: u32 = 100;
const CONTACT: u32 = 20;
const STILL_MPS: f64 = 0.1;
const DOWN: u32 = 1_000;
/// Le drone est arrivé au départ demandé [Supposé].
const AT_START_M: f64 = 2.0;
/// Des états d'avant la réapparition arrivent pendant ce temps au plus [Supposé]. Ensuite, un drone
/// prêt compte où qu'il soit : sans cela, une arrivée au départ non vue le protégerait sans fin.
const LATE: u32 = 20_000;
/// Limite permise d'un cône, en degrés.
const WIDEST_DEG: f64 = 20.0;
const STEEPEST_DEG: f64 = 10.0;

/// Largeur du tir, commune aux deux places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cone {
    Wide,
    #[default]
    Normal,
    Narrow,
}

impl Cone {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "debutant" => Self::Wide,
            "normal" => Self::Normal,
            "expert" => Self::Narrow,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stand {
    pub center_m: [f64; 3],
    pub radius_m: f64,
}

/// Rester posé n'est pas un abri : règle d'inactivité, la même pour les deux places.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Idle {
    /// Posé depuis ce temps : le jeu prévient.
    pub warn_s: f64,
    /// Puis l'autre place marque un point, et un autre après chaque durée égale.
    pub point_s: f64,
    /// Un saut plus court arrête le compte ; dès cette durée, il repart de zéro.
    pub hop_s: f64,
    /// Posé : touche le décor, ou en a sous lui à moins de cette hauteur...
    pub height_m: f64,
    /// ... et va moins vite que cela.
    pub speed_mps: f64,
}

/// Fichier d'un duel. Une partie n'est jamais classée.
#[derive(Clone, Debug, PartialEq)]
pub struct DuelMode {
    pub id: ContentId,
    pub map: ContentId,
    /// Demi-angle du tir, en degrés, dans l'ordre de [`Cone`].
    cones_deg: [f64; 3],
    /// Inclinaison de la caméra, la même pour l'image et pour l'arbitre.
    pub camera_deg: f64,
    pub duration_s: u32,
    /// Les deux premiers sont ceux du début, dans l'ordre des places.
    pub starts: Vec<Spot>,
    pub stands: [Stand; STANDS],
    pub idle: Idle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    id: String,
    #[serde(rename = "kind")]
    _kind: String,
    map: String,
    cones_deg: Cones,
    camera_deg: f64,
    duration_s: u32,
    start: Vec<Start>,
    stand: [Stand; STANDS],
    idle: Idle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cones {
    debutant: f64,
    normal: f64,
    expert: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    ground_m: [f64; 3],
    azimuth_deg: f64,
}

impl DuelMode {
    /// `extension` : celle d'un identifiant écrit sans « / ».
    pub fn from_toml(text: &str, extension: &str) -> Result<Self, ModeError> {
        if probe(text)? != "duel" {
            return Err(ModeError::OtherKind);
        }
        let f: File = toml::from_str(text).map_err(bad)?;
        if f.schema != SCHEMA {
            return Err(bad("schema : 1 attendu"));
        }
        let cones_deg = [f.cones_deg.debutant, f.cones_deg.normal, f.cones_deg.expert];
        // Écrits ainsi, ces contrôles refusent aussi NaN et l'infini.
        let place = |p: &[f64; 3]| p.iter().all(|x| x.abs() <= 1e4);
        let known = |s: &Start| place(&s.ground_m) && s.azimuth_deg.abs() <= 360.0;
        let round = |s: &Stand| place(&s.center_m) && (0.2..=5.0).contains(&s.radius_m);
        let far = |a: &Start, b: &Start| {
            DVec3::from(a.ground_m).distance(b.ground_m.into()) > 2.0 * AT_START_M
        };
        let apart = |k: usize| f.start[..k].iter().all(|a| far(a, &f.start[k]));
        let i = f.idle;
        let counted = (1.0..=60.0).contains(&i.point_s)
            && (0.0..=i.point_s).contains(&i.warn_s)
            && (0.001..=10.0).contains(&i.hop_s);
        for (sound, what) in [
            (
                cones_deg.iter().all(|c| (0.5..=WIDEST_DEG).contains(c)),
                "cones_deg : 0,5 à 20",
            ),
            (
                (0.0..=STEEPEST_DEG).contains(&f.camera_deg),
                "camera_deg : 0 à 10",
            ),
            (
                (30..=LONGEST / 1000).contains(&f.duration_s),
                "duration_s : 30 à 480",
            ),
            ((2..=8).contains(&f.start.len()), "start : 2 à 8 départs"),
            (f.start.iter().all(known), "start : place impossible"),
            (
                (0..f.start.len()).all(apart),
                "start : départs trop proches",
            ),
            (
                f.stand.iter().all(round),
                "stand : place ou rayon impossible",
            ),
            (
                counted,
                "idle : point_s de 1 à 60, warn_s au plus autant, hop_s de 0,001 à 10",
            ),
            (
                (0.0..=5.0).contains(&i.height_m) && (0.0..=5.0).contains(&i.speed_mps),
                "idle : height_m et speed_mps de 0 à 5",
            ),
        ] {
            if !sound {
                return Err(bad(what));
            }
        }
        let starts = f.start.iter().map(|s| Spot {
            ground: s.ground_m.into(),
            yaw: s.azimuth_deg.to_radians(),
            along_m: 0.0,
        });
        Ok(Self {
            id: ContentId::resolve(&f.id, extension).map_err(bad)?,
            map: ContentId::resolve(&f.map, extension).map_err(bad)?,
            cones_deg,
            camera_deg: f.camera_deg,
            duration_s: f.duration_s,
            starts: starts.collect(),
            stands: f.stand,
            idle: f.idle,
        })
    }

    pub fn cone_deg(&self, cone: Cone) -> f64 {
        self.cones_deg[cone as usize]
    }

    /// Axe du tir : celui de la caméra, au centre de l'image.
    pub fn axis(&self, attitude: DQuat) -> DVec3 {
        let up = self.camera_deg.to_radians();
        attitude * DVec3::new(up.cos(), 0.0, up.sin())
    }
}

/// Un drone à ce pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DuelDrone {
    /// Centre de gravité : c'est lui qui est visé.
    pub position: DVec3,
    pub camera: DVec3,
    /// Voir [`DuelMode::axis`].
    pub axis: DVec3,
    pub speed_mps: f64,
    pub armed: bool,
    /// Le drone touche le décor.
    pub contact: bool,
    /// Un choc vient de lui faire perdre plus de 2 m/s, comme dans les autres modes.
    pub crashed: bool,
    pub empty_battery: bool,
    /// Posé, et son Betaflight répond.
    pub ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuelEnd {
    /// Place gagnante.
    Won(usize),
    Draw,
    /// Adversaire perdu : ni victoire, ni défaite.
    Lost,
}

/// Ce que l'arbitre décide ; à appliquer aux drones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuelEvent {
    /// Place touchée, hélice bridée et son nombre de touches. `None` : toutes au plus bas,
    /// impossible en cinq touches ; elle compte quand même.
    Hit {
        seat: usize,
        rotor: Option<(u8, u8)>,
    },
    /// Poser cette place au départ de ce rang.
    Respawn {
        seat: usize,
        start: usize,
    },
    /// Débrider les quatre hélices de cette place.
    Repaired {
        seat: usize,
        stand: usize,
    },
    /// Cette place est restée posée : l'autre marque un point, qui n'est pas une touche.
    Idle {
        seat: usize,
    },
    End(DuelEnd),
}

/// Au plus deux par place, puis la fin.
pub type DuelEvents = ArrayVec<DuelEvent, 8>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatView {
    /// Touches réussies.
    pub score: u32,
    /// Points dus à l'inactivité de l'autre : ils comptent pour gagner, mais ne sont pas des touches.
    pub idle_points: u32,
    /// Posé trop longtemps : temps avant de donner un point. `None` : rien à dire.
    pub idle_left_ns: Option<u64>,
    pub respawns: u32,
    /// De 0 à 1 : touche.
    pub gauge: f64,
    pub reload_ns: u64,
    /// L'autre drone n'est caché par rien, à toute distance.
    pub sees: bool,
    /// Touches de chaque hélice.
    pub laser: [u8; 4],
    pub protected: bool,
    /// Tombé : une demande de réapparition serait acceptée.
    pub fallen: bool,
    /// Avant la réapparition demandée.
    pub wait_ns: u64,
    /// Temps passé posé au stand.
    pub repair_ns: u64,
    /// D'où venait le dernier tir reçu, pendant une seconde.
    pub shot_from: Option<DVec3>,
}

impl SeatView {
    pub fn points(&self) -> u32 {
        self.score + self.idle_points
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DuelView {
    pub seats: [SeatView; SEATS],
    pub left_ns: u64,
    /// Avant que chaque stand serve de nouveau.
    pub stands_ns: [u64; STANDS],
    pub end: Option<DuelEnd>,
}

#[derive(Clone, Copy, Debug)]
enum Life {
    Exposed,
    /// Réapparition acceptée.
    Waiting {
        left: u32,
    },
    /// Envoyé à ce départ. Pas depuis cet envoi, depuis qu'il y est prêt, et depuis son décollage.
    Placed {
        start: usize,
        sent: u32,
        ready: u32,
        flown: u32,
    },
}

#[derive(Clone, Copy, Debug)]
struct Seat {
    life: Life,
    score: u32,
    idle_points: u32,
    /// Pas passés posé, sans protection, et pas depuis qu'il ne l'est plus.
    idle: u32,
    moving: u32,
    /// Numéro de la dernière touche reçue.
    taken: u32,
    respawns: u32,
    gauge: u32,
    reload: u32,
    sees: bool,
    laser: [u8; 4],
    free_steps: u32,
    crashed: bool,
    down: u32,
    fallen: bool,
    repair: u32,
    shot: Option<(DVec3, u32)>,
}

impl Seat {
    fn new(start: usize) -> Self {
        Self {
            life: Life::Placed {
                start,
                // Au début, aucun état plus ancien : l'autre a pu décoller avant d'être vu.
                sent: LATE,
                ready: 0,
                flown: 0,
            },
            score: 0,
            idle_points: 0,
            idle: 0,
            moving: 0,
            taken: 0,
            respawns: 0,
            gauge: 0,
            reload: 0,
            sees: false,
            laser: [0; 4],
            free_steps: 0,
            crashed: false,
            down: 0,
            fallen: false,
            repair: 0,
            shot: None,
        }
    }

    fn exposed(&self) -> bool {
        matches!(self.life, Life::Exposed)
    }

    /// Posé, à l'arrêt.
    fn landed(&self, d: &DuelDrone) -> bool {
        self.free_steps < CONTACT && d.speed_mps < STILL_MPS
    }

    fn observe(&mut self, d: &DuelDrone) {
        self.free_steps = if d.contact { 0 } else { self.free_steps + 1 };
        self.down = if self.landed(d) { self.down + 1 } else { 0 };
        self.crashed |= d.crashed;
        let stopped = !d.armed || self.down >= DOWN;
        self.fallen = self.exposed() && (d.empty_battery || self.crashed && stopped);
        self.shot = self
            .shot
            .and_then(|(from, left)| Some((from, left.checked_sub(1)?)));
    }

    /// Avance la réapparition. `farthest` : départ à prendre si elle a lieu à ce pas.
    fn live(&mut self, d: &DuelDrone, farthest: usize, starts: &[Spot]) -> Option<usize> {
        match &mut self.life {
            Life::Exposed => {}
            Life::Waiting { left } => {
                *left -= 1;
                if *left == 0 {
                    self.life = Life::Placed {
                        start: farthest,
                        sent: 0,
                        ready: 0,
                        flown: 0,
                    };
                    return Some(farthest);
                }
            }
            Life::Placed {
                start,
                sent,
                ready,
                flown,
            } => {
                if *ready == 0 {
                    *sent += 1;
                    let away = d.position.distance(starts[*start].ground) > AT_START_M;
                    // Le choc d'avant se voit encore : c'est l'ancien drone, même tombé près d'ici.
                    if !d.ready || (away || d.crashed) && *sent <= LATE {
                        return None;
                    }
                    (self.free_steps, self.crashed) = (0, false);
                }
                *ready += 1;
                if *flown > 0 || d.armed && self.free_steps >= AIRBORNE {
                    *flown += 1;
                }
                if *flown > SHELTER || *ready >= READY {
                    self.life = Life::Exposed;
                }
            }
        }
        None
    }

    fn points(&self) -> u32 {
        self.score + self.idle_points
    }

    /// Un pas de plus ; `rests` : posé. Vrai : l'autre marque un point.
    fn idles(&mut self, rests: bool, hop: u32, point: u32) -> bool {
        // Réparer sert à quelque chose, et la protection est comptée à part.
        if !self.exposed() || self.repair > 0 {
            (self.idle, self.moving) = (0, 0);
            return false;
        }
        if rests {
            self.moving = 0;
            self.idle += 1;
            return self.idle.is_multiple_of(point);
        }
        self.moving += 1;
        if self.moving >= hop {
            self.idle = 0;
        }
        false
    }

    fn hit(&mut self, seed: u64, seat: usize, from: DVec3) -> Option<(u8, u8)> {
        self.taken += 1;
        self.repair = 0;
        self.shot = Some((from, SHOWN));
        let mut hash = blake3::Hasher::new();
        for n in [seed, seat as u64, self.taken.into()] {
            hash.update(&n.to_le_bytes());
        }
        let hash = hash.finalize();
        let draw = u64::from_le_bytes(std::array::from_fn(|k| hash.as_bytes()[k]));
        let open = (0..4).filter(|r| self.laser[*r] < LOWEST);
        let count = open.clone().count() as u64;
        let rotor = open.clone().nth((draw % count.max(1)) as usize)?;
        self.laser[rotor] += 1;
        Some((rotor as u8, self.laser[rotor]))
    }
}

fn steps(seconds: f64) -> u32 {
    (seconds * 1e9 / STEP_NS as f64).round() as u32
}

/// Une partie. Copiable : la copie donne la même suite.
#[derive(Clone, Debug)]
pub struct Duel {
    mode: Arc<DuelMode>,
    cos_cone: f64,
    seed: u64,
    seats: [Seat; SEATS],
    stands: [u32; STANDS],
    /// Temps de partie, sans les protections, puis avec.
    played: u32,
    total: u32,
    end: Option<DuelEnd>,
}

impl Duel {
    pub fn new(mode: Arc<DuelMode>, cone: Cone, seed: u64) -> Self {
        Self {
            cos_cone: mode.cone_deg(cone).to_radians().cos(),
            mode,
            seed,
            seats: [0, 1].map(Seat::new),
            stands: [0; STANDS],
            played: 0,
            total: 0,
            end: None,
        }
    }

    /// Un pas en vol du joueur. `age_ns` : âge de l'état de l'adversaire. `clear` : rien ne cache
    /// le second point au premier.
    pub fn step(
        &mut self,
        drones: &[DuelDrone; SEATS],
        age_ns: u64,
        clear: impl Fn(DVec3, DVec3) -> bool,
        out: &mut DuelEvents,
    ) {
        if self.end.is_some() {
            return;
        }
        if age_ns >= LOST_NS {
            return self.lose(out);
        }
        if age_ns > STALE_NS {
            return;
        }
        for (seat, d) in self.seats.iter_mut().zip(drones) {
            seat.observe(d);
        }
        let open = self.seats.iter().all(Seat::exposed);
        self.shoot(drones, open && age_ns <= OLD_NS, &clear, out);
        self.repair(drones, out);
        // Avant que les deux aient été en jeu, le joueur attend l'autre : il ne se cache pas.
        if open || self.played > 0 {
            self.idle(drones, clear, out);
        }
        for k in 0..SEATS {
            let far = self.farthest(drones[1 - k].position);
            if let Some(start) = self.seats[k].live(&drones[k], far, &self.mode.starts) {
                out.push(DuelEvent::Respawn { seat: k, start });
            }
        }
        self.played += u32::from(open);
        self.total += 1;
        self.finish(out);
    }

    fn shoot(
        &mut self,
        drones: &[DuelDrone; SEATS],
        open: bool,
        clear: impl Fn(DVec3, DVec3) -> bool,
        out: &mut DuelEvents,
    ) {
        let mut hits = [false; SEATS];
        for (k, seat) in self.seats.iter_mut().enumerate() {
            let (me, other) = (&drones[k], &drones[1 - k]);
            seat.sees = clear(me.camera, other.position);
            let to = other.position - me.camera;
            let aimed = to.length() <= RANGE_M && me.axis.dot(to) >= self.cos_cone * to.length();
            if open && seat.sees && aimed && me.armed && seat.reload == 0 {
                seat.gauge += 1;
            } else {
                seat.gauge = seat.gauge.saturating_sub(1);
            }
            seat.reload = seat.reload.saturating_sub(1);
            hits[k] = seat.gauge >= GAUGE;
        }
        // Les deux jauges d'abord : à un même pas, aucune place ne passe avant l'autre.
        for k in (0..SEATS).filter(|k| hits[*k]) {
            let shooter = &mut self.seats[k];
            (shooter.gauge, shooter.reload) = (0, RELOAD);
            shooter.score += 1;
            let seat = 1 - k;
            let rotor = self.seats[seat].hit(self.seed, seat, drones[k].camera);
            out.push(DuelEvent::Hit { seat, rotor });
        }
    }

    fn repair(&mut self, drones: &[DuelDrone; SEATS], out: &mut DuelEvents) {
        for rest in &mut self.stands {
            *rest = rest.saturating_sub(1);
        }
        let rested = self.stands.map(|rest| rest == 0);
        for (k, d) in drones.iter().enumerate() {
            let seat = &mut self.seats[k];
            let inside = |s: &Stand| d.position.distance(s.center_m.into()) <= s.radius_m;
            let stand = self.mode.stands.iter().position(inside);
            let used = stand.filter(|s| rested[*s] && seat.exposed() && seat.landed(d));
            let Some(stand) = used.filter(|_| seat.laser != [0; 4]) else {
                seat.repair = 0;
                continue;
            };
            seat.repair += 1;
            if seat.repair >= REPAIR {
                (seat.repair, seat.laser) = (0, [0; 4]);
                self.stands[stand] = STAND_REST;
                out.push(DuelEvent::Repaired { seat: k, stand });
            }
        }
    }

    /// Après [`Self::repair`], qui dit si une réparation est en cours. Le point d'un même pas compte
    /// pour les deux places.
    fn idle(
        &mut self,
        drones: &[DuelDrone; SEATS],
        clear: impl Fn(DVec3, DVec3) -> bool,
        out: &mut DuelEvents,
    ) {
        let rule = self.mode.idle;
        for (k, d) in drones.iter().enumerate() {
            // Un drone dont Betaflight se tait n'a pas choisi de rester là.
            if !d.ready {
                continue;
            }
            let near = || d.contact || !clear(d.position, d.position - DVec3::Z * rule.height_m);
            let rests = d.speed_mps < rule.speed_mps && near();
            if self.seats[k].idles(rests, steps(rule.hop_s), steps(rule.point_s)) {
                self.seats[1 - k].idle_points += 1;
                out.push(DuelEvent::Idle { seat: k });
            }
        }
    }

    fn farthest(&self, from: DVec3) -> usize {
        let gap = |k: &usize| self.mode.starts[*k].ground.distance(from);
        let all = 0..self.mode.starts.len();
        all.max_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or(0)
    }

    fn finish(&mut self, out: &mut DuelEvents) {
        let [a, b] = &self.seats;
        let won = a.points().max(b.points()) >= TOUCHES;
        if !won && self.played < self.mode.duration_s * 1000 && self.total < LONGEST {
            return;
        }
        // Le plus de points, puis de vraies touches, puis le moins de réapparitions.
        let better = |x: &Seat, y: &Seat| {
            (x.points(), x.score, y.respawns).cmp(&(y.points(), y.score, x.respawns))
        };
        let end = match better(a, b) {
            std::cmp::Ordering::Greater => DuelEnd::Won(0),
            std::cmp::Ordering::Less => DuelEnd::Won(1),
            std::cmp::Ordering::Equal => DuelEnd::Draw,
        };
        self.stop(end, out);
    }

    fn stop(&mut self, end: DuelEnd, out: &mut DuelEvents) {
        self.end = Some(end);
        out.push(DuelEvent::End(end));
    }

    /// L'adversaire a planté ou abandonné : partie sans résultat.
    pub fn lose(&mut self, out: &mut DuelEvents) {
        if self.end.is_none() {
            self.stop(DuelEnd::Lost, out);
        }
    }

    /// Demande de réapparition, acceptée seulement après une chute : elle ne sert pas d'abri.
    pub fn ask(&mut self, seat: usize) -> bool {
        let running = self.end.is_none();
        let s = &mut self.seats[seat];
        let accepted = running && s.exposed() && s.fallen;
        if accepted {
            s.life = Life::Waiting { left: WAIT };
            s.respawns += 1;
            (s.fallen, s.repair, s.gauge) = (false, 0, 0);
        }
        accepted
    }

    pub fn mode(&self) -> &DuelMode {
        &self.mode
    }

    pub fn end(&self) -> Option<DuelEnd> {
        self.end
    }

    pub fn view(&self) -> DuelView {
        let ns = |steps: u32| u64::from(steps) * STEP_NS;
        let [warn, point] = [self.mode.idle.warn_s, self.mode.idle.point_s].map(steps);
        let seat = |s: &Seat| SeatView {
            score: s.score,
            idle_points: s.idle_points,
            idle_left_ns: (s.idle > 0 && s.idle >= warn).then(|| ns(point - s.idle % point)),
            respawns: s.respawns,
            gauge: f64::from(s.gauge) / f64::from(GAUGE),
            reload_ns: ns(s.reload),
            sees: s.sees,
            laser: s.laser,
            protected: !s.exposed(),
            fallen: s.fallen,
            wait_ns: match s.life {
                Life::Waiting { left } => ns(left),
                _ => 0,
            },
            repair_ns: ns(s.repair),
            shot_from: s.shot.map(|(from, _)| from),
        };
        DuelView {
            seats: self.seats.each_ref().map(seat),
            left_ns: ns((self.mode.duration_s * 1000).saturating_sub(self.played)),
            stands_ns: self.stands.map(ns),
            end: self.end,
        }
    }
}
