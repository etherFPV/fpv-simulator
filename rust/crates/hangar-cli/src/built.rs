//! Fichiers produits pour le jeu : un dossier par drone, remplacé en entier.
use crate::Refusal;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Preuve d'un vol automatique réussi.
#[derive(PartialEq, Serialize, Deserialize)]
pub struct Validation {
    pub schema: u32,
    pub sheet_blake3: String,
    pub params_blake3: String,
    pub settings_blake3: String,
    pub physics_version: String,
}

pub struct Built {
    root: PathBuf,
}

impl Built {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    /// Dossier de Betaflight pendant le vol automatique.
    pub fn flights(&self, id: &str) -> PathBuf {
        self.root.join("validation").join(id)
    }

    /// Absente ou illisible : aucune preuve.
    pub fn validation(&self, id: &str) -> Option<Validation> {
        let bytes = fs::read(self.root.join("built").join(id).join("validation.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Écrit à côté, puis renomme : un échec laisse l'ancien dossier.
    pub fn publish(&self, id: &str, files: &[(&str, Vec<u8>)]) -> Result<PathBuf, Refusal> {
        let all = self.root.join("built");
        let target = all.join(id);
        // Un identifiant ne contient jamais de point.
        let [new, old] =
            ["new", "old"].map(|n| all.join(format!("{id}.{n}.{}", std::process::id())));
        let write = || -> io::Result<()> {
            fs::create_dir_all(&new)?;
            for (name, bytes) in files {
                fs::write(new.join(name), bytes)?;
            }
            let replaced = target.exists();
            if replaced {
                fs::rename(&target, &old)?;
            }
            if let Err(e) = fs::rename(&new, &target) {
                if replaced {
                    fs::rename(&old, &target)?;
                }
                return Err(e);
            }
            if replaced {
                fs::remove_dir_all(&old)
            } else {
                Ok(())
            }
        };
        write().map_err(|e| {
            let _ = fs::remove_dir_all(&new);
            Refusal::Refused(format!("{} : {e}", target.display()))
        })?;
        Ok(target)
    }
}
