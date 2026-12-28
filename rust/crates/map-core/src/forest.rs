//! Forêt de troncs autour de la ligne de vol : le tracé d'abord, les arbres ensuite.
use crate::curve::{Dot, End, ends, first, nodes, trace};
use crate::document::{ForestParams, SolidBranches};
use crate::layout::{Object, Placed, TREES, WOOD, draw, mm};
use crate::shape::{bent, lying, tapered};
use crate::terrain::{Ground, Rect, footprint};
use crate::tops::{JOINT_M, TOPS};
use crate::{Code, Document, MapError};
use drone_course::Gate;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

/// Écart au large d'un drapeau ou d'une haie : celui d'un 5 pouces, quel que soit le drone du
/// joueur, sinon la carte changerait avec lui [supposé].
const OFF_M: f64 = 1.18;
/// Pas du tracé.
const STEP_M: f64 = 0.25;
/// Côté d'une case du semis.
const CELL_M: f64 = 2.0;
/// Jusqu'à cette distance du couloir, les arbres sont deux fois plus serrés [à caler].
const EDGE_M: f64 = 3.0;
const EDGE_DENSITY: f64 = 2.0;
/// Écart gardé avec un portique ou un bâtiment [supposé].
const APART_M: f64 = 0.3;
/// Autour du départ [supposé].
const START_M: f64 = 2.0;
/// Le tronc continue sous le sol, qui peut être en pente [supposé].
const ROOT_M: f64 = 1.0;
/// Rayons des troncs, en part du rayon demandé, et rayon en haut d'un tronc [à caler].
const SIZES: [f64; 5] = [0.6, 0.7, 0.8, 0.9, 1.0];
const TOP: f64 = 0.75;
/// Marge du profil standard et rayon d'un 5 pouces, entre le tracé et un tronc couché.
const OVER_M: f64 = 1.0;
/// Un tronc couché dépasse d'autant de chaque côté du couloir [supposé].
const LOG_PAST_M: f64 = 1.5;
/// Un arbre dans l'axe d'un virage n'est pas cherché plus loin [supposé].
const AHEAD_M: f64 = 30.0;
/// Hauteur de l'axe d'un tronc couché, en rayons, sur le sol le plus bas sous lui. Son bout le plus
/// mince fait `TOP` rayon : il s'enfonce un peu, et ne flotte nulle part.
const SUNK: f64 = 0.7;
/// Relief admis sous un tronc couché, en rayons : au-delà, il disparaîtrait dans la bosse [supposé].
const UNEVEN: f64 = 0.5;
/// Part de la place que des arbres semés au hasard peuvent remplir en gardant leur écart.
const FULL: f64 = 0.9;
/// Écart entre deux arbres, en rayons du plus gros tronc [supposé].
const SPREAD: f64 = 2.2;

/// Trait au sol dont aucun tronc n'approche à moins de `clear`.
struct Line {
    ends: [DVec2; 2],
    clear: f64,
}

impl Line {
    fn distance(&self, p: DVec2) -> f64 {
        let [a, b] = self.ends;
        let along = b - a;
        let t = (p - a).dot(along) / along.length_squared().max(1e-12);
        p.distance(a + along * t.clamp(0.0, 1.0)) - self.clear
    }
}

/// Distance entre deux traits au sol, nulle s'ils se croisent.
fn between(a: [DVec2; 2], b: [DVec2; 2]) -> f64 {
    let side = |[a, b]: [DVec2; 2], p: DVec2| (b - a).perp_dot(p - a);
    let crossed = side(a, b[0]) * side(a, b[1]) < 0.0 && side(b, a[0]) * side(b, a[1]) < 0.0;
    if crossed {
        return 0.0;
    }
    let from = |ends, points: [DVec2; 2]| points.map(|p| Line { ends, clear: 0.0 }.distance(p));
    let [w, x] = from(a, b);
    let [y, z] = from(b, a);
    w.min(x).min(y).min(z)
}

