//! Lecture et écriture d'un paquet sur le disque.
use crate::{Package, PackageError};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Bien plus que les 2 millions de triangles permis.
const MAX_FILE: u64 = 512 * 1024 * 1024;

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
            let mut bytes = Vec::new();
            file.take(MAX_FILE + 1)
                .read_to_end(&mut bytes)
                .map_err(io(&path))?;
            if bytes.len() as u64 > MAX_FILE {
                return Err(PackageError::TooBig(name));
            }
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
