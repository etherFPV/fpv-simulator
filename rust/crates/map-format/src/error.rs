use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum PackageError {
    UnknownFormat(u32),
    Missing(String),
    /// Fichier en trop, lien symbolique ou sous-dossier.
    Unexpected(String),
    /// Le fichier n'a plus l'empreinte notée dans le manifeste.
    Changed(String),
    TooBig(String),
    Invalid {
        file: String,
        reason: String,
    },
    /// Cette version existe déjà avec un autre contenu.
    VersionExists(PathBuf),
    Io(PathBuf, std::io::Error),
}

impl PackageError {
    pub(crate) fn bad(file: &str, reason: impl ToString) -> Self {
        Self::Invalid {
            file: file.into(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFormat(v) => write!(f, "paquet au format {v}, inconnu de ce programme"),
            Self::Missing(n) => write!(f, "paquet incomplet : {n} manque"),
            Self::Unexpected(n) => write!(f, "paquet refusé : {n} n'a rien à y faire"),
            Self::Changed(n) => write!(f, "paquet abîmé : {n} a changé depuis sa publication"),
            Self::TooBig(n) => write!(f, "paquet refusé : {n} est trop gros"),
            Self::Invalid { file, reason } => write!(f, "paquet refusé : {file} : {reason}"),
            Self::VersionExists(p) => write!(
                f,
                "{} existe déjà avec un autre contenu : choisir un autre numéro",
                p.display()
            ),
            Self::Io(p, e) => write!(f, "{} : {e}", p.display()),
        }
    }
}

impl std::error::Error for PackageError {}
