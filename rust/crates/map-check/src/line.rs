//! Tracé : une courbe lisse et fermée par tous les passages, et la vitesse possible en chaque point.
use crate::drone::Drone;
use crate::rules::Limits;
use drone_course::{GateKind, Side};
use glam::{DVec3, dvec3};
use map_core::{Build, Document, PassDirection};

/// De quoi rester au large d'un mât ou d'une haie, au-delà de la marge [supposé].
const WIDE_M: f64 = 0.2;
/// Points d'un tour : 17 km pour un 5 pouces. Au-delà, le contrôle serait trop long.
const MAX_POINTS: f64 = 200_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub position_m: DVec3,
    /// Unitaire.
    pub direction: DVec3,
    /// Vers le centre du virage, en 1/m.
    pub curvature: DVec3,
    /// Distance depuis le début.
    pub along_m: f64,
    /// Vitesse possible, estimée.
    pub speed_mps: f64,
    pub time_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pass {
    /// Rang du point du tour où l'élément est franchi.
    pub point: usize,
    pub element: String,
    /// Faux pour un point de contournement.
    pub counted: bool,
}

/// Un tour, du premier passage jusqu'à lui-même, et l'arrivée depuis le départ.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// Le dernier point est au même endroit que le premier.
    pub points: Vec<Point>,
    pub passes: Vec<Pass>,
    /// Du départ, à hauteur de vol, au premier passage.
    pub approach: Vec<Point>,
}

/// Raison pour laquelle aucun tracé n'existe.
pub(crate) enum NoLine {
    Empty,
    /// Ces deux passages sont au même endroit.
    Together {
        element: String,
        at: DVec3,
        gap: f64,
        least: f64,
    },
    TooLong {
        length: f64,
        most: f64,
    },
}

struct Node {
    element: String,
    at: DVec3,
    /// Sens de passage imposé.
    axis: Option<DVec3>,
    counted: bool,
}

/// Place et direction, à un bout d'un morceau de courbe.
#[derive(Clone, Copy)]
struct End {
    at: DVec3,
    toward: DVec3,
    bend: DVec3,
}

/// Sens de passage et gauche d'un élément.
pub(crate) fn axes(azimuth_deg: f64, tilt_deg: f64) -> [DVec3; 2] {
    let ((sa, ca), (st, ct)) = (
        libm::sincos(azimuth_deg.to_radians()),
        libm::sincos(tilt_deg.to_radians()),
    );
    [dvec3(ca * ct, sa * ct, st), dvec3(-sa, ca, 0.0)]
}

fn nodes(document: &Document, build: &Build, off: f64) -> Vec<Node> {
    let passes = document.course.passes.iter();
    let node = passes.filter_map(|p| {
        if let Some((_, at)) = build.waypoints.iter().find(|w| w.0 == p.element) {
            return Some(Node {
                element: p.element.clone(),
                at: DVec3::from_array(*at),
                axis: None,
                counted: false,
            });
        }
        let gate = build.course.gate(&p.element)?;
        let [ahead, left] = axes(gate.azimuth_deg, gate.tilt_deg);
        let center = DVec3::from_array(gate.center_m);
        let at = match (gate.kind, gate.side) {
            (GateKind::Gate, _) => center,
            (GateKind::Flag, Some(Side::Right)) => center - left * off,
            (GateKind::Flag, _) => center + left * off,
            (GateKind::Hurdle, _) => center + DVec3::Z * (gate.height_m / 2.0 + off),
        };
        let forward = p.direction == PassDirection::Forward;
        Some(Node {
            element: p.element.clone(),
            at,
            axis: Some(if forward { ahead } else { -ahead }),
            counted: true,
        })
    });
    node.collect()
}

/// Direction au passage : l'axe du portique, sinon celle qui relie les voisins.
fn heading(before: DVec3, node: &Node, after: DVec3) -> DVec3 {
    let (a, b) = (node.at - before, after - node.at);
    // Le voisin le plus proche compte le plus.
    let free = a * b.length() / a.length() + b * a.length() / b.length();
    // Aller-retour : tout droit, puis demi-tour.
    node.axis
        .unwrap_or_else(|| free.normalize_or(a.normalize()))
}

/// Longueur de la tangente : exacte pour un arc de cercle jusqu'au demi-tour.
fn reach(a: &End, b: &End) -> f64 {
    let gap = b.at - a.at;
    let chord = gap.length();
    let cos = 0.5 * (a.toward + b.toward).dot(gap / chord);
    2.0 * chord / (1.0 + cos.max(0.0))
}

/// Courbure de la cubique au début puis à la fin d'un morceau.
fn cubic_bends(a: &End, b: &End) -> [DVec3; 2] {
    let l = reach(a, b);
    let gap = 6.0 * (b.at - a.at) / (l * l);
    [
        gap - (4.0 * a.toward + 2.0 * b.toward) / l,
        -gap + (2.0 * a.toward + 4.0 * b.toward) / l,
    ]
}

