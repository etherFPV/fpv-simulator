//! Contrôle de jouabilité : départ, tracé, marges, virages, visibilité.
use crate::drone::Drone;
use crate::line::{Line, NoLine, Point, axes, fastest, line};
use crate::pivot::{moments, reversal};
use crate::rules::{
    CABLE_M, DURATION_SHARE, FLAT_M, Limits, PIVOT_S, RULES, SEEN_BEFORE_EXPERT_S, SEEN_BEFORE_S,
    VIEW_COS,
};
use crate::space::{Hit, Kind, Space};
use drone_course::{Crossing, Gate, GateKind};
use glam::DVec3;
use map_core::{Build, Document, Profile};
use map_format::{Check, CheckedDrone, Level, Problem, Report};
use std::collections::BTreeMap;

const MAX_PROBLEMS: usize = 200;
/// Au-delà, deux bords d'un même objet ne forment plus une ouverture [supposé].
const WIDEST_OPENING_M: f64 = 10.0;
/// Pas de contrôle du sol le long du bord bas d'une ouverture.
const EDGE_STEP_M: f64 = 0.25;
/// Hauteur de terrain cherchée au-dessus d'une ouverture.
const BURIED_M: f64 = 100.0;
/// Deux portiques plus proches que cela occupent la même place [supposé].
const NEAR_M: f64 = 0.1;
/// Profondeur cherchée sous le départ.
const DEEP_M: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub report: Report,
    /// Vide quand aucun tracé n'existe.
    pub line: Line,
}

/// Contrôle le parcours généré `build` de ce document.
pub fn check(document: &Document, build: &Build, drone: &Drone) -> Checked {
    let space = Space::new(document, build);
    let limits = drone.class.limits(document.profile);
    let mut judge = Judge {
        document,
        build,
        drone,
        limits,
        space,
        found: BTreeMap::new(),
    };
    // Le tracé d'abord : tout portique qu'il traverse compte, même oublié dans les passages.
    let free = build.course.is_free_flight();
    let line = (!free).then(|| line(document, build, drone, &limits));
    judge.overrides();
    if free {
        judge.forgotten_passes();
    }
    judge.openings(line.as_ref().and_then(|l| l.as_ref().ok()).map(|l| &l.0));
    judge.overlaps();
    judge.start();
    let line = match line {
        None => {
            judge.cables_at_start();
            Line::default()
        }
        Some(Ok((line, figure))) => {
            judge.line(&line, &figure);
            line
        }
        Some(Err(e)) => {
            judge.no_line(e);
            Line::default()
        }
    };
    judge.finish(line)
}

struct Judge<'a> {
    document: &'a Document,
    build: &'a Build,
    drone: &'a Drone,
    limits: Limits,
    space: Space,
    /// Le pire de chaque règle, pour chaque objet.
    found: BTreeMap<(Check, String), Problem>,
}

fn course_key(element: &str) -> String {
    format!("course/{element}")
}

/// Comme dans le manifeste du paquet. Vide si la carte ne s'écrit pas : aucun paquet ne l'aura.
fn map_hash(build: &Build) -> String {
    let course = build.course.to_json().unwrap_or_default();
    let hash = drone_course::map_hash(&build.scene.to_bytes(), course.as_bytes());
    map_format::tagged(&hash)
}

/// Montée tout droit du départ à la hauteur du tracé.
fn climb(start: DVec3, top: f64, step: f64) -> Vec<Point> {
    let high = (top - start.z).max(0.0);
    let steps = (high / step).ceil() as u32;
    let point = |k: u32| {
        let along_m = high * f64::from(k) / f64::from(steps.max(1));
        Point {
            position_m: start + DVec3::Z * along_m,
            direction: DVec3::Z,
            curvature: DVec3::ZERO,
            along_m,
            speed_mps: 0.0,
            time_s: 0.0,
        }
    };
    (0..=steps).map(point).collect()
}

/// Franchissement de ce portique entre deux points voisins du tracé.
fn through(gate: &Gate, a: &Point, b: &Point) -> Option<Crossing> {
    let reach = gate.width_m + gate.height_m;
    let far = a.position_m.distance_squared(gate.center_m.into()) > reach * reach;
    let [a, b] = [a, b].map(|p| p.position_m.to_array());
    (!far).then(|| gate.crossed(a, b))?
}

