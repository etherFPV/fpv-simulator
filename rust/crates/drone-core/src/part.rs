//! Pièces du drone et distance au décor.
//!
//! Chaque pièce est un noyau (boîte ou polygone plat) entouré d'une marge. Un contact se fait
//! sur la marge ; le noyau, lui, ne touche jamais le décor. La distance reste donc positive
//! et la normale toujours sûre, du côté où se trouve le drone.
use crate::piece::Piece;
use drone_params::DroneParams;
use glam::{DVec3, dvec3};
use parry3d_f64::math::Pose;
use parry3d_f64::query::gjk::{self, GJKResult, VoronoiSimplex};
use parry3d_f64::shape::SupportMap;

const MARGIN: f64 = 2e-3;
/// Hélice : polygone à 16 côtés. Sur un vrai cercle, la recherche de distance s'arrête
/// parfois avec 0,1 mm d'erreur ; l'écart au cercle, 1,2 mm au plus, tient dans la marge.
const RIM_POINTS: usize = 16;
/// Écart entre les points trouvés et la distance certifiée au-delà duquel le résultat est faux.
const DOUBT: f64 = 1e-6;

/// Premier quart du polygone, tous les 22,5° ; le reste s'en déduit par symétrie.
const QUARTER: [DVec3; 5] = {
    const C: f64 = 0.923_879_532_511_286_7;
    const S: f64 = 0.382_683_432_365_089_8;
    const H: f64 = std::f64::consts::FRAC_1_SQRT_2;
    [
        dvec3(1.0, 0.0, 0.0),
        dvec3(C, S, 0.0),
        dvec3(H, H, 0.0),
        dvec3(S, C, 0.0),
        dvec3(0.0, 1.0, 0.0),
    ]
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Core {
    /// Demi-dimensions.
    Box(DVec3),
    /// Rayon des sommets ; l'axe est Z.
    Disc(f64),
}

/// Pièce alignée sur les axes du corps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub center: DVec3,
    pub core: Core,
    pub margin: f64,
}

/// Points les plus proches d'une pièce et d'un morceau de décor, dans le corps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Separation {
    /// Du décor vers la pièce.
    pub normal: DVec3,
    /// Entre le noyau et le triangle ou l'axe : jamais surestimée.
    pub distance: f64,
    pub on_part: DVec3,
    pub on_piece: DVec3,
}

#[derive(PartialEq)]
pub(crate) enum Proximity {
    Far,
    Near(Separation),
    /// Le noyau coupe le décor : seulement si le drone est parti de là.
    Overlap,
}

/// Une boîte par pièce saillante, un disque épais par hélice.
pub(crate) fn parts(p: &DroneParams) -> impl Iterator<Item = Part> + '_ {
    let boxes = p.boxes.iter().map(|b| {
        let half = DVec3::from_array(b.half_m);
        let margin = MARGIN.min(half.min_element());
        Part {
            center: DVec3::from_array(b.pos_m),
            core: Core::Box(half - margin),
            margin,
        }
    });
    let discs = p.rotors.iter().map(|r| {
        let radius = 0.5 * r.prop.diameter_m;
        let margin = MARGIN.min(0.5 * radius);
        Part {
            center: DVec3::from_array(r.pos_m),
            core: Core::Disc(radius - margin),
            margin,
        }
    });
    boxes.chain(discs)
}

/// Rayon de la sphère centrée sur le centre de gravité qui contient tout le drone.
pub(crate) fn reach(p: &DroneParams) -> f64 {
    parts(p)
        .map(|part| {
            let extent = match part.core {
                Core::Box(half) => half.length(),
                Core::Disc(r) => r,
            };
            part.center.length() + extent + part.margin
        })
        .fold(0.0, f64::max)
}

impl Part {
    /// Point du noyau le plus loin dans la direction `d`.
    pub fn support(&self, d: DVec3) -> DVec3 {
        self.center + self.core.local_support_point(d)
    }

