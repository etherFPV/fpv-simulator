//! Lecture et écriture d'un paquet sur le disque.
use crate::{Package, PackageError};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Bien plus que les 2 millions de triangles permis.
const MAX_DECOR: u64 = 512 << 20;
/// Plus du double des noms de 100 000 objets.
const MAX_JSON: u64 = 32 << 20;
/// Une écriture dure quelques secondes.
const ABANDONED: Duration = Duration::from_secs(3_600);

fn io(path: &Path) -> impl Fn(std::io::Error) -> PackageError {
    let path = path.to_path_buf();
    move |e| PackageError::Io(path.clone(), e)
}

impl Package {
    /// Lit et contrôle un paquet. Ne suit aucun lien symbolique.
    pub fn read(dir: &Path) -> Result<Self, PackageError> {
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir).map_err(io(dir))? {
            let entry = entry.map_err(io(dir))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            // Tout nom connu, donc peu de fichiers à lire avant de refuser.
            let known = crate::FILES.contains(&name.as_str()) || name == crate::MANIFEST;
            if !known || !entry.file_type().map_err(io(&path))?.is_file() {
                return Err(PackageError::Unexpected(name));
            }
            let mut options = OpenOptions::new();
            options.read(true).custom_flags(libc::O_NOFOLLOW);
            let file = options.open(&path).map_err(io(&path))?;
            let max = if name == crate::DSCOL {
                MAX_DECOR
            } else {
                MAX_JSON
            };
            if file.metadata().map_err(io(&path))?.len() > max {
                return Err(PackageError::TooBig(name));
            }
            let mut bytes = Vec::new();
            // Même s'il grossit entre-temps.
            file.take(max).read_to_end(&mut bytes).map_err(io(&path))?;
            files.insert(name, bytes);
        }
        Self::from_files(files)
    }

    /// Écrit le paquet entier, ou rien. Réussit aussi s'il est déjà là, identique.
    pub fn write(&self, dir: &Path) -> Result<(), PackageError> {
        let same = || match Self::read(dir) {
            Ok(there) if there.files == self.files => Ok(()),
            _ => Err(PackageError::VersionExists(dir.into())),
        };
        if fs::symlink_metadata(dir).is_ok() {
            return same();
        }
        let parent = dir.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(io(parent))?;
        sweep(parent);
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        // Propre à chaque écriture : plusieurs fils peuvent écrire le même paquet.
        static WRITES: AtomicU32 = AtomicU32::new(0);
        let write = WRITES.fetch_add(1, Ordering::Relaxed);
        let part = parent.join(format!(".part-{}-{write}-{name}", std::process::id()));
        // Reste possible d'un programme mort qui portait le même numéro.
        match fs::remove_dir_all(&part) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(&part)(e)),
            _ => fs::create_dir(&part).map_err(io(&part))?,
        }
        // Dit à `sweep` que cette écriture est en cours, jusqu'à la fin de la fonction.
        let busy = File::open(&part).map_err(io(&part))?;
        busy.lock().map_err(io(&part))?;
        let written = self.fill(&part).and_then(|()| {
            fs::rename(&part, dir).map_err(io(dir))?;
            File::open(parent)
                .and_then(|f| f.sync_all())
                .map_err(io(parent))
        });
        if written.is_err() {
            let _ = fs::remove_dir_all(&part);
            // Un autre programme a pu publier la même version entre-temps.
            if fs::symlink_metadata(dir).is_ok() {
                return same();
            }
        }
        written
    }

    fn fill(&self, dir: &Path) -> Result<(), PackageError> {
        for (name, bytes) in &self.files {
            let path = dir.join(name);
            File::create_new(&path)
                .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
                .map_err(io(&path))?;
        }
        File::open(dir).and_then(|f| f.sync_all()).map_err(io(dir))
    }
}

/// `.part-<programme>-<écriture>-<nom>.dsmap` : les seuls noms que `write` donne à une carte.
fn is_part(name: &str) -> bool {
    let number = |n: Option<&str>| n.is_some_and(|n| n.parse::<u32>().is_ok());
    let mut parts = name.strip_prefix(".part-").unwrap_or("").splitn(3, '-');
    number(parts.next())
        && number(parts.next())
        && parts.next().is_some_and(|n| n.ends_with(".dsmap"))
}

/// Retire les restes d'écritures interrompues : anciens, et sans programme qui les tienne.
/// Un échec ne gêne pas l'écriture suivante.
fn sweep(parent: &Path) {
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        // Un vrai dossier : ouvrir un tube attendrait son autre bout.
        let folder = entry.file_type().is_ok_and(|t| t.is_dir());
        if !folder || !is_part(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let Ok(dir) = File::open(entry.path()) else {
            continue;
        };
        let date = dir.metadata().and_then(|m| m.modified());
        let old = date.is_ok_and(|d| d.elapsed().is_ok_and(|age| age > ABANDONED));
        if old && dir.try_lock().is_ok() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
