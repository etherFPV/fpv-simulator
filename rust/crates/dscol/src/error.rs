use std::fmt;

/// Raison du refus d'un décor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DscolError {
    /// La signature est absente.
    NotDscol,
    UnknownVersion(u32),
    /// Le fichier est plus court que ce qu'il annonce.
    Truncated,
    /// Le contenu a changé depuis l'écriture.
    HashMismatch,
    /// Octets en trop à la fin, ou bourrage non nul.
    BadLayout,
    /// Valeur interdite ; `field` dit où, par exemple `instances[3].scale`.
    Invalid {
        field: String,
        reason: &'static str,
    },
    /// Trop de triangles ou de câbles au même endroit : un pas de vol dépasserait 1 ms.
    TooDense {
        /// Objets en cause, par identifiant croissant.
        objects: Vec<u64>,
        count: usize,
        /// Côté de l'endroit compté.
        size_cm: u32,
    },
    /// Contrôle interrompu : beaucoup de très grands objets se croisent partout.
    TooLong,
    TooMany {
        what: &'static str,
        count: usize,
        max: usize,
    },
}

impl fmt::Display for DscolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDscol => write!(f, "ce n'est pas un fichier .dscol"),
            Self::UnknownVersion(v) => write!(
                f,
                "version {v} du format .dscol inconnue (version lue : {})",
                crate::VERSION
            ),
            Self::Truncated => write!(f, "fichier .dscol tronqué"),
            Self::HashMismatch => write!(f, "fichier .dscol abîmé : empreinte fausse"),
            Self::BadLayout => write!(f, "fichier .dscol mal formé : octets inattendus"),
            Self::Invalid { field, reason } => write!(f, "décor refusé : {field} {reason}"),
            Self::TooDense {
                objects,
                count,
                size_cm,
            } => write!(
                f,
                "décor trop fin pour les collisions : {count} triangles ou câbles dans {size_cm} cm (objets {objects:x?})"
            ),
            Self::TooLong => write!(
                f,
                "décor trop long à contrôler : trop de grands objets se croisent"
            ),
            Self::TooMany { what, count, max } => {
                write!(f, "décor trop grand : {count} {what}, {max} au plus")
            }
        }
    }
}

impl std::error::Error for DscolError {}
