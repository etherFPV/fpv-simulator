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
#[derive(Clone, Copy, Debug)]
pub(crate) struct Separation {
    /// Du décor vers la pièce.
    pub normal: DVec3,
    /// Entre le noyau et le triangle ou l'axe : jamais surestimée.
    pub distance: f64,
    pub on_part: DVec3,
    pub on_piece: DVec3,
}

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
            GJKResult::Intersection => Proximity::Overlap,
            GJKResult::NoIntersection(d) if certified(-d) > max => Proximity::Far,
            GJKResult::ClosestPoints(a, b, d) => {
                let n = (a - b).try_normalize().unwrap_or(-d);
                Proximity::Near(Separation {
                    normal: n,
                    distance: certified(n),
                    on_part: a + self.center,
                    on_piece: b + self.center,
                })
            }
            // Recherche inachevée : jamais vu, traité comme un appui prudent.
            GJKResult::NoIntersection(d) | GJKResult::Proximity(d) => {
                let (a, b) = (self.support(d), piece.support(-d));
                Proximity::Near(Separation {
                    normal: -d,
                    distance: certified(-d),
                    on_part: a,
                    on_piece: b,
                })
            }
        }
    }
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
}
