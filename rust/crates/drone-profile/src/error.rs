use content_id::IdError;
use doc_store::StoreError;
use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum ProfileError {
    /// Nom de profil impossible.
    Id(IdError),
    Store(StoreError),
    /// Fiche écrite par un jeu plus récent, à ce schéma : ni lue, ni remplacée.
    Newer(u32),
    /// Temps qui ne peut pas être un record.
    Refused(&'static str),
    NoGhost,
    /// Fantôme illisible.
    Ghost(&'static str),
    Io(PathBuf, std::io::Error),
}

impl ProfileError {
    /// Disque plein ou occupé : la même écriture peut réussir plus tard.
    pub fn is_passing(&self) -> bool {
        use StoreError::{Busy, Io};
        matches!(self, Self::Io(..) | Self::Store(Io(..) | Busy))
    }
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(why) => write!(f, "profil : {why}"),
            Self::Store(why) => why.fmt(f),
            Self::Newer(schema) => write!(
                f,
                "record écrit par une version plus récente du jeu (schéma {schema}) : gardé tel quel"
            ),
            Self::Refused(why) => write!(f, "temps non enregistré : {why}"),
            Self::NoGhost => write!(f, "ce record n'a pas de fantôme"),
            Self::Ghost(why) => write!(f, "fantôme : {why}"),
            Self::Io(p, e) => write!(f, "{} : {e}", p.display()),
        }
    }
}

impl std::error::Error for ProfileError {}

impl From<StoreError> for ProfileError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

/// À montrer au joueur : un fichier de son profil n'a pas été lu. Il est toujours sur le disque.
#[derive(Debug)]
pub enum Notice {
    /// Révision abîmée : la précédente lisible sert, s'il y en a une.
    Damaged {
        key: String,
        rev: u32,
    },
    Unreadable {
        key: String,
        why: ProfileError,
    },
    /// Progression abîmée. `lost` : aucune page n'est lisible.
    Progress {
        lesson: String,
        lost: bool,
    },
    /// Fantômes refusés : le record est gardé sans le sien.
    NoGhost(ProfileError),
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged { key, rev } => write!(
                f,
                "Record {key} : révision {rev} abîmée, mise de côté sans être effacée"
            ),
            Self::Unreadable { key, why } => write!(f, "Record {key} : {why}"),
            Self::Progress { lesson, lost } => {
                let then = if *lost {
                    "elle repart de zéro"
                } else {
                    "la page d'avant sert"
                };
                write!(
                    f,
                    "Progression de {lesson} abîmée : {then}. Les fichiers abîmés sont gardés"
                )
            }
            Self::NoGhost(why) => write!(f, "Fantômes non enregistrés : {why}"),
        }
    }
}
