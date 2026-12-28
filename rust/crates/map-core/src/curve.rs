//! Ligne de vol : une courbe lisse et fermée par tous les passages. Ni drone, ni vitesse.
use crate::{PassDirection, PassDoc};
use drone_course::{Gate, GateKind, Side};
use glam::{DVec3, dvec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub position_m: DVec3,
    /// Unitaire.
    pub direction: DVec3,
    /// Vers le centre du virage, en 1/m.
    pub curvature: DVec3,
    /// Distance depuis le début.
    pub along_m: f64,
}

/// Passage ou point de contournement, dans l'ordre du tour.
pub struct Node {
    pub element: String,
    pub at: DVec3,
    /// Sens de passage imposé.
    pub axis: Option<DVec3>,
    /// Faux pour un point de contournement.
    pub counted: bool,
}

/// Place et direction, à un bout d'un morceau de courbe.
#[derive(Clone, Copy)]
pub struct End {
    pub at: DVec3,
    pub toward: DVec3,
    pub bend: DVec3,
}

/// Sens de passage et gauche d'un élément.
pub fn axes(azimuth_deg: f64, tilt_deg: f64) -> [DVec3; 2] {
    let ((sa, ca), (st, ct)) = (
        libm::sincos(azimuth_deg.to_radians()),
        libm::sincos(tilt_deg.to_radians()),
    );
    [dvec3(ca * ct, sa * ct, st), dvec3(-sa, ca, 0.0)]
}

/// Les passages, à leur place. `off` : distance au large d'un drapeau ou au-dessus d'une haie.
pub fn nodes(
    passes: &[PassDoc],
    gates: &[Gate],
    waypoints: &[(String, [f64; 3])],
    off: f64,
) -> Vec<Node> {
    let node = passes.iter().filter_map(|p| {
        if let Some((_, at)) = waypoints.iter().find(|w| w.0 == p.element) {
            return Some(Node {
                element: p.element.clone(),
                at: DVec3::from_array(*at),
                axis: None,
                counted: false,
            });
        }
        let gate = gates.iter().find(|g| g.id == p.element)?;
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
pub fn reach(a: &End, b: &End) -> f64 {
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

/// Direction et virage à chaque passage. Deux passages de suite ne sont jamais au même endroit.
pub fn ends(nodes: &[Node]) -> Vec<End> {
    let count = nodes.len();
    let next = |i: usize| (i + 1) % count;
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
    ends
}

/// Ajoute les points du morceau, sans son début.
pub fn trace(a: &End, b: &End, step: f64, out: &mut Vec<Dot>) {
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
        out.push(Dot {
            position_m: at,
            direction,
            curvature,
            along_m: before.1 + at.distance(before.0),
        });
    }
}

/// Le premier point d'une courbe.
pub fn first(end: &End) -> Dot {
    Dot {
        position_m: end.at,
        direction: end.toward,
        curvature: end.bend,
        along_m: 0.0,
    }
}