    /// Demi-dimensions du noyau dans des axes dont `axes` donne les directions, vues du corps.
    pub fn extent(&self, axes: [DVec3; 3]) -> DVec3 {
        let along = |d: DVec3| self.core.local_support_point(d).dot(d);
        dvec3(along(axes[0]), along(axes[1]), along(axes[2]))
    }

    /// Sommets du noyau.
    pub fn feet(&self) -> impl Iterator<Item = DVec3> + '_ {
        let count = match self.core {
            Core::Box(_) => 8,
            Core::Disc(_) => RIM_POINTS,
        };
        (0..count).map(move |k| {
            self.center
                + match self.core {
                    Core::Box(half) => {
                        let sign = |bit: usize| if k >> bit & 1 == 0 { 1.0 } else { -1.0 };
                        half * dvec3(sign(0), sign(1), sign(2))
                    }
                    Core::Disc(r) => {
                        let corner = QUARTER[k % 4];
                        // Quarts de tour successifs.
                        r * match k / 4 {
                            0 => corner,
                            1 => dvec3(-corner.y, corner.x, 0.0),
                            2 => -corner,
                            _ => dvec3(corner.y, -corner.x, 0.0),
                        }
                    }
                }
        })
    }

    /// Refus rapide : un axe du corps, ou la normale de la face, sépare de plus de `max` la
    /// pièce et `piece`, et encore après un déplacement `drift` de la pièce.
    pub fn is_clearly_beyond(&self, piece: &Piece, max: f64, drift: DVec3) -> bool {
        let half = match self.core {
            Core::Box(half) => half,
            Core::Disc(r) => dvec3(r, r, 0.0),
        };
        let (low, high) = piece.range();
        let before = low - self.center - drift.max(DVec3::ZERO);
        let after = self.center - high + drift.min(DVec3::ZERO);
        let height = (self.center - piece.corners()[0]).dot(piece.face);
        let sink = (-drift.dot(piece.face) * height.signum()).max(0.0);
        (before.max(after) - half).max_element() > max
            || height.abs() - sink - half.dot(piece.face.abs()) > max
    }

    /// Distance entre le noyau et `piece`, donné dans le corps. `Far` au-delà de `max`.
    pub fn proximity(&self, piece: &Piece, max: f64) -> Proximity {
        if self.is_clearly_beyond(piece, max, DVec3::ZERO) {
            return Proximity::Far;
        }
        let local = LocalPiece {
            piece,
            center: self.center,
        };
        // Bon départ : le point du décor le plus proche du centre de la pièce.
        let start = piece.nearest(self.center) - self.center;
        let inside = match self.core {
            Core::Box(half) => start.clamp(-half, half),
            // 0,98 : cercle inscrit dans le polygone.
            Core::Disc(r) => dvec3(start.x, start.y, 0.0).clamp_length_max(0.98 * r),
        };
        let mut simplex = VoronoiSimplex::new();
        simplex.reset(gjk::CsoPoint::new(inside, start));
        let found =
            gjk::closest_points(&Pose::IDENTITY, &self.core, &local, max, true, &mut simplex);
        // Le plan perpendiculaire à `n` sépare les deux formes d'au moins cette distance :
        // la valeur est vraie même si la recherche s'est arrêtée trop tôt.
        let certified = |n: DVec3| (self.support(-n) - piece.support(n)).dot(n);
        match found {
            GJKResult::NoIntersection(d) if certified(-d) > max => return Proximity::Far,
            GJKResult::ClosestPoints(a, b, _) => {
                if let Some(n) = (a - b).try_normalize()
                    && a.distance(b) - certified(n) < DOUBT
                {
                    return Proximity::Near(Separation {
                        normal: n,
                        distance: certified(n),
                        on_part: a + self.center,
                        on_piece: b + self.center,
                    });
                }
            }
            _ => {}
        }
        // Près d'un triangle bien plus grand que la pièce, la recherche peut s'arrêter sur un
        // résultat faux, qui figerait le drone contre un mur.
        let (a, b) = self.closest_features(piece);
        // La normale de la face est plus sûre qu'une direction tirée de deux points très proches.
        let facing = piece.face * (a - b).dot(piece.face).signum();
        let normal = (a - b)
            .try_normalize()
            .into_iter()
            .chain(piece.is_triangle().then_some(facing))
            .max_by(|m, n| certified(*m).total_cmp(&certified(*n)));
        match normal {
            Some(n) if certified(n) > max => Proximity::Far,
            Some(n) if certified(n) > 0.0 => Proximity::Near(Separation {
                normal: n,
                distance: certified(n),
                on_part: a,
                on_piece: b,
            }),
            _ => Proximity::Overlap,
        }
    }

    /// Points les plus proches de deux formes séparées, en comparant sommets, bords et faces.
    /// Plus lent que la recherche, mais sans itération.
    fn closest_features(&self, piece: &Piece) -> (DVec3, DVec3) {
        let mut best = (self.center, DVec3::INFINITY);
        let mut keep = |a: DVec3, b: DVec3| {
            if a.distance_squared(b) < best.0.distance_squared(best.1) {
                best = (a, b);
            }
        };
        for foot in self.feet() {
            keep(foot, piece.nearest(foot));
        }
        for corner in piece.corners() {
            if let Some(on_face) = self.core.face_point(*corner - self.center) {
                keep(on_face + self.center, *corner);
            }
        }
        for (a, b) in self.edges() {
            for (c, d, _) in piece.edges() {
                let (x, y) = between_segments([a, b], [c, d]);
                keep(x, y);
            }
        }
        best
    }

    /// Bords du noyau.
    fn edges(&self) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
        let mut feet = [self.center; RIM_POINTS];
        for (slot, foot) in feet.iter_mut().zip(self.feet()) {
            *slot = foot;
        }
        let pairs = match self.core {
            Core::Box(_) => 24,
            Core::Disc(_) => RIM_POINTS,
        };
        (0..pairs).filter_map(move |i| match self.core {
            // Deux sommets d'une boîte voisins ne diffèrent que d'un signe.
            Core::Box(_) => {
                let (k, bit) = (i / 3, 1 << (i % 3));
                (k & bit == 0).then(|| (feet[k], feet[k | bit]))
            }
            Core::Disc(_) => Some((feet[i], feet[(i + 1) % RIM_POINTS])),
        })
    }
}

