//! Fiches de l'atelier : pièces (TOML), drones (JSON), provenance de chaque valeur.
//!
//! Une valeur absente reste absente ; un champ inconnu ou sans provenance est refusé.
//! Repère FLU, origine au châssis, unités SI. Ni E/S, ni horloge, ni thread.
mod assembly;
mod part;
mod quantity;
mod sheet;

pub use assembly::Assembly;
pub use part::{Bench, Kind, Part, PartId, Row, Shape, Side, Source};
pub use quantity::{Quantity, Src, Value};
pub use sheet::{CORNERS, Misc, MiscPart, Placed, Sheet, check_id};

use std::fmt;

/// Refus, avec la pièce ou l'emplacement en cause, et le champ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecError {
    pub what: String,
    pub field: String,
    pub reason: String,
}

impl SpecError {
    fn new(what: impl Into<String>, field: impl Into<String>, reason: impl fmt::Display) -> Self {
        Self {
            what: what.into(),
            field: field.into(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for SpecError {
    /// Les textes viennent d'une fiche : rien ne doit agir sur le terminal.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{}, {} : {}", self.what, self.field, self.reason);
        f.write_str(&content_id::visible(&text))
    }
}

impl std::error::Error for SpecError {}

type Result<T> = std::result::Result<T, SpecError>;
