use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum StoreError {
    /// 1 à 64 lettres ASCII, chiffres, `_`, `-` ou `.`, sans `.` au début.
    BadId(String),
    NotFound(String),
    Exists(String),
    /// Le document a changé depuis la révision de départ : rien n'est écrit.
    Conflict {
        head: u32,
    },
    /// Un autre programme garde le verrou.
    Busy,
    /// Lien symbolique, ou fichier là où un dossier est attendu.
    Unsafe(PathBuf),
    /// Le dossier est dans un dépôt git qui a un dépôt distant.
    Published(PathBuf),
    Io(PathBuf, std::io::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadId(id) => write!(
                f,
                "identifiant {id:?} refusé : 1 à 64 lettres sans accent, chiffres, _, - ou ."
            ),
            Self::NotFound(what) => write!(f, "{what} introuvable"),
            Self::Exists(id) => write!(f, "{id} existe déjà"),
            Self::Conflict { head } => write!(
                f,
                "le document a changé entre-temps : la dernière révision est {head}. La relire avant d'écrire"
            ),
            Self::Busy => write!(f, "document occupé par un autre programme"),
            Self::Unsafe(p) => write!(f, "{} : lien ou type de fichier refusé", p.display()),
            Self::Published(p) => write!(
                f,
                "dossier de travail refusé : {} est un dépôt git relié à un serveur, les cartes pourraient être publiées",
                p.display()
            ),
            Self::Io(p, e) => write!(f, "{} : {e}", p.display()),
        }
    }
}

impl std::error::Error for StoreError {}