/// Ajoute les points du morceau, sans son début.
fn trace(a: &End, b: &End, step: f64, out: &mut Vec<Point>) {
    let l = reach(a, b);
    let (gap, v0, v1) = (b.at - a.at, a.toward * l, b.toward * l);
    let (a0, a1) = (a.bend * l * l, b.bend * l * l);
    let c3 = 10.0 * gap - 6.0 * v0 - 4.0 * v1 - 1.5 * a0 + 0.5 * a1;
    let c4 = -15.0 * gap + 8.0 * v0 + 7.0 * v1 + 1.5 * a0 - a1;
    let c5 = 6.0 * gap - 3.0 * v0 - 3.0 * v1 - 0.5 * a0 + 0.5 * a1;
    let count = (l / step).ceil().max(4.0) as u32;
    for k in 1..=count {
        let u = f64::from(k) / f64::from(count);
        let at = a.at + u * (v0 + u * (0.5 * a0 + u * (c3 + u * (c4 + u * c5))));
        let speed = v0 + u * (a0 + u * (3.0 * c3 + u * (4.0 * c4 + u * 5.0 * c5)));
        let accel = a0 + u * (6.0 * c3 + u * (12.0 * c4 + u * 20.0 * c5));
        let direction = speed.normalize_or(a.toward);
        let across = accel - direction * accel.dot(direction);
        let before = out
            .last()
            .map_or((a.at, 0.0), |p| (p.position_m, p.along_m));
        // Demi-tour sur place : la courbe repart en arrière, et sa courbure ne le dit pas.
        let back = out.last().is_some_and(|p| p.direction.dot(direction) < 0.0);
        let curvature = if back {
            direction.any_orthonormal_vector() / step
        } else {
            across / speed.length_squared().max(1e-9)
        };
        out.push(Point {
            position_m: at,
            direction,
            curvature,
            along_m: before.1 + at.distance(before.0),
            speed_mps: 0.0,
            time_s: 0.0,
        });
    }
}

fn first(end: &End) -> Point {
    Point {
        position_m: end.at,
        direction: end.toward,
        curvature: end.bend,
        along_m: 0.0,
        speed_mps: 0.0,
        time_s: 0.0,
    }
}

/// Entre ces deux éléments : plongeon, ou retour en sens inverse l'un au-dessus de l'autre.
/// 45° et « plus haut que loin » sont supposés : le document n'a pas de champ pour une figure.
fn is_figure(a: &Node, b: &Node) -> bool {
    let (Some(x), Some(y)) = (a.axis, b.axis) else {
        return false;
    };
    let steep = |d: DVec3| 2.0 * d.z * d.z >= 1.0;
    let gap = b.at - a.at;
    let stacked = gap.z * gap.z > gap.x * gap.x + gap.y * gap.y;
    steep(x) || steep(y) || (x.dot(y) < -0.5 && stacked)
}

