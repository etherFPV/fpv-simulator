//! Calculs de l'atelier, à partir des fiches. Ni E/S, ni horloge, ni thread.
//! Repère FLU, origine au châssis, unités SI.
mod mass;
mod solid;

pub use mass::{MassProps, boxes, mass, misc, part_mass};
pub use solid::{Piece, balance};

use std::fmt;

/// Calcul impossible : la pièce ou la grandeur en cause, et pourquoi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcError {
    pub what: String,
    pub reason: String,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : {}", self.what, self.reason)
    }
}

impl std::error::Error for CalcError {}
