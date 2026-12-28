//! Fichiers produits pour le jeu : un dossier par drone, remplacé en entier.
use crate::Refusal;
use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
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

/// Droit de changer `built`, rendu quand le fichier se ferme.
pub struct Lock(#[expect(dead_code)] File);

pub struct Built {
    root: PathBuf,
}

impl Built {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    /// Un seul programme à la fois change `built`.
    pub fn lock(&self) -> Result<Lock, Refusal> {
        let path = self.root.join("built.lock");
        let open = File::create(&path).and_then(|f| f.lock().map(|()| f));
        open.map(Lock).map_err(|e| refused(&path, &e))
    }

    /// Dossier neuf pour le vol automatique : Betaflight y garderait ses anciens réglages.
    /// Réservé à ce vol tant que le fichier rendu existe : un vol prend deux simulations en temps
    /// réel, il n'y en a donc qu'un à la fois.
    pub fn flights(&self, id: &str) -> Result<(PathBuf, File), Refusal> {
        let all = own(self.root.join("validation"))?;
        let dir = all.join(id);
        // Un identifiant ne contient jamais de point.
        let path = all.join("vol.lock");
        let open = fs::create_dir_all(&all).and_then(|()| File::create(&path));
        let lock = open.map_err(|e| refused(&path, &e))?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => {
                Refusal::coded("BUSY", "", "un vol automatique est déjà en cours")
            }
            TryLockError::Error(e) => refused(&path, &e),
        })?;
        remove(&dir)
            .and_then(|()| fs::create_dir(&dir))
            .map_err(|e| refused(&dir, &e))?;
        Ok((dir, lock))
    }

    pub fn version(&self, id: &str, version: &str) -> Result<PathBuf, Refusal> {
        let all = own(self.root.join("published"))?;
        Ok(own(all.join(id))?.join(version))
    }

    /// Verrou pris. Écrit une version publiée, entière ou pas du tout.
    pub fn release(
        &self,
        _lock: &Lock,
        dir: &Path,
        files: &[(&str, Vec<u8>)],
    ) -> Result<(), Refusal> {
        // Une version ne commence jamais par un point.
        let part = dir.with_file_name(".part");
        let write = || -> io::Result<()> {
            remove(&part)?;
            fs::create_dir_all(&part)?;
            for (name, bytes) in files {
                fs::write(part.join(name), bytes)?;
            }
            fs::rename(&part, dir)
        };
        write().map_err(|e| refused(dir, &e))
    }

    /// Absente ou illisible : aucune preuve.
    pub fn validation(&self, id: &str) -> Option<Validation> {
        let bytes = fs::read(self.root.join("built").join(id).join("validation.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Ajoute la preuve à côté des fichiers qui ont volé ; refusé s'ils ont changé depuis.
    pub fn prove(
        &self,
        id: &str,
        flown: &[(&str, Vec<u8>)],
        proof: &Validation,
    ) -> Result<(), Refusal> {
        let _lock = self.lock()?;
        let dir = own(self.root.join("built"))?.join(id);
        if same_files(&dir, flown) != Some(true) {
            let message = format!(
                "{id} : refait pendant le vol, aucune étiquette écrite ; à valider de nouveau"
            );
            return Err(Refusal::coded("REV_CONFLICT", "", message));
        }
        let path = dir.join("validation.json");
        fs::write(&path, serde_json::to_vec_pretty(proof)?).map_err(|e| refused(&path, &e))
    }

    /// Écrit à côté, puis renomme : un échec laisse l'ancien dossier.
    pub fn publish(
        &self,
        _lock: &Lock,
        id: &str,
        files: &[(&str, Vec<u8>)],
    ) -> Result<PathBuf, Refusal> {
        let all = own(self.root.join("built"))?;
        let target = all.join(id);
        let [new, old] = ["new", "old"].map(|n| all.join(format!("{id}.{n}")));
        let write = || -> io::Result<()> {
            // Restes d'un arrêt brutal ; coupé entre les deux renommages, l'ancien revient.
            if old.exists() && !target.exists() {
                fs::rename(&old, &target)?;
            }
            remove(&old)?;
            remove(&new)?;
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
            remove(&old)
        };
        write().map_err(|e| {
            let _ = fs::remove_dir_all(&new);
            refused(&target, &e)
        })?;
        Ok(target)
    }
}

/// Ce dossier contient-il ces fichiers, à l'octet ? `None` : il n'existe pas.
pub fn same_files(dir: &Path, files: &[(&str, Vec<u8>)]) -> Option<bool> {
    let same =
        |(name, bytes): &(&str, Vec<u8>)| fs::read(dir.join(name)).ok().as_ref() == Some(bytes);
    dir.exists().then(|| files.iter().all(same))
}

/// Dossier du programme, jamais remplacé par un lien.
pub fn own(dir: PathBuf) -> Result<PathBuf, Refusal> {
    match fs::symlink_metadata(&dir) {
        Ok(m) if !m.is_dir() => {
            let message = format!("{} : dossier attendu, sans lien", dir.display());
            Err(Refusal::coded("UNSAFE_FOLDER", "", message))
        }
        _ => Ok(dir),
    }
}

fn refused(path: &Path, e: &io::Error) -> Refusal {
    Refusal::coded("IO", "", format!("{} : {e}", path.display()))
}

/// Un dossier déjà absent convient.
fn remove(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publications_at_the_same_time() {
        let root = std::env::temp_dir().join(format!("hangar-verrou-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let publish = || {
            for _ in 0..50 {
                let built = Built::new(&root);
                let lock = built.lock().unwrap();
                built.publish(&lock, "essai", &[("a", vec![1])]).unwrap();
            }
        };
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(publish);
            }
        });
        assert_eq!(fs::read_dir(root.join("built")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
