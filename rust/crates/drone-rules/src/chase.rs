//! Poursuite d'un drone de tête : tenir l'écart le long du tracé. L'écart en ligne droite ferait
//! gagner celui qui coupe la boucle ou attend au milieu.
use crate::game::STEP_NS;
use crate::lead::{Dot, Lead, Route};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;

/// Avance du drone de tête au départ et après une reprise.
const AHEAD_M: f64 = 10.0;
/// Le drone de tête part quand le joueur a avancé d'autant, ou après ce temps en vol [Supposé] :
/// partir lentement ne fait pas perdre.
const LINE_M: f64 = 2.0;
const PATIENCE_NS: u64 = 10_000_000_000;
/// « Tenu » jusqu'ici, pendant [`HOLD_NS`].
const NEAR_M: f64 = 15.0;
/// « Perdu » au-delà, pendant [`LOST_NS`].
const FAR_M: f64 = 40.0;
const HOLD_NS: u64 = 20_000_000_000;
const LOST_NS: u64 = 5_000_000_000;
/// Temps de vol, hors reprises.
const LIMIT_NS: u64 = 90_000_000_000;
/// Hors du tracé au-delà [Supposé].
const OFF_M: f64 = 5.0;
/// La place du joueur bouge au plus de tant de fois son déplacement [Supposé].
const CATCH_UP: f64 = 3.0;
/// Pas de recherche de la place : de proche en proche, elle converge aussitôt.
const SEARCHES: u32 = 4;
/// Un portique est manqué quand la place l'a dépassé d'autant [Supposé].
const MISSED_M: f64 = 2.0;
/// Un portique à moins de cela devant une reprise compte comme passé [Supposé].
const TOO_CLOSE_M: f64 = 1.0;
/// Tombé : en contact et presque arrêté pendant ce nombre de pas.
const DOWN_STEPS: u32 = 1_000;
const DOWN_MPS: f64 = 0.1;
/// Un drone au repos touche le sol au moins une fois par tant de pas.
const CONTACT_STEPS: u32 = 20;

/// Difficulté.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChaseLevel {
    /// Vitesse du drone de tête en ligne droite, au plus.
    pub speed_mps: f64,
    /// Et au plus cette part de la plus grande vitesse prévue par la carte.
    pub map_share: f64,
    /// Force ressentie dont il tire sa vitesse en virage : 2 g en standard, 5 g en expert.
    pub felt_g: f64,
    /// Reprises permises après une chute.
    pub again: u32,
}

impl ChaseLevel {
    /// Niveaux d'une petite boucle, à régler en jeu [Supposé].
    pub fn named(name: &str) -> Option<Self> {
        let (speed_mps, map_share, felt_g, again) = match name {
            "facile" => (8.0, 1.0, 2.0, 3),
            "normal" => (11.0, 1.0, 2.0, 1),
            "expert" => (25.0, 1.1, 5.0, 0),
            _ => return None,
        };
        Some(Self {
            speed_mps,
            map_share,
            felt_g,
            again,
        })
    }
}

/// Endroit où poser le drone pour une reprise.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "[f64; 5]", from = "[f64; 5]")]
pub struct Spot {
    pub ground: DVec3,
    /// Radians depuis l'est.
    pub yaw: f64,
    /// Distance depuis le début du tracé.
    pub along_m: f64,
}

impl From<[f64; 5]> for Spot {
    fn from([x, y, z, yaw, along_m]: [f64; 5]) -> Self {
        Self {
            ground: DVec3::new(x, y, z),
            yaw,
            along_m,
        }
    }
}

impl From<Spot> for [f64; 5] {
    fn from(s: Spot) -> Self {
        [s.ground.x, s.ground.y, s.ground.z, s.yaw, s.along_m]
    }
}

/// Tout ce qu'une poursuite sait de sa carte, contrôlé et calculé avant le vol.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "File", into = "File")]
pub struct ChaseSetup {
    level: ChaseLevel,
    lead: Lead,
    /// Distance de chaque passage au premier tour, dans l'ordre du parcours.
    gates: Vec<f64>,
    /// Par distance croissante. La première est le départ.
    spots: Vec<Spot>,
}

/// Ce qui suffit à la refaire, pour le journal de vol.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    level: ChaseLevel,
    /// Place, direction, courbure.
    approach: Vec<[f64; 9]>,
    lap: Vec<[f64; 9]>,
    gates: Vec<f64>,
    spots: Vec<Spot>,
}

/// Tracé, passages ou places de reprise impossibles à suivre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadChase;

impl fmt::Display for BadChase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Le tracé de cette carte ne permet pas une poursuite")
    }
}

impl std::error::Error for BadChase {}

