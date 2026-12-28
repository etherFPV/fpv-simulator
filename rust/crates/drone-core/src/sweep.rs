//! Jusqu'où le drone peut avancer sans rien traverser.
//!
//! Avancée prudente : la distance au décor et la vitesse maximale d'approche donnent un temps
//! pendant lequel aucun choc n'est possible ; on avance d'autant et on recommence. La rotation
//! est comprise, contrairement à un balayage linéaire.
use crate::nearby::Nearby;
use crate::part::{Part, Proximity, Separation, parts};
use crate::piece::Piece;
use crate::touch::{Known, SKIN, Stance, covered};
use drone_params::DroneParams;
use glam::{DMat3, DQuat, DVec3};
use parry3d_f64::bounding_volume::{Aabb, BoundingVolume};

const MAX_ADVANCES: usize = 64;

/// Déplacement du centre de gravité, et rotation autour de lui, dans le monde.
#[derive(Clone, Copy)]
pub(crate) struct Travel {
    pub shift: DVec3,
    pub turn: DVec3,
}

impl Travel {
    /// Après la fraction `t` du trajet.
    fn at(&self, start: &Stance, t: f64) -> Stance {
        if t == 0.0 {
            return *start;
        }
        let turn = DMat3::from_quat(DQuat::from_scaled_axis(self.turn * t));
        Stance {
            position: start.position + self.shift * t,
            rotation: turn * start.rotation,
        }
    }
}

/// Fraction du trajet possible, entre 0 et 1.
pub(crate) fn free_fraction(
    start: &Stance,
    p: &DroneParams,
    world: &Nearby,
    travel: &Travel,
    known: &Known,
) -> f64 {
    let mut best = 1.0;
    for (rank, part) in parts(p).enumerate() {
        let sweep = Sweep {
            known,
            rank,
            start,
            world,
            travel,
            part: &part,
            swing: travel.turn.length() * radius(&part),
        };
        let here = start.bounds(&part, part.margin + SKIN + sweep.swing);
        let there = Aabb::new(here.mins + travel.shift, here.maxs + travel.shift);
        world.visit(&here.merged(&there), |piece| {
            if let Some(t) = sweep.hit(piece, best) {
                best = t;
            }
            best > 0.0
        });
    }
    best
}

/// Distance maximale du noyau au centre de gravité.
fn radius(part: &Part) -> f64 {
    let squared = part.feet().map(DVec3::length_squared);
    squared.fold(0.0, f64::max).sqrt()
}

struct Sweep<'a> {
    start: &'a Stance,
    world: &'a Nearby<'a>,
    travel: &'a Travel,
    /// Distances au départ, déjà connues.
    known: &'a Known,
    part: &'a Part,
    rank: usize,
    /// Plus grand chemin dû à la rotation.
    swing: f64,
}

impl Sweep<'_> {
    /// Instant, avant `limit`, où la pièce doit s'arrêter devant `piece`.
    fn hit(&self, piece: &Piece, limit: f64) -> Option<f64> {
        let thickness = self.part.margin + piece.radius;
        let drift = self.start.rotation.transpose() * self.travel.shift;
        let seen = self.start.view(piece);
        let close = thickness + SKIN + self.swing;
        if self.part.is_clearly_beyond(&seen, close, drift) {
            return None;
        }
        let max = thickness + SKIN + self.travel.shift.length() + self.swing;
        // Arrivée normale : juste devant la surface, où le contact prend le relais.
        let arrival = thickness + 0.5 * SKIN;
        // Limite infranchissable : le noyau ne touche jamais.
        let mut last = piece.radius + 0.25 * self.part.margin;
        let mut target = arrival;
        let mut t = 0.0;
        for _ in 0..MAX_ADVANCES {
            let at = self.travel.at(self.start, t);
            let known = match t {
                0.0 => self.known.get(self.rank, piece),
                _ => None,
            };
            let search = || self.part.proximity(&at.view(piece), max);
            // Les essais refont chaque recherche évitée : même résultat, au bit près.
            debug_assert!(known.is_none_or(|k| search() == Proximity::Near(k)));
            let s = match known.map_or_else(search, Proximity::Near) {
                Proximity::Far => return None,
                // Au départ : le drone est né dans le décor, rien à protéger.
                Proximity::Overlap => return (t > 0.0).then_some(t),
                Proximity::Near(s) => s,
            };
            if t == 0.0 {
                last = last.min(0.5 * s.distance);
                if s.distance <= thickness + SKIN {
                    target = last; // déjà suivi comme contact
                }
            }
            if s.distance - target <= tolerance(target)
                && target > last
                && self.harmless(&at, &s, t, thickness)
            {
                target = last;
            }
            let room = s.distance - target;
            if room <= tolerance(target) {
                return Some(t);
            }
            let speed = self.swing - self.travel.shift.dot(at.rotation * s.normal);
            if speed * (limit - t) <= room {
                return None;
            }
            t += room / speed;
        }
        Some(t)
    }

    /// Le drone glisse seulement le long de la surface, ou un voisin plus proche la recouvre.
    fn harmless(&self, at: &Stance, s: &Separation, t: f64, thickness: f64) -> bool {
        let n = at.rotation * s.normal;
        let arm = at.rotation * s.on_part;
        let sink = -(self.travel.shift + self.travel.turn.cross(arm)).dot(n) * (1.0 - t);
        s.distance - sink > thickness - 0.25 * self.part.margin
            || covered(self.world, at.position + at.rotation * s.on_piece, n, None)
    }
}

fn tolerance(target: f64) -> f64 {
    (0.1 * target).min(5e-5)
}
