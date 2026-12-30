//! Calculs de l'atelier, à partir des fiches. Ni E/S, ni horloge, ni thread.
//! Repère FLU, origine au châssis, unités SI.
mod betaflight;
mod check;
mod drive;
mod endurance;
mod frame;
mod mass;
mod physics;
mod solid;

pub use betaflight::settings;
pub use check::{Finding, Findings, check, seat};
pub use drive::{BenchError, Drive, Origin, RHO_REF, Settled, command_low, drive, replay, settle};
pub use endurance::{
    FullThrottle, Held, Profile, Pull, Range, Steady, endurance, flight_time, full_throttle, held,
    hover_range, level_throttle, pull, steady,
};
pub use frame::{Arm, Form, Layout, arms, mounted_mass};
pub use mass::{MassProps, boxes, mass, misc, part_mass};
pub use physics::{Physics, physics};
pub use solid::{Piece, balance};

use drone_spec::{Part, PartId};
use std::fmt;

/// Calcul impossible : la pièce ou la grandeur en cause, et pourquoi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcError {
    pub code: &'static str,
    pub what: String,
    pub reason: String,
    /// Pièce du catalogue qui conviendrait.
    pub suggest: Option<PartId>,
}

impl CalcError {
    fn missing(part: &Part, name: &str) -> Self {
        Self {
            code: "MISSING",
            what: part.id.to_string(),
            reason: format!("{name} absent de la fiche, et rien ne le remplace"),
            suggest: None,
        }
    }
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : {} : {}", self.code, self.what, self.reason)?;
        match &self.suggest {
            Some(p) => write!(f, ". Essayer {p}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for CalcError {}
