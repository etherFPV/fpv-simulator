//! Betaflight resté d'un jeu mort sans prévenir.
//!
//! `PR_SET_PDEATHSIG` couvre presque tous les cas ; ce fichier PID couvre le reste.
use crate::LinkError;
use std::fs;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn pid_file(workdir: &Path) -> PathBuf {
    workdir.join("betaflight.pid")
}

/// Date de départ d'un processus : distingue deux processus de même numéro.
fn start_time(pid: i32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Le nom, entre parenthèses, peut contenir des espaces.
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(19)?.parse().ok()
}

/// Note le processus lancé, le jeu qui l'a lancé et la date de départ de ce jeu.
pub fn write(workdir: &Path, pid: i32) -> Result<(), LinkError> {
    let game = std::process::id() as i32;
    let started = start_time(game).unwrap_or(0);
    fs::write(pid_file(workdir), format!("{pid} {game} {started}\n"))
        .map_err(LinkError::io("Fichier PID de Betaflight"))
}

pub fn forget(workdir: &Path) {
    let _ = fs::remove_file(pid_file(workdir));
}

/// Même exécutable, même s'il a été recompilé depuis, et même dossier de travail.
fn is_ours(pid: i32, elf: &Path, workdir: &Path) -> bool {
    let link = |name| fs::read_link(format!("/proc/{pid}/{name}")).ok();
    let Some(exe) = link("exe") else {
        return false;
    };
    let exe = exe.to_string_lossy();
    let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
    Path::new(exe) == elf && link("cwd").as_deref() == Some(workdir)
}

/// Arrête l'ancien Betaflight de ce dossier, s'il en reste un. Chemins absolus et réels.
pub fn stop(elf: &Path, workdir: &Path) -> Result<(), LinkError> {
    let Ok(text) = fs::read_to_string(pid_file(workdir)) else {
        return Ok(());
    };
    let mut fields = text.split_whitespace();
    let pid = fields.next().and_then(|f| f.parse().ok());
    let game = fields.next().and_then(|f| f.parse().ok());
    let started = fields.next().and_then(|f| f.parse().ok());
    if let Some(pid) = pid.filter(|p| *p > 0)
        // La poignée est prise avant la vérification : le numéro ne peut plus changer de main.
        && let Some(process) = Handle::open(pid)
        && is_ours(pid, elf, workdir)
    {
        if started.is_some() && game.and_then(start_time) == started {
            return Err(LinkError::FolderInUse { pid });
        }
        process.signal(libc::SIGTERM);
        if !process.wait(Duration::from_secs(2)) {
            process.signal(libc::SIGKILL);
            process.wait(Duration::from_secs(2));
        }
    }
    forget(workdir);
    Ok(())
}

struct Handle(OwnedFd);

impl Handle {
    fn open(pid: i32) -> Option<Self> {
        // SAFETY: appel système sans pointeur ; le descripteur rendu nous appartient.
        unsafe {
            let fd = libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32;
            (fd >= 0).then(|| Self(OwnedFd::from_raw_fd(fd)))
        }
    }

    fn signal(&self, signal: i32) {
        let none = std::ptr::null::<libc::siginfo_t>();
        // SAFETY: le descripteur est ouvert ; un pointeur nul est permis pour `siginfo`.
        unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.0.as_raw_fd(),
                signal,
                none,
                0,
            )
        };
    }

    /// Rend `true` si le processus est mort avant la limite.
    fn wait(&self, limit: Duration) -> bool {
        let mut p = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `p` est un tableau valide d'un élément pendant l'appel.
        unsafe { libc::poll(&mut p, 1, limit.as_millis() as i32) > 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    /// `sleep` joue l'ancien Betaflight, lancé dans `dir`.
    fn old_process(dir: &str) -> (Child, PathBuf, PathBuf) {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tmp/bf-orphan");
        let dir = Path::new(root).join(dir);
        fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let child = Command::new("sleep")
            .arg("60")
            .current_dir(&dir)
            .spawn()
            .unwrap();
        // `spawn` rend la main juste avant que le noyau ne change d'exécutable.
        let me = std::env::current_exe().unwrap();
        let exe = loop {
            let exe = fs::read_link(format!("/proc/{}/exe", child.id())).unwrap();
            if exe != me {
                break exe;
            }
            std::thread::yield_now();
        };
        (child, exe, dir)
    }
    /// Un jeu qui n'existe plus.
    fn note_dead_game(dir: &Path, pid: u32) {
        fs::write(pid_file(dir), format!("{pid} {} 1\n", std::process::id())).unwrap();
    }

    #[test]
    fn only_our_abandoned_process_is_stopped() {
        let (mut child, exe, dir) = old_process("a");
        let other = dir.with_file_name("b");
        fs::create_dir_all(&other).unwrap();

        // Même exécutable, autre dossier ; puis même dossier, autre exécutable.
        note_dead_game(&other, child.id());
        stop(&exe, &other).unwrap();
        note_dead_game(&dir, child.id());
        stop(Path::new("/autre"), &dir).unwrap();
        // Le jeu qui l'a lancé est encore ouvert.
        write(&dir, child.id() as i32).unwrap();
        assert!(matches!(
            stop(&exe, &dir),
            Err(LinkError::FolderInUse { .. })
        ));
        assert!(child.try_wait().unwrap().is_none());

        note_dead_game(&dir, child.id());
        stop(&exe, &dir).unwrap();
        assert!(child.try_wait().unwrap().is_some());
        assert!(!pid_file(&dir).exists());
        fs::write(pid_file(&dir), "n'importe quoi").unwrap();
        stop(&exe, &dir).unwrap();
    }
}
