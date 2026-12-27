use std::fmt;

/// Raison du refus d'un parcours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CourseError {
    /// JSON mal formé, champ absent ou inconnu ; le texte donne la ligne.
    Json(String),
    UnknownSchema(u32),
    /// Valeur interdite ; `field` dit où, par exemple `gates[2].width_m`.
    Invalid {
        field: String,
        reason: &'static str,
    },
}

impl fmt::Display for CourseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(detail) => write!(f, "course.json illisible : {detail}"),
            Self::UnknownSchema(v) => write!(
                f,
                "schéma {v} de course.json inconnu (schéma lu : {})",
                crate::SCHEMA
            ),
            Self::Invalid { field, reason } => write!(f, "parcours refusé : {field} {reason}"),
        }
    }
}

impl std::error::Error for CourseError {}
