//! Préparation à l'examen de télépilote : contenu, tirage, correction, révisions.
//!
//! Calcul pur : le jour, la graine et les textes viennent de l'appelant.

mod content;
mod date;
mod learn;

pub use content::{Bank, ContentError, Country, Meta, Question, Sheet, Status, Topic};
pub use date::Date;
pub use learn::{Draw, Level, Progress, draw};