impl Core {
    /// Projection de `x` sur le noyau, si elle tombe ailleurs que sur ses bords.
    fn face_point(&self, x: DVec3) -> Option<DVec3> {
        match *self {
            Self::Box(half) => Some(x.clamp(-half, half)),
            Self::Disc(r) => {
                // Dans le polygone si aucun côté ne le laisse dehors.
                let flat = dvec3(x.x, x.y, 0.0);
                let step = std::f64::consts::TAU / RIM_POINTS as f64;
                let apothem = r * (0.5 * step).cos();
                (0..RIM_POINTS)
                    .all(|k| {
                        let (sin, cos) = (step * (k as f64 + 0.5)).sin_cos();
                        flat.x * cos + flat.y * sin <= apothem
                    })
                    .then_some(flat)
            }
        }
    }
}

/// Points les plus proches de deux segments.
fn between_segments([a, b]: [DVec3; 2], [c, d]: [DVec3; 2]) -> (DVec3, DVec3) {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv) = (u.length_squared(), v.length_squared(), u.dot(v));
    let along = |x: f64, square: f64| {
        if square > 0.0 {
            (x / square).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let s = along(uv * v.dot(w) - vv * u.dot(w), uu * vv - uv * uv);
    let t = along(uv * s + v.dot(w), vv);
    let s = along(uv * t - u.dot(w), uu);
    (a + u * s, c + v * t)
}

impl SupportMap for Core {
    fn local_support_point(&self, d: DVec3) -> DVec3 {
        match *self {
            Self::Box(half) => half.copysign(d),
            Self::Disc(r) => {
                let (x, y) = (d.x.abs(), d.y.abs());
                let (mut best, mut furthest) = (QUARTER[0], x);
                for c in &QUARTER[1..] {
                    let along = c.x * x + c.y * y;
                    if along > furthest {
                        (best, furthest) = (*c, along);
                    }
                }
                r * dvec3(best.x.copysign(d.x), best.y.copysign(d.y), 0.0)
            }
        }
    }
}

/// Morceau de décor vu du centre de la pièce.
struct LocalPiece<'a> {
    piece: &'a Piece,
    center: DVec3,
}