/// Densité la plus forte, loin du couloir, que ces troncs permettent : au bord, elle double.
pub fn densest(trunk_radius_m: f64) -> f64 {
    let spacing = SPREAD * trunk_radius_m;
    10_000.0 * FULL / (EDGE_DENSITY * PI * spacing * spacing)
}

/// Le couloir, rangé par cases : seuls les traits proches comptent.
struct Corridor {
    cells: HashMap<[i64; 2], Vec<Line>>,
    side: f64,
}

impl Corridor {
    fn new(path: &[Dot], clear: f64, side: f64) -> Self {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for pair in path.windows(2) {
            let ends = [pair[0], pair[1]].map(|d| d.position_m.truncate());
            let cell = Self::cell(ends[0], side);
            cells.entry(cell).or_default().push(Line { ends, clear });
        }
        Self { cells, side }
    }

    fn cell(p: DVec2, side: f64) -> [i64; 2] {
        [(p.x / side).floor() as i64, (p.y / side).floor() as i64]
    }

    /// Distance au bord du couloir, négative dedans. Infinie au-delà d'une case.
    fn distance(&self, p: DVec2) -> f64 {
        let [i, j] = Self::cell(p, self.side);
        let near = (-1..=1).flat_map(|u| (-1..=1).map(move |v| [i + u, j + v]));
        near.filter_map(|c| self.cells.get(&c))
            .flatten()
            .map(|l| l.distance(p))
            .fold(f64::INFINITY, f64::min)
    }
}

/// Ce que la forêt évite.
struct Clearing {
    corridor: Corridor,
    lines: Vec<Line>,
    /// Du départ au premier portique ; un tronc couché peut s'y trouver.
    sight: Option<Line>,
    buildings: Vec<Rect>,
    size: DVec2,
}

impl Clearing {
    /// Distance de ce tronc au couloir, s'il a sa place ici.
    fn room(&self, p: DVec2, radius: f64) -> Option<f64> {
        let inside = p.cmpge(DVec2::ZERO).all() && p.cmple(self.size).all();
        let far = self.corridor.distance(p) - radius;
        let free = inside
            && far >= 0.0
            && self
                .lines
                .iter()
                .chain(&self.sight)
                .all(|l| l.distance(p) >= radius)
            && self.apart(p, radius);
        free.then_some(far)
    }

    fn apart(&self, p: DVec2, radius: f64) -> bool {
        let clear = |r: &Rect| r.distance(p.x, p.y) >= radius + APART_M;
        self.buildings.iter().all(clear)
    }
}

/// Un tour, et l'arrivée depuis le départ. Vide sans passage.
struct Flight {
    ends: Vec<End>,
    /// Rang du premier point de chaque morceau du tour.
    starts: Vec<usize>,
    lap: Vec<Dot>,
    approach: Vec<Dot>,
}

fn flight(
    d: &Document,
    gates: &[Gate],
    waypoints: &[(String, [f64; 3])],
    start: DVec2,
) -> Result<Flight, MapError> {
    let nodes = nodes(&d.course.passes, gates, waypoints, OFF_M);
    let count = nodes.len();
    let mut flight = Flight {
        ends: vec![],
        starts: vec![],
        lap: vec![],
        approach: vec![],
    };
    if count == 0 {
        return Ok(flight);
    }
    let next = |i: usize| (i + 1) % count;
    if let Some(i) = (0..count).find(|i| nodes[*i].at.distance(nodes[next(*i)].at) < STEP_M) {
        let message = format!(
            "est au même endroit que le passage d'avant, {} : la forêt n'a pas de tracé à suivre",
            nodes[i].element
        );
        let path = format!("course.passes[{}]", next(i));
        return Err(MapError::new(Code::InvalidOp, path, message));
    }
    let ends = ends(&nodes);
    flight.lap.push(first(&ends[0]));
    for i in 0..count {
        flight.starts.push(flight.lap.len() - 1);
        trace(&ends[i], &ends[next(i)], STEP_M, &mut flight.lap);
    }
    let at = start.extend(ends[0].at.z);
    if at.distance(ends[0].at) > STEP_M {
        let from = End {
            at,
            toward: (ends[0].at - at).normalize(),
            bend: DVec3::ZERO,
        };
        flight.approach.push(first(&from));
        trace(&from, &ends[0], STEP_M, &mut flight.approach);
    }
    flight.ends = ends;
    Ok(flight)
}

