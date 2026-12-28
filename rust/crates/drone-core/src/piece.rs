//! Morceau de décor vu par le calcul : un triangle, ou l'axe d'un câble.
use glam::{DMat3, DVec3};
use parry3d_f64::bounding_volume::Aabb;
use parry3d_f64::query::PointQuery;
use parry3d_f64::shape::{Segment, Triangle};

/// Deux morceaux plus proches que cela se touchent, même sans sommet commun.
const SEAM: f64 = 3e-4;
/// Pente en dessous de laquelle deux faces voisines passent pour planes.
const FLAT: f64 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    corners: [DVec3; 3],
    /// Trois pour un triangle, deux pour un câble.
    count: usize,
    /// Épaisseur autour de l'axe ; nulle pour un triangle.
    pub radius: f64,
    /// Normale extérieure de la face, nulle pour un câble.
    pub face: DVec3,
    pub material: u32,
    pub object_id: u64,
}

impl Piece {
    /// Rien si le triangle est réduit à une ligne : ses voisins le remplacent.
    pub fn triangle(corners: [DVec3; 3], material: u32, object_id: u64) -> Option<Self> {
        let [a, b, c] = corners;
        let cross = (b - a).cross(c - a);
        let longest = (b - a)
            .length_squared()
            .max((c - a).length_squared())
            .max((c - b).length_squared());
        if cross.length() <= 1e-9 * longest {
            return None;
        }
        Some(Self {
            corners,
            count: 3,
            radius: 0.0,
            face: cross.normalize(),
            material,
            object_id,
        })
    }

    pub fn cable(ends: [DVec3; 2], radius: f64, material: u32, object_id: u64) -> Self {
        Self {
            corners: [ends[0], ends[1], ends[1]],
            count: 2,
            radius,
            face: DVec3::ZERO,
            material,
            object_id,
        }
    }

    pub fn is_triangle(&self) -> bool {
        self.count == 3
    }

    pub fn corners(&self) -> &[DVec3] {
        &self.corners[..self.count]
    }

    /// Point le plus proche de `x`.
    pub fn nearest(&self, x: DVec3) -> DVec3 {
        let [a, b, c] = self.corners;
        if self.is_triangle() {
            Triangle::new(a, b, c).project_local_point(x, false).point
        } else {
            Segment::new(a, b).project_local_point(x, false).point
        }
    }

    /// Coins de la boîte autour des sommets, sans l'épaisseur.
    pub fn range(&self) -> (DVec3, DVec3) {
        let [a, b, c] = self.corners;
        (a.min(b).min(c), a.max(b).max(c))
    }

    pub fn bounds(&self) -> Aabb {
        let (low, high) = self.range();
        Aabb::new(low - self.radius, high + self.radius)
    }

    /// Même morceau dans un autre repère : `rotation · (x − origin)`.
    pub fn seen_from(&self, origin: DVec3, rotation: DMat3) -> Self {
        let [a, b, c] = self.corners;
        let seen = |x: DVec3| rotation * (x - origin);
        Self {
            corners: [seen(a), seen(b), seen(c)],
            face: rotation * self.face,
            ..*self
        }
    }

    /// Sommet le plus loin dans la direction `d`.
    pub fn support(&self, d: DVec3) -> DVec3 {
        let mut best = self.corners[0];
        for c in &self.corners[1..self.count] {
            if c.dot(d) > best.dot(d) {
                best = *c;
            }
        }
        best
    }

    /// Bords, avec la direction du triangle vers l'extérieur ; nulle pour un câble.
    pub fn edges(&self) -> impl Iterator<Item = (DVec3, DVec3, DVec3)> + '_ {
        (0..if self.count == 3 { 3 } else { 1 }).map(|i| {
            let (a, b) = (self.corners[i], self.corners[(i + 1) % 3]);
            (a, b, (b - a).cross(self.face).normalize_or_zero())
        })
    }

    /// `x` se projette-t-il dans le triangle ? Les bords comptent.
    pub fn is_under(&self, x: DVec3) -> bool {
        self.is_triangle()
            && self
                .edges()
                .all(|(a, _, outward)| (x - a).dot(outward) <= 1e-9)
    }

    /// Le point `q`, au bord d'un voisin, est-il recouvert par ce triangle ?
    ///
    /// Sans `outward` : ce triangle s'élève vers `n`, il est donc plus proche du drone que `q`.
    /// Avec : il prolonge la surface au-delà du bord, à plat ou en montant.
    pub fn covers(&self, q: DVec3, n: DVec3, outward: Option<DVec3>) -> bool {
        if !self.is_triangle() {
            return false;
        }
        if self.nearest(q).distance_squared(q) > SEAM * SEAM {
            return false;
        }
        self.corners.iter().any(|x| {
            let to = *x - q;
            let slope = to.dot(n) / to.length().max(SEAM);
            match outward {
                None => slope > FLAT,
                Some(o) => slope > -FLAT && to.dot(o) > SEAM,
            }
        })
    }
}