/// Le tracé, et pour chaque point du tour s'il fait partie d'une figure.
pub(crate) fn line(
    document: &Document,
    build: &Build,
    drone: &Drone,
    limits: &Limits,
) -> Result<(Line, Vec<bool>), NoLine> {
    let nodes = nodes(document, build, limits.clearance + drone.radius_m + WIDE_M);
    let count = nodes.len();
    if !nodes.iter().any(|n| n.counted) {
        return Err(NoLine::Empty);
    }
    let next = |i: usize| (i + 1) % count;
    // Le drone n'a pas fini le premier passage qu'il est déjà dans le second [supposé].
    let least = 2.0 * drone.radius_m;
    for (i, n) in nodes.iter().enumerate() {
        let gap = n.at.distance(nodes[next(i)].at);
        if gap < least {
            return Err(NoLine::Together {
                element: nodes[next(i)].element.clone(),
                at: n.at,
                gap,
                least,
            });
        }
    }

    let mut ends: Vec<_> = (0..count)
        .map(|i| End {
            at: nodes[i].at,
            toward: heading(
                nodes[(i + count - 1) % count].at,
                &nodes[i],
                nodes[next(i)].at,
            ),
            bend: DVec3::ZERO,
        })
        .collect();
    let bends: Vec<_> = (0..count)
        .map(|i| cubic_bends(&ends[i], &ends[next(i)]))
        .collect();
    for (i, end) in ends.iter_mut().enumerate() {
        let across = |b: DVec3| b - end.toward * b.dot(end.toward);
        let (x, y) = (
            across(bends[(i + count - 1) % count][1]),
            across(bends[i][0]),
        );
        // Le virage le plus doux des deux, ou tout droit : un virage ne déborde pas sur le voisin.
        end.bend = if x.dot(y) <= 0.0 {
            DVec3::ZERO
        } else if x.length_squared() < y.length_squared() {
            x
        } else {
            y
        };
    }

    // Plus fin que le drone : aucun obstacle ne passe entre deux points.
    let step = 0.5 * drone.radius_m;
    let start = {
        let ground = DVec3::from_array(build.course.start.position_m);
        let height = ends[0].at.z.max(ground.z + drone.radius_m + limits.ground);
        let at = ground.with_z(height);
        End {
            at,
            toward: (ends[0].at - at).normalize_or(ends[0].toward),
            bend: DVec3::ZERO,
        }
    };
    let length: f64 = (0..count).map(|i| reach(&ends[i], &ends[next(i)])).sum();
    if length > MAX_POINTS * step {
        let most = MAX_POINTS * step;
        return Err(NoLine::TooLong { length, most });
    }

    let mut points = vec![first(&ends[0])];
    let mut figure = vec![false];
    let mut passes = vec![];
    let mut in_figure = false;
    for (i, node) in nodes.iter().enumerate() {
        passes.push(Pass {
            point: points.len() - 1,
            element: node.element.clone(),
            counted: node.counted,
        });
        if node.counted {
            let after = (1..=count).map(|k| &nodes[(i + k) % count]);
            let after = after.into_iter().find(|n| n.counted);
            in_figure = after.is_some_and(|n| is_figure(node, n));
        }
        trace(&ends[i], &ends[next(i)], step, &mut points);
        figure.resize(points.len(), in_figure);
    }
    let mut approach = vec![first(&start)];
    if start.at.distance(ends[0].at) > least {
        trace(&start, &ends[0], step, &mut approach);
    }

    let most = [document.course.v_max_mps, drone.top_speed_mps];
    let most = most.into_iter().fold(limits.fastest, f64::min);
    let felt = |figure: bool| {
        let g = if figure {
            limits.felt_figure
        } else {
            limits.felt
        };
        g * drone.gravity
    };
    let felt: Vec<_> = figure.iter().map(|f| felt(*f)).collect();
    let caps: Vec<_> = points
        .iter()
        .zip(&felt)
        .map(|(p, felt)| fastest(p, drone, *felt, most))
        .collect();
    paced(&mut points, drone, &felt, &caps, None);
    let felt = vec![limits.felt * drone.gravity; approach.len()];
    let caps: Vec<_> = approach
        .iter()
        .map(|p| fastest(p, drone, limits.felt * drone.gravity, points[0].speed_mps))
        .collect();
    paced(&mut approach, drone, &felt, &caps, Some(0.0));
    Ok((
        Line {
            points,
            passes,
            approach,
        },
        figure,
    ))
}

/// Accélération ressentie en travers du tracé, quand la vitesse ne change pas.
fn across(p: &Point, gravity: f64, speed: f64) -> f64 {
    let up = DVec3::Z - p.direction * p.direction.z;
    (p.curvature * speed * speed + up * gravity).length()
}

/// Vitesse la plus forte que ce virage permet.
pub(crate) fn fastest(p: &Point, drone: &Drone, felt: f64, most: f64) -> f64 {
    let fits = |v: f64| across(p, drone.gravity, v) <= felt.min(drone.felt_at(v));
    if fits(most) {
        return most;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..30 {
        let middle = 0.5 * (low + high);
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Remplit vitesses et durées : le plus vite possible sans dépasser l'accélération permise, ni en
/// virage, ni en freinant, ni en accélérant. Sans vitesse de départ, les bouts se rejoignent.
fn paced(points: &mut [Point], drone: &Drone, felt: &[f64], caps: &[f64], start: Option<f64>) {
    let mut v = caps.to_vec();
    let last = v.len() - 1;
    if let Some(start) = start {
        v[0] = start;
    }
    // Reste pour changer de vitesse, en avant (+1) ou en freinant (−1).
    let push = |i: usize, v: f64, sign: f64| {
        let limit = felt[i].min(drone.felt_at(v));
        let side = across(&points[i], drone.gravity, v);
        let room = (limit * limit - side * side).max(0.0).sqrt();
        (room - sign * drone.gravity * points[i].direction.z).max(0.0)
    };
    let gap = |i: usize| points[i + 1].along_m - points[i].along_m;
    let reach = |v: f64, a: f64, d: f64| (v * v + 2.0 * a * d).sqrt();
    // Deux tours : le second part de la vraie vitesse au point commun.
    for _ in 0..if start.is_some() { 1 } else { 2 } {
        if start.is_none() {
            v[0] = v[0].min(v[last]);
        }
        for i in 0..last {
            v[i + 1] = v[i + 1].min(reach(v[i], push(i, v[i], 1.0), gap(i)));
        }
        if start.is_none() {
            v[last] = v[last].min(v[0]);
        }
        for i in (0..last).rev() {
            v[i] = v[i].min(reach(v[i + 1], push(i + 1, v[i + 1], -1.0), gap(i)));
        }
    }
    let gaps: Vec<_> = (0..last).map(gap).collect();
    let mut time = 0.0;
    for (i, p) in points.iter_mut().enumerate() {
        if i > 0 {
            time += 2.0 * gaps[i - 1] / (v[i] + v[i - 1]).max(1e-3);
        }
        p.speed_mps = v[i];
        p.time_s = time;
    }
}
