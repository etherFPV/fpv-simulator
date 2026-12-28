//! Préparation à l'examen de télépilote : contenu, tirage, correction, révisions.
//!
//! Calcul pur : le jour, la graine et les textes viennent de l'appelant.

mod content;
mod date;
mod exam;
mod learn;
mod programme;
mod record;

pub use content::{Bank, ContentError, Country, Exam, Meta, Pool, Question, Sheet, Status, Topic};
pub use date::Date;
pub use exam::{
    Attempt, Closed, Course, EXAM_SECONDS, PASS, Readiness, Report, Running, TOPIC_QUESTIONS,
};
pub use learn::{Draw, Level, Progress, draw};
pub use programme::programme;