impl TryFrom<File> for ChaseSetup {
    type Error = BadChase;
    fn try_from(f: File) -> Result<Self, BadChase> {
        let dot = |n: &[f64; 9]| Dot {
            at: DVec3::new(n[0], n[1], n[2]),
            direction: DVec3::new(n[3], n[4], n[5]),
            curvature: DVec3::new(n[6], n[7], n[8]),
        };
        let [approach, lap] = [&f.approach, &f.lap].map(|l| l.iter().map(dot).collect::<Vec<_>>());
        Self::new(f.level, &approach, &lap, f.gates, f.spots)
    }
}

impl From<ChaseSetup> for File {
    fn from(c: ChaseSetup) -> Self {
        let numbers = |d: &Dot| {
            let (p, t, k) = (d.at, d.direction, d.curvature);
            [p.x, p.y, p.z, t.x, t.y, t.z, k.x, k.y, k.z]
        };
        let (approach, lap) = c.lead.route().parts();
        Self {
            level: c.level,
            approach: approach.iter().map(numbers).collect(),
            lap: lap.iter().map(numbers).collect(),
            gates: c.gates,
            spots: c.spots,
        }
    }
}

impl ChaseSetup {
    /// `gates` : distance de chaque passage depuis le début du tracé, dans l'ordre du parcours.
    /// `spots` : le départ d'abord, puis les places de reprise, par distance croissante.
    pub fn new(
        level: ChaseLevel,
        approach: &[Dot],
        lap: &[Dot],
        gates: Vec<f64>,
        spots: Vec<Spot>,
    ) -> Result<Self, BadChase> {
        let route = Route::new(approach, lap).ok_or(BadChase)?;
        let (first, end) = (route.approach_m(), route.approach_m() + route.lap_m());
        let rising = |l: &[f64]| l.windows(2).all(|w| w[0] < w[1]);
        let places: Vec<_> = spots.iter().map(|s| s.along_m).collect();
        let sound = !gates.is_empty()
            && rising(&gates)
            && gates.iter().all(|g| (first..end).contains(g))
            && places.first() == Some(&0.0)
            && rising(&places)
            && places.iter().all(|p| (0.0..end).contains(p))
            && spots
                .iter()
                .all(|s| s.ground.is_finite() && s.yaw.is_finite());
        if !sound {
            return Err(BadChase);
        }
        let from: Vec<_> = places.iter().map(|p| p + AHEAD_M).collect();
        let lead = Lead::new(route, level.speed_mps, level.felt_g, &from).ok_or(BadChase)?;
        Ok(Self {
            level,
            lead,
            gates,
            spots,
        })
    }

    pub fn level(&self) -> &ChaseLevel {
        &self.level
    }

    pub fn lead(&self) -> &Lead {
        &self.lead
    }

    /// Distance de chaque passage au premier tour, depuis le début du tracé.
    pub fn gates(&self) -> &[f64] {
        &self.gates
    }

    pub fn spots(&self) -> &[Spot] {
        &self.spots
    }

    pub(crate) fn passes(&self) -> usize {
        self.gates.len()
    }

    /// Drone de tête à ce temps de jeu : le même que celui de l'image du joueur.
    pub fn lead_pose(&self, view: &ChaseView, game_ns: u64) -> (DVec3, DQuat) {
        let start = (view.start as usize).min(self.spots.len() - 1);
        self.lead.pose(start, since_s(view.go_ns, game_ns))
    }

    /// Distance de la place `k`, tours compris.
    fn spot_m(&self, (k, laps): (usize, u32)) -> f64 {
        self.spots[k].along_m + f64::from(laps) * self.lead.route().lap_m()
    }

    /// Portiques comptés comme passés par une reprise à la place `k`, tours compris.
    fn passed_at(&self, (k, laps): (usize, u32)) -> usize {
        let near = self.spots[k].along_m + TOO_CLOSE_M;
        laps as usize * self.gates.len() + self.gates.partition_point(|g| *g <= near)
    }

    /// Place de reprise suivante : la boucle recommence sans repasser par l'approche.
    fn after(&self, (k, laps): (usize, u32)) -> Option<(usize, u32)> {
        if k + 1 < self.spots.len() {
            return Some((k + 1, laps));
        }
        let first = self.lead.route().approach_m();
        let k = self.spots.partition_point(|s| s.along_m < first);
        (k < self.spots.len()).then_some((k, laps + 1))
    }
}