/// `path` : place de la couche dans le document, pour un refus.
pub fn placed(
    d: &Document,
    layer: &str,
    p: &ForestParams,
    ground: &Ground,
    course: (&[Gate], &[(String, [f64; 3])]),
    path: &str,
) -> Result<Placed, MapError> {
    let start = DVec2::from_array(d.course.start.xy_m.map(mm));
    let flight = flight(d, course.0, course.1, start)?;
    let half = p.corridor_m / 2.0;
    let widest = half + p.trunk_radius_m + EDGE_M + STEP_M;
    let whole: Vec<_> = flight.approach.iter().chain(&flight.lap).copied().collect();
    let mut lines = vec![Line {
        ends: [start; 2],
        clear: START_M,
    }];
    // Le premier portique se voit depuis le départ.
    let sight = flight.ends.first().map(|end| Line {
        ends: [start, end.at.truncate()],
        clear: half,
    });
    let frames = course.0.iter().map(|g| {
        let (s, c) = libm::sincos(g.azimuth_deg.to_radians());
        let (center, side) = (DVec3::from_array(g.center_m).truncate(), DVec2::new(-s, c));
        let side = side * (g.width_m / 2.0);
        Line {
            ends: [center - side, center + side],
            clear: APART_M,
        }
    });
    lines.extend(frames);
    let mut clearing = Clearing {
        corridor: Corridor::new(&whole, half, widest),
        lines,
        sight,
        buildings: d
            .layers
            .iter()
            .filter_map(|l| footprint(&l.content))
            .collect(),
        size: DVec2::from_array(d.size_m),
    };

    let mut forest = Forest {
        layer,
        seed: d.seed,
        params: p,
        ground,
        objects: BTreeMap::new(),
    };
    let lying = forest.fallen(&flight, &whole, &clearing, path)?;
    clearing.lines.extend(lying);
    let ahead = forest.ahead(&flight, &clearing);
    forest.sown(&clearing, &ahead);
    Ok(Placed {
        origin: [0.0; 3],
        yaw_deg: 0.0,
        objects: forest.objects,
    })
}

struct Forest<'a> {
    layer: &'a str,
    seed: u64,
    params: &'a ForestParams,
    ground: &'a Ground,
    objects: BTreeMap<String, Object>,
}

struct Seedling {
    key: String,
    at: DVec2,
    /// Le plus petit garde sa place.
    rank: f64,
}