impl SupportMap for LocalPiece<'_> {
    fn local_support_point(&self, d: DVec3) -> DVec3 {
        self.piece.support(d) - self.center
    }

    /// Le repère est toujours celui de la pièce.
    fn support_point(&self, _: &Pose, d: DVec3) -> DVec3 {
        self.local_support_point(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Dice;

    /// Le certificat donne une borne basse ; des points tirés au sort, une borne haute.
    #[test]
    fn distance_is_exact_for_tiny_and_huge_triangles() {
        let mut dice = Dice(3);
        let mut near = 0;
        for k in 0..30_000 {
            let part = Part {
                center: dice.vector() * 0.1,
                core: if k % 2 == 0 {
                    Core::Box((dice.vector().abs() * 0.05).max(DVec3::splat(1e-4)))
                } else {
                    Core::Disc(0.02 + 0.05 * dice.unit())
                },
                margin: MARGIN,
            };
            // De 1 mm à 1 km de côté.
            let size = 10f64.powf(-3.0 + 6.0 * dice.unit());
            let at = dice.vector() * 0.15;
            let corners = [0, 1, 2].map(|_| at + dice.vector() * size);
            let shift = (corners[0] + corners[1] + corners[2]) / 3.0 - at;
            let piece = if k % 5 == 0 {
                Piece::cable([corners[0], corners[1]], 0.0, 0, 0)
            } else {
                match Piece::triangle(corners.map(|c| c - shift), 0, 0) {
                    Some(t) => t,
                    None => continue,
                }
            };
            if let Proximity::Near(s) = part.proximity(&piece, 1.0) {
                near += 1;
                let gap = s.on_part.distance(s.on_piece);
                assert!(
                    (gap - s.distance).abs() < 1e-6,
                    "cas {k} : {gap} et {} pour {part:?} {piece:?}",
                    s.distance
                );
            }
        }
        assert!(near > 5_000, "{near}");
    }

    /// Pièce posée à quelques millimètres d'un triangle bien plus grand qu'elle : un mur.
    #[test]
    fn distance_is_exact_close_to_a_wall() {
        let mut dice = Dice(5);
        let mut wrong = 0;
        for k in 0..200_000 {
            let part = Part {
                center: dice.vector() * 0.1,
                core: if k % 2 == 0 {
                    Core::Box(dice.vector().abs() * 0.05 + 1e-3)
                } else {
                    Core::Disc(0.02 + 0.05 * dice.unit())
                },
                margin: MARGIN,
            };
            let n = dice.vector().normalize();
            let gap = 10f64.powf(-5.0 + 2.6 * dice.unit());
            let foot = part.support(-n) - n * gap;
            let size = 10f64.powf(-1.0 + 4.0 * dice.unit());
            let flat = |v: DVec3| v - n * v.dot(n);
            let corners = [0, 1, 2].map(|_| foot + flat(dice.vector()) * size);
            let Some(piece) = Piece::triangle(corners, 0, 0) else {
                continue;
            };
            let ok = match part.proximity(&piece, 0.01) {
                Proximity::Near(s) => {
                    s.distance > gap - 1e-6
                        && (s.on_part.distance(s.on_piece) - s.distance).abs() < 1e-6
                }
                Proximity::Far => corners.iter().all(|c| c.distance(foot) > 0.01),
                Proximity::Overlap => false,
            };
            wrong += usize::from(!ok);
        }
        assert_eq!(wrong, 0, "résultats faux");
    }
}
