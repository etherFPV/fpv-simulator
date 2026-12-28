//! Points de contact entre le drone et un décor de triangles et de câbles.
//!
//! La normale vient des points les plus proches, donc du côté où se trouve le drone. Un appui
//! demande plusieurs points : sommets de la pièce au-dessus du triangle, et bords du triangle
//! sous une face de la pièce. Les bords intérieurs d'une surface plane ou creuse sont ignorés,
//! sinon le drone y accrocherait en glissant.
use crate::contact::{Contact, Contacts};
use crate::nearby::Nearby;
use crate::part::{Core, Part, Proximity, Separation, parts};
use crate::piece::Piece;
use arrayvec::ArrayVec;
use drone_params::DroneParams;
use glam::{DMat3, DQuat, DVec3};
use parry3d_f64::bounding_volume::Aabb;

/// Distance à partir de laquelle un point est suivi.
pub(crate) const SKIN: f64 = 2e-3;
/// Alignement au-delà duquel une face de la pièce est posée à plat (6°).
const ALIGNED: f64 = 0.995;

/// Position et orientation du drone, corps vers monde.
#[derive(Clone, Copy)]
pub(crate) struct Stance {
    pub position: DVec3,
    pub rotation: DMat3,
}

impl Stance {
    pub fn new(position: DVec3, attitude: DQuat) -> Self {
        Self {
            position,
            rotation: DMat3::from_quat(attitude),
        }
    }

    /// Décor vu du corps.
    pub fn view(&self, piece: &Piece) -> Piece {
        piece.seen_from(self.position, self.rotation.transpose())
    }

    /// Boîte du monde autour du noyau, élargie de `pad`.
    pub fn bounds(&self, part: &Part, pad: f64) -> Aabb {
        let axes = self.rotation.transpose();
        let half = part.extent([axes.x_axis, axes.y_axis, axes.z_axis]) + pad;
        let center = self.position + self.rotation * part.center;
        Aabb::new(center - half, center + half)
    }
}

/// Le drone est parti enfoncé : déplacement le plus court pour en sortir.
pub(crate) struct Stuck {
    pub way_out: DVec3,
}

/// Distances déjà cherchées pour les contacts : rang de la pièce, morceau du monde, résultat.
/// Le trajet part de la même pose ; les chercher encore était le plus cher d'un pas près du sol.
#[derive(Default)]
pub(crate) struct Known(ArrayVec<(usize, Piece, Separation), 32>);

impl Known {
    /// Valable pour la même pose. Une recherche plus large rend ce même résultat : la distance
    /// maximale ne sert qu'à l'arrêter plus tôt.
    pub fn get(&self, rank: usize, piece: &Piece) -> Option<Separation> {
        let same = |k: &&(usize, Piece, Separation)| k.0 == rank && k.1 == *piece;
        self.0.iter().find(same).map(|k| k.2)
    }
}

pub(crate) fn contacts(
    at: &Stance,
    p: &DroneParams,
    world: &Nearby,
    known: &mut Known,
) -> Result<Contacts, Stuck> {
    known.0.clear();
    let mut found = Contacts::new();
    let mut way_out: Option<DVec3> = None;
    for (rank, part) in parts(p).enumerate() {
        let area = at.bounds(&part, part.margin + SKIN);
        world.visit(&area, |piece| {
            let seen = at.view(piece);
            let max = part.margin + piece.radius + SKIN;
            match part.proximity(&seen, max) {
                Proximity::Far => {}
                Proximity::Near(s) => {
                    // Tout près de `max`, l'arrondi a pu arrêter la recherche. Dans ce cas, ou si
                    // la liste est pleine, le trajet cherchera lui-même.
                    if s.distance < max - 1e-6 {
                        let _ = known.0.try_push((rank, *piece, s));
                    }
                    Pair {
                        at,
                        world,
                        part: &part,
                        rank,
                        piece: &seen,
                        found: &mut found,
                    }
                    .touch(&s);
                }
                Proximity::Overlap => {
                    let exit = at.rotation * exit(p, &seen);
                    if way_out.is_none_or(|w| exit.length_squared() < w.length_squared()) {
                        way_out = Some(exit);
                    }
                }
            }
            true
        });
    }
    match way_out {
        Some(way_out) => Err(Stuck { way_out }),
        None => Ok(found),
    }
}

/// Déplacement qui amène tout le drone devant la face, ou du bon côté du câble.
fn exit(p: &DroneParams, piece: &Piece) -> DVec3 {
    let [a, b] = [piece.corners()[0], piece.corners()[1]];
    let n = if piece.is_triangle() {
        piece.face
    } else {
        // Du câble vers le centre de gravité.
        let axis = (b - a).normalize_or_zero();
        (a.dot(axis) * axis - a)
            .try_normalize()
            .unwrap_or_else(|| match axis {
                DVec3::ZERO => DVec3::Z,
                axis => axis.any_orthonormal_vector(),
            })
    };
    let lowest = parts(p)
        .map(|part| part.support(-n).dot(n) - part.margin)
        .fold(f64::INFINITY, f64::min);
    n * (a.dot(n) + piece.radius - lowest).max(0.0)
}

