//! Lancement, attente et arrêt de Betaflight SITL, programme séparé.
use std::fs::File;
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Paths {
    pub elf: PathBuf,
    pub config: PathBuf,
    pub workdir: PathBuf,
}

/// Betaflight en marche. Arrêté quand la valeur est libérée.
pub struct Sitl {
    child: Child,
}

/// Betaflight partage ses ports UDP sans avertir : contrôle avant le lancement.
pub fn check_ports() -> Result<(), String> {
    let any = Ipv4Addr::UNSPECIFIED;
    let busy =
        |kind, port, e| format!("Port {port} {kind} déjà utilisé, Betaflight ouvert ? ({e})");
    for port in [9002, 9003, 9004] {
        UdpSocket::bind((any, port)).map_err(|e| busy("UDP", port, e))?;
    }
    for port in [5761, 5762] {
        TcpListener::bind((any, port)).map_err(|e| busy("TCP", port, e))?;
    }
    Ok(())
}

fn command(p: &Paths, log: &str) -> Result<Command, String> {
    let out = File::create(p.workdir.join(log)).map_err(|e| format!("Journal {log} : {e}"))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let parent = std::process::id() as i32;
    let mut c = Command::new(&p.elf);
    c.current_dir(&p.workdir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    // SAFETY: seulement des appels système, sans allocation, entre `fork` et `exec`.
    unsafe {
        c.pre_exec(move || {
            // Betaflight ne doit pas survivre au thread qui l'a lancé.
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 || libc::getppid() != parent
            {
                return Err(std::io::Error::last_os_error());
            }
            crate::rt::raise(0);
            Ok(())
        });
    }
    Ok(c)
}

/// Crée `eeprom.bin` au premier lancement. Le code retour ne prouve rien : on lit la sortie.
fn configure(p: &Paths, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let eeprom = p.workdir.join("eeprom.bin");
    if eeprom.exists() {
        return Ok(());
    }
    let mut c = command(p, "config.log")?;
    let child = c.arg("--config").arg(&p.config).spawn();
    let mut run = Sitl {
        child: child.map_err(|e| format!("Betaflight introuvable : {e}"))?,
    };
    let limit = Instant::now() + Duration::from_secs(10);
    while run.alive() {
        if cancelled() || Instant::now() > limit {
            let _ = std::fs::remove_file(&eeprom);
            return Err("Configuration de Betaflight interrompue".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let log = std::fs::read(p.workdir.join("config.log")).map_err(|e| e.to_string())?;
    let log = String::from_utf8_lossy(&log);
    if log.contains("###ERROR") || !eeprom.exists() {
        let _ = std::fs::remove_file(&eeprom);
        return Err("Réglages refusés par Betaflight, voir config.log".into());
    }
    Ok(())
}

impl Sitl {
    /// À appeler depuis le thread qui vivra aussi longtemps que Betaflight.
    pub fn launch(p: &Paths, cancelled: &dyn Fn() -> bool) -> Result<Self, String> {
        std::fs::create_dir_all(&p.workdir).map_err(|e| format!("Dossier de travail : {e}"))?;
        check_ports()?;
        configure(p, cancelled)?;
        let child = command(p, "betaflight.log")?.spawn();
        let mut s = Sitl {
            child: child.map_err(|e| format!("Betaflight introuvable : {e}"))?,
        };
        let limit = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect((Ipv4Addr::LOCALHOST, 5762)).is_err() {
            if !s.alive() {
                return Err("Betaflight s'est arrêté au démarrage, voir betaflight.log".into());
            }
            if cancelled() || Instant::now() > limit {
                return Err("Betaflight ne répond pas sur le port 5762".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Des paquets envoyés trop tôt peuvent le faire planter.
        let ready = Instant::now() + Duration::from_secs(1);
        while Instant::now() < ready && !cancelled() {
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(s)
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Sitl {
    fn drop(&mut self) {
        if !self.alive() {
            return;
        }
        // SAFETY: l'enfant n'a pas encore été attendu, son numéro est donc encore le sien.
        unsafe { libc::kill(self.child.id() as i32, libc::SIGTERM) };
        let limit = Instant::now() + Duration::from_secs(2);
        while self.alive() {
            if Instant::now() > limit {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Le chemin existe-t-il ? Message clair avant de lancer quoi que ce soit.
pub fn check_file(p: &Path) -> Result<(), String> {
    if p.is_file() {
        Ok(())
    } else {
        Err(format!("Fichier introuvable : {}", p.display()))
    }
}