/// Le tracé, ou l'arrivée depuis le départ, passe-t-il dans ce portique ?
fn crosses(line: &Line, gate: &Gate) -> bool {
    let paths = [&line.points, &line.approach];
    let mut pairs = paths.into_iter().flat_map(|p| p.windows(2));
    pairs.any(|w| through(gate, &w[0], &w[1]).is_some())
}

/// Milieu d'une ouverture, et de là jusqu'à son bord gauche et à son bord haut.
fn opening(gate: &Gate) -> [DVec3; 3] {
    let [ahead, left] = axes(gate.azimuth_deg, gate.tilt_deg);
    let up = ahead.cross(left);
    let center = DVec3::from_array(gate.center_m);
    [center, left * gate.width_m / 2.0, up * gate.height_m / 2.0]
}

fn round(x: f64) -> f64 {
    (x * 1_000.0).round() / 1_000.0 + 0.0
}

impl Judge<'_> {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        check: Check,
        level: Level,
        object: String,
        at: DVec3,
        [measured, allowed]: [f64; 2],
        unit: &str,
        message: String,
    ) {
        let problem = Problem {
            check,
            level,
            object: object.clone(),
            position_m: at.to_array().map(round),
            measured: round(measured),
            allowed: round(allowed),
            unit: unit.into(),
            message,
        };
        let gap = |p: &Problem| (p.measured - p.allowed).abs();
        let key = (check, object);
        let worse =
            |old: &Problem| level < old.level || level == old.level && gap(&problem) > gap(old);
        if self.found.get(&key).is_none_or(worse) {
            self.found.insert(key, problem);
        }
    }

    fn overrides(&mut self) {
        let at = DVec3::from_array(self.build.course.start.position_m);
        for c in &self.build.conflicts {
            self.add(
                Check::Override,
                Level::Error,
                c.target.clone(),
                at,
                [1.0, 0.0],
                "retouche",
                format!("retouche {} non appliquée : {}", c.id, c.reason),
            );
        }
    }

    /// Un seul portique peut décorer un vol libre ; plusieurs ressemblent à un parcours.
    fn forgotten_passes(&mut self) {
        let gates = self.build.course.gates.iter();
        let count = gates.filter(|g| g.kind == GateKind::Gate).count();
        if count > 1 {
            self.add(
                Check::Empty,
                Level::Warning,
                "course".into(),
                DVec3::from_array(self.build.course.start.position_m),
                [count as f64, 1.0],
                "portiques",
                "vol libre avec plusieurs portiques : passages oubliés ?".into(),
            );
        }
    }

    fn openings(&mut self, line: Option<&Line>) {
        // Sans parcours, un portique n'est qu'un décor : son défaut se dit, sans rien arrêter.
        let free = self.build.course.is_free_flight();
        let level = if free { Level::Warning } else { Level::Error };
        for gate in &self.build.course.gates {
            let listed = self.build.course.passes.iter().any(|p| p.gate == gate.id);
            let used = free || listed || line.is_some_and(|l| crosses(l, gate));
            let size = gate.width_m.min(gate.height_m);
            if used && gate.kind == GateKind::Gate && size < self.limits.opening {
                self.add(
                    Check::Opening,
                    level,
                    course_key(&gate.id),
                    DVec3::from_array(gate.center_m),
                    [size, self.limits.opening],
                    "m",
                    "ouverture trop petite pour ce drone".into(),
                );
            } else if used && gate.kind == GateKind::Gate {
                self.buried(gate, level);
            }
        }
    }

    /// Hauteur d'ouverture qui reste au-dessus du sol, sur toute la largeur : en pente, le milieu
    /// peut être libre et un coin sous terre.
    fn buried(&mut self, gate: &Gate, level: Level) {
        let [center, left, up] = opening(gate);
        let steps = (gate.width_m / EDGE_STEP_M).ceil().max(1.0) as u32;
        let own = self.space.rank(&course_key(&gate.id));
        let mut worst = (gate.height_m, center);
        for k in 0..=steps {
            let side = 2.0 * f64::from(k) / f64::from(steps) - 1.0;
            let top = center + left * side + up;
            let down = -up.normalize();
            let hit = self.space.ray_past(top, down, gate.height_m, own);
            // Un autre obstacle dans l'ouverture relève des marges.
            let floor = hit.filter(|h| self.space.kind(h.object) == Kind::Ground);
            if let Some(h) = floor.filter(|h| h.distance < worst.0) {
                worst = (h.distance, h.point);
            }
            // Bord haut lui-même sous terre : le sol est au-dessus.
            let over = self.space.ray_past(top, DVec3::Z, BURIED_M, own);
            if over.is_some_and(|h| self.space.kind(h.object) == Kind::Ground) {
                worst = (0.0, top);
            }
        }
        if worst.0 < self.limits.opening {
            let values = [worst.0, self.limits.opening];
            self.add(
                Check::Opening,
                level,
                course_key(&gate.id),
                worst.1,
                values,
                "m",
                "ouverture en partie sous terre : la relever".into(),
            );
        }
    }

    /// Aucun bord d'un portique ne passe dans l'ouverture d'un autre.
    fn overlaps(&mut self) {
        let gates = self.build.course.gates.iter();
        let gates: Vec<_> = gates.filter(|g| g.kind == GateKind::Gate).collect();
        for (i, a) in gates.iter().enumerate() {
            for (j, b) in gates.iter().enumerate() {
                let far = DVec3::from_array(a.center_m).distance(DVec3::from_array(b.center_m));
                // Plus loin, aucun croisement n'est possible.
                let half = |g: &Gate| libm::hypot(g.width_m, g.height_m) / 2.0;
                let reach = half(a) + half(b);
                if i == j || far > reach {
                    continue;
                }
                let [center, left, up] = opening(b);
                // Un peu en dedans : deux portiques côte à côte ou empilés se touchent sans se gêner.
                let corner = |x: f64, y: f64| center + 0.98 * (left * x + up * y);
                let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)];
                let corners = corners.map(|(x, y)| corner(x, y));
                let [ahead, _] = axes(b.azimuth_deg, b.tilt_deg);
                let edges = (0..4).map(|k| (corners[k], corners[(k + 1) % 4]));
                // Presque dans le même plan, les bords ne se coupent pas : on avance un peu les coins.
                let through = corners.into_iter().chain([center]);
                let through = through.map(|c| (c - ahead * NEAR_M, c + ahead * NEAR_M));
                let inside = edges.chain(through).find(|(p, q)| {
                    let path = a.crossed(p.to_array(), q.to_array());
                    path.is_some()
                });
                if let Some((p, q)) = inside {
                    self.add(
                        Check::Overlap,
                        Level::Error,
                        course_key(&b.id),
                        (p + q) / 2.0,
                        [far, reach],
                        "m",
                        format!("traverse le portique {} : les écarter", a.id),
                    );
                }
            }
        }
    }

    fn start(&mut self) {
        let ground = DVec3::from_array(self.build.course.start.position_m);
        let free = self.limits.start_free;
        let center = ground + DVec3::Z * self.drone.radius_m;
        let solid = |k| !matches!(k, Kind::Ground | Kind::Slab);
        let near = self.space.nearest(center, free, solid);
        let slab = self.space.nearest(center, free, |k| k == Kind::Slab);
        for hit in near
            .into_iter()
            .chain(slab.filter(|h| !is_below(center, h)))
        {
            let object = self.space.key(hit.object).to_owned();
            let message = "obstacle trop près du départ".into();
            let values = [hit.distance, free];
            self.add(
                Check::StartSpace,
                Level::Error,
                object,
                hit.point,
                values,
                "m",
                message,
            );
        }

        // Au centre et sur un cercle, à mi-chemin du bord de la zone libre.
        let ring = (0..8).map(|k| {
            let [ahead, _] = axes(45.0 * f64::from(k), 0.0);
            ahead * free / 2.0
        });
        let lift = DVec3::Z * (self.drone.radius_m + self.limits.ground);
        let mut worst = (0.0, ground);
        for shift in ring.chain([DVec3::ZERO]) {
            let hit = self.space.ray(ground + shift + lift, -DVec3::Z, DEEP_M);
            let (step, at) = match hit {
                // Un poteau n'est pas un sol : la zone libre s'en charge.
                Some(h) if solid(self.space.kind(h.object)) => continue,
                Some(h) => ((h.point.z - ground.z).abs(), h.point),
                None => (DEEP_M, ground + shift),
            };
            if step > worst.0 {
                worst = (step, at);
            }
        }
        if worst.0 > FLAT_M {
            let message = "sol du départ absent ou pas plat".into();
            let values = [worst.0, FLAT_M];
            self.add(
                Check::StartGround,
                Level::Error,
                "start".into(),
                worst.1,
                values,
                "m",
                message,
            );
        }
    }

    /// En vol libre, le départ est le seul endroit où l'on sait que le drone passe.
    fn cables_at_start(&mut self) {
        let ground = DVec3::from_array(self.build.course.start.position_m);
        let center = ground + DVec3::Z * self.drone.radius_m;
        if let Some(hit) = self.space.nearest(center, CABLE_M, |k| k == Kind::Cable) {
            let object = self.space.key(hit.object).to_owned();
            let message = "câble près du départ : le baliser ou l'écarter".into();
            self.add(
                Check::Cable,
                Level::Warning,
                object,
                hit.point,
                [hit.distance, CABLE_M],
                "m",
                message,
            );
        }
    }

    fn no_line(&mut self, why: NoLine) {
        let start = DVec3::from_array(self.build.course.start.position_m);
        match why {
            NoLine::Empty => {
                let message = "aucun passage : remplir la liste passes, ou laps à 0 pour une carte de vol libre".into();
                self.add(
                    Check::Empty,
                    Level::Error,
                    "course".into(),
                    start,
                    [0.0, 1.0],
                    "passage",
                    message,
                );
            }
            NoLine::Together {
                element,
                at,
                gap,
                least,
            } => {
                let message = "au même endroit que le passage d'avant : ajouter entre les deux un point de contournement assez loin pour faire demi-tour ; sans place pour lui, ôter un des deux passages ou agrandir la pièce".into();
                let object = course_key(&element);
                self.add(
                    Check::Spacing,
                    Level::Error,
                    object,
                    at,
                    [gap, least],
                    "m",
                    message,
                );
            }
            NoLine::TooLong { length, most } => {
                let message = "tracé trop long pour être contrôlé".into();
                self.add(
                    Check::Length,
                    Level::Error,
                    "course".into(),
                    start,
                    [length, most],
                    "m",
                    message,
                );
            }
        }
    }

    fn line(&mut self, line: &Line, figure: &[bool]) {
        let gate = |id: &str| self.build.course.gate(id);
        let is_gate = |id: &str| gate(id).is_some_and(|g| g.kind == GateKind::Gate);
        let gates = line.passes.iter().filter(|p| is_gate(&p.element));
        let gates: Vec<_> = gates.map(|p| p.point).collect();
        let last = line.points.len() - 1;
        let names: Vec<_> = line
            .passes
            .iter()
            .map(|p| (p.point, p.element.as_str()))
            .collect();
        self.margins(&line.points, &gates, &names, None);

        let first = line.passes[0].element.as_str();
        let end = line.approach.len() - 1;
        let at_gate = if is_gate(first) { vec![end] } else { vec![] };
        let ground = DVec3::from_array(self.build.course.start.position_m);
        let start = ground + DVec3::Z * self.drone.radius_m;
        let climb = climb(
            start,
            line.approach[0].position_m.z,
            0.5 * self.drone.radius_m,
        );
        self.margins(&climb, &[], &[(climb.len() - 1, "départ")], Some(start));
        self.margins(&line.approach, &at_gate, &[(end, first)], Some(start));
        // 2 : l'arrivée aussi doit pouvoir tourner.
        self.turn(&line.approach, false, first);

        for (k, pass) in line.passes.iter().enumerate() {
            let (to, next) = line
                .passes
                .get(k + 1)
                .map_or((last, first), |p| (p.point, p.element.as_str()));
            self.turn(&line.points[pass.point..=to], figure[to], next);
        }
        for (k, pass) in line.passes.iter().enumerate() {
            if let Some(gate) = self.build.course.gate(&pass.element) {
                self.seen_in_flight(line, k, gate);
            }
        }
        if let Some((p, gate)) = line
            .passes
            .iter()
            .find_map(|p| Some((p, self.build.course.gate(&p.element)?)))
        {
            self.seen_from_start(line.points[p.point].position_m, gate);
        }
        self.unplanned(line);
        self.pivots(line);
        self.duration(line);
        self.outside(line);
    }

    /// Portiques traversés hors des passages prévus, dans un sens ou dans l'autre. Le vol d'essai
    /// (`drone-headless parcours`) compte les mêmes comme des fautes ; un drapeau ou une haie se
    /// croise de loin sans que cela compte.
    fn unplanned(&mut self, line: &Line) {
        // L'arrivée, un tour, puis de quoi finir le premier passage. Le point commun à deux
        // morceaux n'est gardé qu'une fois : son arrondi ferait un aller-retour dans le plan.
        let approach = &line.approach[..line.approach.len() - 1];
        let lap = &line.points[..line.points.len() - 1];
        let path: Vec<_> = approach
            .iter()
            .chain(lap)
            .chain(&line.points[..2])
            .collect();
        let first = (approach.len() + lap.len(), line.passes[0].element.as_str());
        let passes = line.passes.iter();
        let planned = passes.map(|p| (approach.len() + p.point, p.element.as_str()));
        let planned: Vec<_> = planned.chain([first]).collect();
        let build = self.build;
        let gates = build.course.gates.iter();
        for gate in gates.filter(|g| g.kind == GateKind::Gate) {
            let crossed = path.windows(2).enumerate();
            let crossed = crossed.filter_map(|(i, w)| Some((i, through(gate, w[0], w[1])?)));
            // Un passage prévu est un point du tracé : il se franchit juste avant ou juste après.
            let is_planned = |i: usize| {
                let mut all = planned.iter();
                all.any(|(k, id)| *id == gate.id && (*k == i || *k == i + 1))
            };
            let faults: Vec<_> = crossed.filter(|(i, _)| !is_planned(*i)).collect();
            let Some((i, c)) = faults.first() else {
                continue;
            };
            let after = planned.partition_point(|(k, _)| k <= i);
            let before = after.checked_sub(1).map_or("départ", |k| planned[k].1);
            let next = planned.get(after).map_or(first.1, |p| p.1);
            let way = if c.forward { "forward" } else { "backward" };
            let message = format!(
                "portique traversé en sens {way} entre {before} et {next}, sans passage prévu : ajouter ce passage, ou l'éviter par un point de contournement"
            );
            self.add(
                Check::Unplanned,
                Level::Error,
                course_key(&gate.id),
                path[*i].position_m.lerp(path[i + 1].position_m, c.t),
                [faults.len() as f64, 0.0],
                "passage",
                message,
            );
        }
    }

    /// Retournements trop brefs : le drone n'a pas le temps d'aller et de revenir, il dérive. A-t-il
    /// la place ?
    fn pivots(&mut self, line: &Line) {
        let path = moments(line, self.drone.gravity);
        for from in 0..path.len() {
            let Some((start, drift)) = reversal(&path[from..]) else {
                continue;
            };
            let begin = from + start;
            // Dériver, puis corriger : un pivot chacun.
            let until = path[begin].time_s + 2.0 * PIVOT_S;
            for m in path[begin..].iter().take_while(|m| m.time_s <= until) {
                let radius = self.drone.radius_m;
                let Some(hit) = self.space.nearest(m.at, radius + drift, |_| true) else {
                    continue;
                };
                let object = self.space.key(hit.object).to_owned();
                self.add(
                    Check::Pivot,
                    Level::Warning,
                    object,
                    m.at,
                    [hit.distance - radius, drift],
                    "m",
                    format!(
                        "le drone doit se retourner et revenir en moins de {PIVOT_S} s : il peut dériver jusqu'ici. Adoucir le tracé avant ce point, ou l'éloigner de l'obstacle"
                    ),
                );
            }
        }
    }

    fn outside(&mut self, line: &Line) {
        let [x, y] = self.document.size_m;
        let past = |p: &Point| {
            let at = p.position_m;
            [-at.x, -at.y, at.x - x, at.y - y]
                .into_iter()
                .fold(0.0, f64::max)
        };
        let points = line.points.iter().chain(&line.approach);
        let worst = points.max_by(|a, b| past(a).total_cmp(&past(b)));
        if let Some(p) = worst.filter(|p| past(p) > 0.0) {
            self.add(
                Check::OutsideMap,
                Level::Warning,
                "course".into(),
                p.position_m,
                [past(p), 0.0],
                "m",
                "le tracé sort de la carte".into(),
            );
        }
    }

    /// Marges et ouvertures le long d'un trajet. `gates` : points où un portique est franchi ;
    /// `names` : passages, pour situer un problème. Avec `start`, la zone libre du départ, une
    /// boule, est laissée de côté : elle a son propre contrôle. Sans, le trajet est une boucle.
    fn margins(
        &mut self,
        path: &[Point],
        gates: &[usize],
        names: &[(usize, &str)],
        start: Option<DVec3>,
    ) {
        let l = self.limits;
        let radius = self.drone.radius_m;
        let mut inside = gates.to_vec();
        let mut close = vec![];
        for (i, p) in path.iter().enumerate() {
            let at = p.position_m;
            if start.is_some_and(|s| at.distance(s) < l.start_free) {
                continue;
            }
            let cable = self.space.nearest(at, CABLE_M, |k| k == Kind::Cable);
            if let Some(hit) = cable {
                let object = self.space.key(hit.object).to_owned();
                let message = "câble près du tracé : le baliser ou l'écarter".into();
                self.add(
                    Check::Cable,
                    Level::Warning,
                    object,
                    hit.point,
                    [hit.distance, CABLE_M],
                    "m",
                    message,
                );
            }
            let around = radius + l.clearance;
            let solid = |k| !matches!(k, Kind::Ground | Kind::Slab);
            let hits = [
                self.space.nearest(at, around, solid),
                self.space.nearest(at, around, |k| k == Kind::Slab),
                self.space
                    .nearest(at, radius + l.ground, |k| k == Kind::Ground),
            ];
            // Un bord d'ouverture trop étroite est forcément proche.
            if (hits[0].is_some() || hits[1].is_some()) && self.surrounded(p) {
                inside.push(i);
            }
            close.extend(hits.into_iter().flatten().map(|h| (i, h)));
        }
        inside.sort_unstable();

        let length = path[path.len() - 1].along_m;
        // Longueur de trajet jusqu'au passage le plus proche, dans un sens ou l'autre.
        let gap = |i: usize, j: usize| {
            let d = (path[i].along_m - path[j].along_m).abs();
            if start.is_none() {
                d.min(length - d)
            } else {
                d
            }
        };
        for (i, hit) in close {
            let at = path[i].position_m;
            let floor = match self.space.kind(hit.object) {
                Kind::Ground => true,
                Kind::Slab => is_below(at, &hit) || l.ceiling_as_ground && is_above(at, &hit),
                _ => false,
            };
            let (check, allowed) = if floor {
                (Check::GroundClearance, l.ground)
            } else if near_any(&inside, i, l.zone, gap) {
                (Check::PassageClearance, l.in_passage)
            } else {
                (Check::Clearance, l.clearance)
            };
            let margin = hit.distance - radius;
            if margin >= allowed {
                continue;
            }
            let object = self.space.key(hit.object).to_owned();
            // Un portique trop petit est déjà refusé pour cela.
            if check == Check::PassageClearance
                && self.found.contains_key(&(Check::Opening, object.clone()))
            {
                continue;
            }
            let near = names
                .iter()
                .min_by(|a, b| gap(i, a.0).total_cmp(&gap(i, b.0)));
            let near = near.map_or("", |n| n.1);
            let what = if margin < 0.0 {
                "le drone touche"
            } else {
                "marge trop faible"
            };
            let message = format!(
                "{what}, à {:.1} m du passage {near}",
                at.distance(self.pass_place(near, path, names))
            );
            self.add(
                check,
                Level::Error,
                object,
                at,
                [margin, allowed],
                "m",
                message,
            );
        }
    }

    fn pass_place(&self, name: &str, path: &[Point], names: &[(usize, &str)]) -> DVec3 {
        let index = names.iter().find(|n| n.1 == name).map_or(0, |n| n.0);
        path[index].position_m
    }

    /// Le même objet est-il des deux côtés du trajet ? C'est alors une ouverture, dont la taille est
    /// contrôlée ici.
    fn surrounded(&mut self, p: &Point) -> bool {
        let left = DVec3::Z.cross(p.direction).normalize_or(DVec3::Y);
        let up = p.direction.cross(left);
        let sides = [left, up].map(|axis| {
            let look = |d| self.space.ray(p.position_m, d, WIDEST_OPENING_M);
            Some((look(axis)?, look(-axis)?))
        });
        // Dans un mur plein aussi, le même objet est des deux côtés : ce n'est pas une ouverture.
        let frame = sides.iter().flatten().find(|(a, b)| {
            let kind = self.space.kind(a.object);
            a.object == b.object && a.outside && b.outside && kind != Kind::Ground
        });
        let Some(object) = frame.map(|(a, _)| a.object) else {
            return false;
        };
        // Un portique du parcours donne déjà sa taille.
        if self.space.kind(object) != Kind::Course {
            let sizes = sides.iter().flatten().map(|(a, b)| a.distance + b.distance);
            let size = sizes.fold(f64::INFINITY, f64::min);
            if size < self.limits.opening {
                let object = self.space.key(object).to_owned();
                let message = "ouverture trop petite pour ce drone".into();
                let values = [size, self.limits.opening];
                self.add(
                    Check::Opening,
                    Level::Error,
                    object,
                    p.position_m,
                    values,
                    "m",
                    message,
                );
            }
        }
        true
    }

    fn turn(&mut self, path: &[Point], figure: bool, next: &str) {
        let l = self.limits;
        let (felt, slowest) = if figure {
            (l.felt_figure, l.slowest_figure)
        } else {
            (l.felt, l.slowest)
        };
        let speeds = path.iter().map(|p| {
            (
                fastest(p, self.drone, felt * self.drone.gravity, slowest),
                p,
            )
        });
        let Some((speed, p)) = speeds.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return;
        };
        if speed < slowest - 1e-6 {
            let radius = 1.0 / p.curvature.length();
            let message = format!(
                "virage de {radius:.2} m de rayon avant {next} : trop serré. Éloigner ou tourner un des deux passages, ou en écarter un point de contournement"
            );
            let object = course_key(next);
            self.add(
                Check::Turn,
                Level::Error,
                object,
                p.position_m,
                [speed, slowest],
                "m/s",
                message,
            );
        }
    }

    /// Une partie de l'ouverture au moins est-elle en vue ? Le portique lui-même ne se cache pas.
    fn sees(&self, from: DVec3, through: DVec3, gate: &Gate) -> bool {
        let [ahead, left] = axes(gate.azimuth_deg, gate.tilt_deg);
        let up = ahead.cross(left);
        let (w, h) = match gate.kind {
            GateKind::Gate => (0.35 * gate.width_m, 0.35 * gate.height_m),
            _ => (0.0, 0.0),
        };
        let own = self.space.rank(&course_key(&gate.id));
        [DVec3::ZERO, left * w, left * -w, up * h, up * -h]
            .into_iter()
            .any(|shift| {
                let to = through + shift - from;
                let far = to.length();
                far < 1e-6 || self.space.ray_past(from, to / far, far, own).is_none()
            })
    }

    fn seen_in_flight(&mut self, line: &Line, pass: usize, gate: &Gate) {
        let place = &line.points[line.passes[pass].point];
        let lap = line.points[line.points.len() - 1].time_s;
        let before = |t: f64| {
            let time = (place.time_s - t).rem_euclid(lap.max(1e-9));
            let i = line.points.partition_point(|p| p.time_s < time);
            &line.points[i.min(line.points.len() - 1)]
        };
        let wanted = match self.document.profile {
            Profile::Standard => SEEN_BEFORE_S,
            Profile::Expert => SEEN_BEFORE_EXPERT_S,
        };
        // Par dixièmes de seconde, du plus tôt au plus tard.
        let steps = (wanted * 10.0).round() as u32;
        let times = || (1..=steps).rev().map(|k| f64::from(k) / 10.0);
        let sees = |t: &f64| self.sees(before(*t).position_m, place.position_m, gate);
        let ahead = |t: &f64| {
            let p = before(*t);
            let to = (place.position_m - p.position_m).normalize_or(p.direction);
            to.dot(p.direction) >= VIEW_COS
        };
        let seen = times().find(sees).unwrap_or(0.0);
        let object = course_key(&gate.id);
        if seen < wanted {
            let late = seen < SEEN_BEFORE_EXPERT_S;
            let (level, allowed) = if late {
                (Level::Error, SEEN_BEFORE_EXPERT_S)
            } else {
                (Level::Warning, wanted)
            };
            let from = before(allowed).position_m;
            let hidden = self.hider(from, place.position_m, gate);
            let message = format!("caché par {hidden} jusqu'à {seen:.1} s du passage");
            self.add(
                Check::Hidden,
                level,
                object,
                from,
                [seen, allowed],
                "s",
                message,
            );
            return;
        }
        let framed = times().find(|t| sees(t) && ahead(t)).unwrap_or(0.0);
        if framed < wanted {
            let message = format!("hors du champ de vision jusqu'à {framed:.1} s du passage");
            let from = before(wanted).position_m;
            self.add(
                Check::OutOfView,
                Level::Warning,
                object,
                from,
                [framed, wanted],
                "s",
                message,
            );
        }
    }

    fn hider(&self, from: DVec3, to: DVec3, gate: &Gate) -> String {
        let far = from.distance(to).max(1e-9);
        let own = self.space.rank(&course_key(&gate.id));
        let hit = self.space.ray_past(from, (to - from) / far, far, own);
        hit.map_or("un obstacle", |h| self.space.key(h.object))
            .to_owned()
    }

    fn seen_from_start(&mut self, through: DVec3, gate: &Gate) {
        let start = &self.build.course.start;
        let from = DVec3::from_array(start.position_m) + DVec3::Z * self.drone.radius_m;
        let object = course_key(&gate.id);
        let to = through - from;
        let far = to.length();
        if !self.sees(from, through, gate) {
            let own = self.space.rank(&object);
            let hit = self.space.ray_past(from, to / far, far, own);
            let free = hit.map_or(0.0, |h| h.distance);
            let message = format!(
                "premier passage caché au départ par {}",
                self.hider(from, through, gate)
            );
            self.add(
                Check::Hidden,
                Level::Error,
                object,
                from,
                [free, far],
                "m",
                message,
            );
            return;
        }
        let [ahead, _] = axes(start.azimuth_deg, 0.0);
        let flat = to.with_z(0.0).normalize_or(ahead);
        if flat.dot(ahead) < VIEW_COS {
            let angle = libm::acos(flat.dot(ahead).max(-1.0)).to_degrees();
            let widest = libm::acos(VIEW_COS).to_degrees();
            let message = "le départ ne regarde pas vers le premier passage".into();
            self.add(
                Check::OutOfView,
                Level::Error,
                object,
                from,
                [angle, widest],
                "°",
                message,
            );
        }
    }

    fn duration(&mut self, line: &Line) {
        let lap = line.points[line.points.len() - 1].time_s;
        let wanted = self.document.course.target_lap_s;
        if (lap / wanted - 1.0).abs() <= DURATION_SHARE {
            return;
        }
        // On peut toujours voler moins vite, jamais plus vite que le tracé.
        let (level, message) = if lap > wanted {
            (
                Level::Error,
                "durée demandée plus courte que l'estimation, non prouvée : allonger target_lap_s ou raccourcir le tour",
            )
        } else {
            (
                Level::Warning,
                "tour estimé, non prouvé, bien plus court que la durée demandée",
            )
        };
        let at = line.points[0].position_m;
        self.add(
            Check::Duration,
            level,
            "course".into(),
            at,
            [lap, wanted],
            "s",
            message.into(),
        );
    }

    fn finish(self, line: Line) -> Checked {
        let mut problems: Vec<_> = self.found.into_values().collect();
        // Le tri garde l'ordre des règles, puis des objets.
        problems.sort_by_key(|p| p.level);
        let omitted = problems.len().saturating_sub(MAX_PROBLEMS) as u32;
        problems.truncate(MAX_PROBLEMS);
        let d = self.drone;
        let end = line.points.last();
        let report = Report {
            rules: RULES.into(),
            profile: match self.document.profile {
                Profile::Standard => "standard",
                Profile::Expert => "expert",
            }
            .into(),
            drone: CheckedDrone {
                id: d.id.clone(),
                class: d.class.name().into(),
                params_blake3: d.params_blake3.clone(),
                radius_m: round(d.radius_m),
                felt_max_g: round(self.limits.felt.min(d.thrust_mps2 / d.gravity)),
                speed_max_mps: round(self.limits.fastest.min(d.top_speed_mps)),
                // Aucune fiche n'est encore calée sur de vrais vols.
                calibrated: false,
            },
            free_flight: self.build.course.is_free_flight(),
            conditions: "Terre, vent nul, batterie pleine ; seuils à caler ; durée estimée, non prouvée pour cette carte".into(),
            map_hash: map_hash(self.build),
            lap_m: round(end.map_or(0.0, |p| p.along_m)),
            lap_s: round(end.map_or(0.0, |p| p.time_s)),
            problems,
            omitted,
        };
        Checked { report, line }
    }
}

/// La surface est sous le drone, à moins de 45° de la verticale.
fn is_below(at: DVec3, hit: &Hit) -> bool {
    at.z - hit.point.z >= 0.7 * hit.distance
}

fn is_above(at: DVec3, hit: &Hit) -> bool {
    hit.point.z - at.z >= 0.7 * hit.distance
}

/// Un des points triés est-il à moins de `zone` ? Les voisins suffisent, bouts de boucle compris.
fn near_any(sorted: &[usize], i: usize, zone: f64, gap: impl Fn(usize, usize) -> f64) -> bool {
    let k = sorted.partition_point(|j| *j < i);
    let around = [
        k.checked_sub(1),
        Some(k),
        Some(0),
        sorted.len().checked_sub(1),
    ];
    let mut around = around.into_iter().flatten().filter_map(|k| sorted.get(k));
    around.any(|j| gap(i, *j) <= zone)
}