/// Le point `q` du monde est-il à l'intérieur d'une surface continue ? Voir `Piece::covers`.
pub(crate) fn covered(world: &Nearby, q: DVec3, n: DVec3, outward: Option<DVec3>) -> bool {
    let area = Aabb::new(q - 1e-3, q + 1e-3);
    !world.visit(&area, |other| !other.covers(q, n, outward))
}

/// Une pièce et un morceau de décor proches, dans le corps.
struct Pair<'a> {
    at: &'a Stance,
    world: &'a Nearby<'a>,
    part: &'a Part,
    rank: usize,
    piece: &'a Piece,
    found: &'a mut Contacts,
}

impl Pair<'_> {
    fn touch(&mut self, s: &Separation) {
        let corners = self.corners();
        let edges = self.edges(s.normal);
        if corners || edges {
            return;
        }
        // Point isolé : arête contre arête, ou sommet du décor.
        let inside = self.piece.face.dot(s.normal).abs() > 1.0 - 1e-9;
        if inside || !self.covered(s.on_piece, s.normal, None) {
            self.push(s.on_part, s.normal, s.distance);
        }
    }

    /// Sommets de la pièce au-dessus ou au-dessous du triangle.
    fn corners(&mut self) -> bool {
        let (face, a) = (self.piece.face, self.piece.corners()[0]);
        let mut any = false;
        for c in self.part.feet() {
            let height = (c - a).dot(face);
            if height.abs() <= self.part.margin + SKIN && self.piece.is_under(c) {
                self.push(c, face * height.signum(), height.abs());
                any = true;
            }
        }
        any
    }

    /// Bords du triangle, ou câble, sous une face de la pièce posée à plat. Rend `true` s'il
    /// y en a, même ignorés.
    fn edges(&mut self, n: DVec3) -> bool {
        let axis = n.abs().max_position();
        if n[axis].abs() < ALIGNED {
            return false;
        }
        let half = match self.part.core {
            Core::Box(half) => half[axis],
            Core::Disc(_) if axis == 2 => 0.0,
            Core::Disc(_) => return false,
        };
        let up = DVec3::AXES[axis] * n[axis].signum();
        let mut any = false;
        for (a, b, outward) in self.piece.edges() {
            let Some((from, to)) = clip(self.part, axis, a, b) else {
                continue;
            };
            for t in [from, to] {
                let q = a + (b - a) * t;
                let distance = (self.part.center - q).dot(up) - half;
                if distance > self.part.margin + self.piece.radius + SKIN || distance <= 0.0 {
                    continue;
                }
                any = true;
                let outward = self.at.rotation * outward;
                if !self.piece.is_triangle() || !self.covered(q, up, Some(outward)) {
                    self.push(q + up * distance, up, distance);
                }
            }
        }
        any
    }

    fn covered(&self, q: DVec3, n: DVec3, outward: Option<DVec3>) -> bool {
        let r = self.at.rotation;
        covered(self.world, self.at.position + r * q, r * n, outward)
    }

    /// `x` est sur le noyau, à `distance` du triangle ou de l'axe du câble.
    fn push(&mut self, x: DVec3, n: DVec3, distance: f64) {
        let (restitution, friction) = self.world.material(self.piece);
        self.found.push(Contact {
            arm: self.at.rotation * (x - n * self.part.margin),
            normal: self.at.rotation * n,
            gap: distance - self.part.margin - self.piece.radius,
            restitution,
            friction,
            object_id: self.piece.object_id,
            part: self.rank,
        });
    }
}

/// Partie du segment sous la face d'axe `axis`, en fractions de sa longueur.
fn clip(part: &Part, axis: usize, a: DVec3, b: DVec3) -> Option<(f64, f64)> {
    let (a, d) = (a - part.center, b - a);
    let (mut from, mut to) = (0.0f64, 1.0f64);
    match part.core {
        Core::Box(half) => {
            for i in (0..3).filter(|i| *i != axis) {
                if d[i].abs() < 1e-12 {
                    if a[i].abs() > half[i] {
                        return None;
                    }
                    continue;
                }
                let (u, v) = ((-half[i] - a[i]) / d[i], (half[i] - a[i]) / d[i]);
                from = from.max(u.min(v));
                to = to.min(u.max(v));
            }
        }
        Core::Disc(r) => {
            // Cercle : |a + t·d|² = r² dans le plan de l'hélice.
            let (a, d) = (a.truncate(), d.truncate());
            let (qa, qb, qc) = (d.length_squared(), a.dot(d), a.length_squared() - r * r);
            if qa < 1e-18 {
                return (qc <= 0.0).then_some((0.0, 1.0));
            }
            let root = (qb * qb - qa * qc).sqrt();
            if root.is_nan() {
                return None;
            }
            from = from.max((-qb - root) / qa);
            to = to.min((-qb + root) / qa);
        }
    }
    (from <= to).then_some((from, to))
}
