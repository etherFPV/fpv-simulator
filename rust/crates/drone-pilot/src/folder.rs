//! Dossier d'un vol : réglages et journaux de Betaflight. Effacé après un vol réussi.
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Vols ratés, ou tués, dont le dossier reste.
const KEPT: usize = 5;
const PREFIX: &str = "vol-";

pub struct Folder {
    pub path: PathBuf,
    /// Verrou tenu pendant tout le vol : un autre adversaire n'efface pas ce dossier.
    _lock: File,
}

fn lock(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    // SAFETY: le descripteur est ouvert pendant l'appel.
    match unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } {
        0 => Ok(file),
        _ => Err(io::Error::last_os_error()),
    }
}

impl Folder {
    /// Nouveau dossier dans `parent`, où les plus vieux vols finis sont effacés.
    pub fn new(parent: &Path) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        prune(parent)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.unwrap_or_default().as_nanos();
        let path = parent.join(format!("{PREFIX}{now:020}-{}", std::process::id()));
        fs::create_dir(&path)?;
        let lock = lock(&path)?;
        Ok(Self { path, _lock: lock })
    }

    pub fn remove(self) {
        // Un reste sera effacé par un vol suivant.
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn prune(parent: &Path) -> io::Result<()> {
    let mut ended = vec![];
    for entry in fs::read_dir(parent)?.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(PREFIX);
        // `file_type` ne suit pas un lien.
        if ours && entry.file_type().is_ok_and(|t| t.is_dir()) {
            ended.extend(lock(&entry.path()).ok().map(|lock| (entry.path(), lock)));
        }
    }
    // Le nom commence par la date.
    ended.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, _lock) in ended.iter().rev().skip(KEPT) {
        let _ = fs::remove_dir_all(path);
    }
    Ok(())
}
