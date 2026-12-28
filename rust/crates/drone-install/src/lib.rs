//! Extensions ajoutées par le joueur : des données seulement, jamais de code.
//!
//! Une archive ne décide de rien. Son manifeste est contrôlé en mémoire, signature comprise, avant
//! la première écriture ; chaque fichier doit ensuite être celui attendu, à l'octet près.
mod archive;
mod install;
mod keys;
mod library;
#[cfg(test)]
mod tests;
mod trust;

pub use archive::pack;
pub use install::{Outcome, clean, install, newer, remove, restore};
pub use keys::{Keys, message};
pub use library::{Found, Installed, Library, Offer, inspect, offers};
pub use trust::Status;

use drone_runtime::catalog::CatalogError;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Version du jeu, comparée à `requires.game`.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Fin du nom d'une archive.
pub const EXTENSION: &str = "dext";

#[derive(Debug)]
pub enum InstallError {
    Io(PathBuf, io::Error),
    /// Archive piégée, coupée ou faite par un autre outil.
    Archive(String),
    /// Signature absente, fausse, ou d'une clé que le jeu n'accepte pas.
    Untrusted(String),
    Content(CatalogError),
    /// Extension bien faite, mais que ce jeu n'accepte pas.
    Refused(String),
    /// Version du jeu demandée.
    NeedsGame(String),
    /// Une version plus récente est ou a été installée : à confirmer par le joueur.
    Older(String),
    /// Un autre programme installe ou retire.
    Busy,
    NotInstalled(String),
    /// Reste que le système refuse d'effacer. Ne gêne rien.
    Stuck(PathBuf),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(p, e) => {
                let p = content_id::visible(&p.to_string_lossy());
                write!(f, "{p} : {}", content_id::system(e))
            }
            Self::Archive(reason) => write!(f, "archive refusée : {reason}"),
            Self::Untrusted(reason) => write!(f, "signature refusée : {reason}"),
            Self::Content(e) => e.fmt(f),
            Self::Refused(reason) => write!(f, "extension refusée : {reason}"),
            Self::NeedsGame(v) => {
                write!(
                    f,
                    "cette extension demande le jeu {v} ou plus récent, et celui-ci est en {GAME_VERSION} : \
                     mets le jeu à jour"
                )
            }
            Self::Older(v) => write!(
                f,
                "plus ancienne que la version {v}, déjà installée ici : à confirmer"
            ),
            Self::Busy => f.write_str("une autre installation est en cours"),
            Self::NotInstalled(id) => write!(f, "extension absente : {id}"),
            Self::Stuck(p) => {
                let p = content_id::visible(&p.to_string_lossy());
                write!(f, "un reste ne s'efface pas, à retirer à la main : {p}")
            }
        }
    }
}

impl std::error::Error for InstallError {}

impl From<CatalogError> for InstallError {
    fn from(e: CatalogError) -> Self {
        Self::Content(e)
    }
}

fn io_at(path: &Path) -> impl Fn(io::Error) -> InstallError {
    let path = path.to_path_buf();
    move |e| InstallError::Io(path.clone(), e)
}

/// Ouvre un fichier ordinaire, sans suivre de lien ni attendre l'autre bout d'un tube.
fn open_plain(path: &Path) -> io::Result<File> {
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("pas un fichier ordinaire"));
    }
    Ok(file)
}
