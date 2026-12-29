//! Corps d'une personne debout, que le drone heurte au lieu de la traverser.
use crate::piece::Piece;
use glam::{DVec3, dvec3};

/// `object_id` d'une personne : aucun objet d'une carte ne le porte.
pub const PERSON_ID: u64 = u64::MAX;

/// Restitution et frottement d'un corps habillé [Supposé].
pub(crate) const MATERIAL: (f64, f64) = (0.2, 0.6);

/// Bouts et rayon de chaque morceau depuis les pieds, en m : la silhouette que le jeu dessine
/// (`DroneSim::PersonParts`), haute de 1,75 m. Le buste est fait de trois barres couchées.
const PARTS: [([DVec3; 2], f64); 8] = [
    upright(-0.09, 0.065, 0.785, 0.065),
    upright(0.09, 0.065, 0.785, 0.065),
    chest(0.95),
    chest(1.15),
    chest(1.35),
    upright(-0.245, 0.895, 1.385, 0.045),
    upright(0.245, 0.895, 1.385, 0.045),
    upright(0.0, 1.595, 1.645, 0.105),
];

const fn upright(y: f64, low: f64, high: f64, radius: f64) -> ([DVec3; 2], f64) {
    ([dvec3(0.0, y, low), dvec3(0.0, y, high)], radius)
}

const fn chest(z: f64) -> ([DVec3; 2], f64) {
    ([dvec3(0.0, -0.09, z), dvec3(0.0, 0.09, z)], 0.1)
}

pub(crate) fn parts(feet: DVec3, material: u32) -> impl Iterator<Item = Piece> {
    PARTS.into_iter().map(move |(ends, radius)| {
        Piece::cable(ends.map(|e| feet + e), radius, material, PERSON_ID)
    })
}