impl Forest<'_> {
    fn draw(&self, key: &str, usage: &str) -> f64 {
        draw(self.seed, key, usage)
    }

    fn radius(&self, key: &str) -> f64 {
        let k = (self.draw(key, "rayon") * SIZES.len() as f64) as usize;
        SIZES[k.min(SIZES.len() - 1)] * self.params.trunk_radius_m
    }

    fn stand(&mut self, key: String, at: DVec2) {
        let radius = self.radius(&key);
        let trunk = tapered(radius, TOP, [-ROOT_M, self.params.clear_trunk_m], WOOD);
        let yaw = mm(360.0 * self.draw(&key, "tour"));
        let at = [at.x, at.y, mm(self.ground.height(at.x, at.y))];
        if self.params.solid_branches == SolidBranches::Trunk {
            let model =
                ((self.draw(&key, "modele") * TOPS.len() as f64) as usize).min(TOPS.len() - 1);
            let top = bent(TOPS[model], TREES.start + model as u32);
            let yaw = mm(360.0 * self.draw(&key, "cime"));
            let at = [at[0], at[1], mm(at[2] + self.params.clear_trunk_m)];
            let top = Object::mesh(top, at, yaw).scaled(TOP * radius / JOINT_M);
            self.objects.insert(format!("{key}/cime"), top);
        }
        self.objects.insert(key, Object::mesh(trunk, at, yaw));
    }

    /// Troncs couchés en travers du couloir, un au plus entre deux passages, là où le tracé les
    /// survole d'assez haut. Rend leur place au sol.
    fn fallen(
        &mut self,
        flight: &Flight,
        whole: &[Dot],
        clearing: &Clearing,
        path: &str,
    ) -> Result<Vec<Line>, MapError> {
        let asked = self.params.fallen_trunks as usize;
        if asked == 0 || flight.lap.is_empty() {
            return Ok(vec![]);
        }
        let radius = SIZES[0] * self.params.trunk_radius_m;
        let half = self.params.corridor_m / 2.0 + LOG_PAST_M;
        let mut found = vec![];
        let (mut blocked, mut uneven, mut low) = (0, 0, 0);
        for (i, from) in flight.starts.iter().enumerate() {
            let key = format!("{}/couche/{i}", self.layer);
            let to = flight.starts.get(i + 1).copied();
            let to = to.unwrap_or(flight.lap.len() - 1);
            let part = 0.35 + 0.3 * self.draw(&key, "place");
            let dot = flight.lap[from + ((to - from) as f64 * part) as usize];
            let center = dot.position_m.truncate();
            let Some(ahead) = dot.direction.truncate().try_normalize() else {
                // À la verticale : rien ne se met en travers.
                low += 1;
                continue;
            };
            let side = ahead.perp() * half;
            let ends = [center - side, center + side];
            let inside = ends
                .iter()
                .all(|p| p.cmpge(DVec2::ZERO).all() && p.cmple(clearing.size).all());
            let mut lines = clearing.lines.iter();
            let clear = lines.all(|l| between(ends, l.ends) - l.clear > radius);
            if !inside || !clear || !clearing.apart(center, half) {
                blocked += 1;
                continue;
            }
            let steps = (2.0 * half / STEP_M).ceil() as u32;
            let along_it =
                (0..=steps).map(|k| ends[0].lerp(ends[1], f64::from(k) / f64::from(steps)));
            let floor = along_it.map(|p| self.ground.height(p.x, p.y));
            let (foot, top) = floor.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), z| {
                (a.min(z), b.max(z))
            });
            if top - foot > UNEVEN * radius {
                uneven += 1;
                continue;
            }
            let z = foot + SUNK * radius;
            let axis = ends.map(|p| p.extend(z));
            let over = |w: &Dot| along(axis, w.position_m) >= radius + OVER_M;
            if !whole.iter().all(over) {
                low += 1;
                continue;
            }
            let yaw = mm(libm::atan2(side.y, side.x).to_degrees());
            found.push((self.draw(&key, "rang"), key, center.extend(z), yaw, ends));
        }
        if found.len() < asked {
            let message = format!(
                "vaut {asked}, mais {} places conviennent, sur {} passages. Tracé trop bas : {low} (il faut {:.1} m du sol au moins) ; sol en pente : {uneven} ; portique, départ, bâtiment ou bord trop près : {blocked}. En demander moins, ou corriger ces places",
                found.len(),
                flight.starts.len(),
                (SUNK + 1.0 + UNEVEN) * radius + OVER_M
            );
            let path = format!("{path}.params.fallen_trunks");
            return Err(MapError::new(Code::InvalidOp, path, message));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(asked);
        let trunk = lying(tapered(radius, TOP, [-half, half], WOOD));
        let mut lines = vec![];
        for (_, key, at, yaw, ends) in found {
            let at = at.to_array().map(mm);
            let object = Object::mesh(trunk.clone(), at, yaw);
            self.objects.insert(key, object);
            lines.push(Line {
                ends,
                clear: radius,
            });
        }
        Ok(lines)
    }

    /// Un arbre droit devant chaque virage, au-delà du couloir : il oblige à tourner.
    fn ahead(&mut self, flight: &Flight, clearing: &Clearing) -> Vec<DVec2> {
        let mut stands: Vec<DVec2> = vec![];
        if self.params.density_per_ha == 0.0 {
            return stands;
        }
        for (i, end) in flight.ends.iter().enumerate() {
            let key = format!("{}/virage/{i}", self.layer);
            let radius = self.radius(&key);
            let Some(ahead) = end.toward.truncate().try_normalize() else {
                continue;
            };
            let steps = (AHEAD_M / STEP_M) as u32;
            let on = |k: u32| end.at.truncate() + ahead * (f64::from(k) * STEP_M);
            let on = |k: u32| DVec2::from_array(on(k).to_array().map(mm));
            // Le premier bord du couloir : au-delà, l'arbre serait caché.
            let Some(at) = (1..=steps)
                .map(on)
                .find(|p| clearing.corridor.distance(*p) >= radius)
            else {
                continue;
            };
            let apart = stands.iter().all(|s| s.distance(at) >= self.spacing());
            if apart && clearing.room(at, radius).is_some() {
                self.stand(key, at);
                stands.push(at);
            }
        }
        stands
    }

    /// Écart le plus petit entre deux arbres semés.
    fn spacing(&self) -> f64 {
        let edge = EDGE_DENSITY * self.params.density_per_ha / 10_000.0;
        let wide = SPREAD * self.params.trunk_radius_m;
        (0.4 / edge.sqrt()).max(wide).min(CELL_M)
    }

    /// Le semis. Chaque case tire ses candidats de la graine ; un arbre n'est écarté que par un
    /// voisin : déplacer un portique ne change que les arbres proches.
    fn sown(&mut self, clearing: &Clearing, ahead: &[DVec2]) {
        let density = self.params.density_per_ha / 10_000.0;
        if density == 0.0 {
            return;
        }
        let spacing = self.spacing();
        let disc = PI * spacing * spacing;
        // Candidats qu'il faut, par m², pour qu'il en reste `density` une fois écartés.
        let needed = |density: f64| -libm::log(1.0 - (density * disc).min(FULL)) / disc;
        // Plusieurs places par arbre : le nombre d'une case à l'autre varie comme au hasard.
        let slots = (4.0 * needed(EDGE_DENSITY * density) * CELL_M * CELL_M).ceil();
        let count = [clearing.size.x, clearing.size.y].map(|s| (s / CELL_M).ceil() as i64);
        let mut cells: BTreeMap<[i64; 2], Vec<Seedling>> = BTreeMap::new();
        for (i, j) in (0..count[0]).flat_map(|i| (0..count[1]).map(move |j| (i, j))) {
            for n in 0..slots as u32 {
                let key = format!("{}/{i}_{j}/{n}", self.layer);
                let on = |cell: i64, axis| mm((cell as f64 + self.draw(&key, axis)) * CELL_M);
                let at = DVec2::new(on(i, "x"), on(j, "y"));
                let Some(far) = clearing.room(at, self.radius(&key)) else {
                    continue;
                };
                let here = density * if far < EDGE_M { EDGE_DENSITY } else { 1.0 };
                let share = needed(here) * CELL_M * CELL_M / slots;
                let crowded = ahead.iter().any(|a| a.distance(at) < spacing);
                if self.draw(&key, "pousse") < share && !crowded {
                    let rank = self.draw(&key, "rang");
                    cells
                        .entry([i, j])
                        .or_default()
                        .push(Seedling { key, at, rank });
                }
            }
        }
        let mut kept = vec![];
        for ([i, j], here) in &cells {
            for s in here {
                let near = (-1..=1).flat_map(|u| (-1..=1).map(move |v| [i + u, j + v]));
                let mut near = near.filter_map(|c| cells.get(&c)).flatten();
                let first = |o: &Seedling| {
                    o.key != s.key && o.rank <= s.rank && o.at.distance(s.at) < spacing
                };
                if !near.any(first) {
                    kept.push((s.key.clone(), s.at));
                }
            }
        }
        for (key, at) in kept {
            self.stand(key, at);
        }
    }
}

/// Distance d'un point à un segment.
fn along([a, b]: [DVec3; 2], p: DVec3) -> f64 {
    let along = b - a;
    let t = (p - a).dot(along) / along.length_squared().max(1e-12);
    p.distance(a + along * t.clamp(0.0, 1.0))
}