/// Avant le départ, un temps négatif : le drone de tête attend.
fn since_s(go_ns: Option<u64>, now_ns: u64) -> f64 {
    match go_ns {
        Some(go) if now_ns >= go => (now_ns - go) as f64 * 1e-9,
        _ => -1.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaseEnd {
    Won,
    /// Le drone de tête a disparu devant.
    Escaped,
    TimeUp,
    /// Chute, sans reprise restante.
    Fallen,
}

/// État à afficher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChaseView {
    /// Le long du tracé ; négatif devant le drone de tête.
    pub gap_m: f64,
    /// Écart tenu depuis tant de temps.
    pub held_ns: u64,
    /// Temps de vol restant.
    pub left_ns: u64,
    /// Reprises restantes.
    pub again: u32,
    /// Trop loin du tracé : la place du joueur ne bouge plus.
    pub off: bool,
    /// Un portique manqué attend : l'écart tenu ne compte plus.
    pub missed: bool,
    pub end: Option<ChaseEnd>,
    /// Place d'où est parti le drone de tête, et quand. `None` : il attend le joueur.
    pub start: u32,
    pub go_ns: Option<u64>,
}

/// Ce que la poursuite lit d'un pas en vol.
pub(crate) struct ChaseFacts {
    /// Temps de jeu à la fin du pas.
    pub ns: u64,
    pub position: DVec3,
    pub speed_mps: f64,
    pub armed: bool,
    pub takeoff: bool,
    pub crashed: bool,
    pub left_map: bool,
    /// Pas de suite sans contact.
    pub free_steps: u32,
    /// Portiques attendus franchis pendant ce pas.
    pub passed: usize,
}

/// Depuis le départ, ou depuis la dernière reprise.
#[derive(Clone, Copy, Debug)]
struct Run {
    /// D'où est parti ce vol, et dernière place franchie : rang et tours.
    from: (usize, u32),
    spot: (usize, u32),
    again: u32,
    takeoff_ns: Option<u64>,
    go_ns: Option<u64>,
    last: Option<DVec3>,
    /// Le long du tracé, tours compris.
    place_m: f64,
    off: bool,
    /// Portiques franchis, tours compris.
    passed: usize,
    gap_m: f64,
    held_ns: u64,
    lost_ns: u64,
    /// Toutes reprises comprises.
    flown_ns: u64,
    hit: bool,
    down_steps: u32,
    fallen: bool,
    asked: bool,
    end: Option<ChaseEnd>,
}

pub(crate) struct Chase {
    setup: Arc<ChaseSetup>,
    run: Run,
}

impl Chase {
    pub fn new(setup: Arc<ChaseSetup>) -> Self {
        let run = Self::fresh(&setup, (0, 0), setup.level.again, 0);
        Self { setup, run }
    }

    fn fresh(setup: &ChaseSetup, from: (usize, u32), again: u32, flown_ns: u64) -> Run {
        let place_m = setup.spot_m(from);
        Run {
            from,
            spot: from,
            again,
            takeoff_ns: None,
            go_ns: None,
            last: None,
            place_m,
            off: false,
            passed: setup.passed_at(from),
            gap_m: AHEAD_M,
            held_ns: 0,
            lost_ns: 0,
            flown_ns,
            hit: false,
            down_steps: 0,
            fallen: false,
            asked: false,
            end: None,
        }
    }

    pub fn step(&mut self, f: &ChaseFacts) {
        let from = self.run.last.replace(f.position);
        if self.run.end.is_some() || self.run.fallen {
            return;
        }
        self.run.passed += f.passed;
        if let Some(from) = from {
            self.follow(from, f.position);
        }
        self.reach();
        self.measure(since_s(self.run.go_ns, f.ns));
        if f.takeoff && self.run.takeoff_ns.is_none() {
            self.run.takeoff_ns = Some(f.ns);
        }
        let Some(takeoff_ns) = self.run.takeoff_ns else {
            return;
        };
        let ready = self.run.place_m >= self.setup.spot_m(self.run.from) + LINE_M
            || f.ns - takeoff_ns >= PATIENCE_NS;
        if ready && self.run.go_ns.is_none() {
            self.run.go_ns = Some(f.ns);
        }
        if self.run.go_ns.is_some() {
            self.count(since_s(self.run.go_ns, f.ns));
        }
        self.fall(f);
    }

    /// Place du joueur, de proche en proche : une autre branche de la boucle ne l'attire jamais.
    fn follow(&mut self, from: DVec3, to: DVec3) {
        let route = self.setup.lead.route();
        let run = &mut self.run;
        let far = |place_m: f64| route.dot(place_m).at.distance(to) > OFF_M;
        if run.off && far(run.place_m) {
            return;
        }
        let most = CATCH_UP * from.distance(to);
        let (low, high) = ((run.place_m - most).max(0.0), run.place_m + most);
        for _ in 0..SEARCHES {
            let here = route.dot(run.place_m);
            let gap = (to - here.at).dot(here.direction);
            run.place_m = (run.place_m + gap).clamp(low, high);
        }
        run.off = far(run.place_m);
    }

    fn missed(&self) -> bool {
        let (count, run) = (self.setup.gates.len(), &self.run);
        let laps = (run.passed / count) as f64 * self.setup.lead.route().lap_m();
        run.place_m > self.setup.gates[run.passed % count] + laps + MISSED_M
    }

    /// Une place franchie en sautant un portique ne compte pas : la reprise le ferait oublier.
    fn reach(&mut self) {
        if self.run.off {
            return;
        }
        while let Some(next) = self.setup.after(self.run.spot)
            && self.setup.spot_m(next) <= self.run.place_m
            && self.setup.passed_at(next) <= self.run.passed
        {
            self.run.spot = next;
        }
    }

    fn measure(&mut self, time_s: f64) {
        let (run, lead) = (&mut self.run, &self.setup.lead);
        let laps_m = f64::from(run.from.1) * lead.route().lap_m();
        let ahead = lead.motion(run.from.0, time_s).along_m + laps_m;
        run.gap_m = ahead - run.place_m;
    }

    /// Un pas depuis le départ du drone de tête.
    fn count(&mut self, time_s: f64) {
        let missed = self.missed();
        let (run, lead) = (&mut self.run, &self.setup.lead);
        run.flown_ns += STEP_NS;
        // Les premiers mètres sont donnés : ils ne comptent pas.
        if time_s >= lead.launch_s(run.from.0) && !run.off && !missed {
            if run.gap_m > NEAR_M {
                run.held_ns = 0;
            } else if run.gap_m >= 0.0 {
                run.held_ns += STEP_NS;
            }
        }
        run.lost_ns = if run.gap_m > FAR_M {
            run.lost_ns + STEP_NS
        } else {
            0
        };
        run.end = if run.held_ns >= HOLD_NS {
            Some(ChaseEnd::Won)
        } else if run.lost_ns >= LOST_NS {
            Some(ChaseEnd::Escaped)
        } else if run.flown_ns >= LIMIT_NS {
            Some(ChaseEnd::TimeUp)
        } else {
            None
        };
    }

    /// Un frôlement ne termine rien : il faut un choc, puis un drone qui ne vole plus.
    fn fall(&mut self, f: &ChaseFacts) {
        let run = &mut self.run;
        run.hit |= f.crashed;
        let down = f.free_steps < CONTACT_STEPS && f.speed_mps < DOWN_MPS;
        run.down_steps = if down { run.down_steps + 1 } else { 0 };
        let stuck = !f.armed || run.down_steps >= DOWN_STEPS;
        if run.end.is_some() || !(f.left_map || run.hit && stuck) {
            return;
        }
        if run.again == 0 {
            run.end = Some(ChaseEnd::Fallen);
        } else {
            run.fallen = true;
        }
    }

    /// Aucune reprise encore : avant le premier pas en vol, toute la partie est à jouer.
    pub fn is_fresh(&self) -> bool {
        self.run.again == self.setup.level.again
    }

    pub fn is_over(&self) -> bool {
        self.run.end.is_some()
    }

    /// Reprise à demander après une chute, une seule fois.
    pub fn request(&mut self) -> Option<Spot> {
        if !self.run.fallen || self.run.asked {
            return None;
        }
        self.run.asked = true;
        Some(self.setup.spots[self.run.spot.0])
    }

    /// Où reprendre si le joueur le demande maintenant. `None` : il recommence la partie.
    pub fn again(&self) -> Option<Spot> {
        let run = &self.run;
        let possible = run.end.is_none() && run.takeoff_ns.is_some() && run.again > 0;
        possible.then(|| self.setup.spots[run.spot.0])
    }

    /// Drone posé à la place donnée par [`Self::again`] ou [`Self::request`]. Rend le rang du
    /// passage attendu.
    pub fn resumed(&mut self) -> usize {
        let run = &self.run;
        let again = run.again.saturating_sub(1);
        self.run = Self::fresh(&self.setup, run.spot, again, run.flown_ns);
        self.run.passed % self.setup.gates.len()
    }

    /// Nouvelle partie, depuis le départ.
    pub fn restart(&mut self) {
        self.run = Self::fresh(&self.setup, (0, 0), self.setup.level.again, 0);
    }

    pub fn view(&self) -> ChaseView {
        let run = &self.run;
        ChaseView {
            gap_m: run.gap_m,
            held_ns: run.held_ns,
            left_ns: LIMIT_NS.saturating_sub(run.flown_ns),
            again: run.again,
            off: run.off,
            missed: self.missed(),
            end: run.end,
            start: run.from.0 as u32,
            go_ns: run.go_ns,
        }
    }
}
