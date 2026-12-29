//! Lancement, surveillance, relance et arrêt de Betaflight SITL.
use crate::eeprom::{EepromStore, Saved, verify};
use crate::msp::{CONFIGURATOR_PORT, GAME_PORT, MspClient};
use crate::priority::{Priority, priority_of, raise_current_thread};
use crate::relay::Relay;
use crate::space::{self, Network, listening};
use crate::{LinkError, orphan, quiet_start};
use std::fs::{self, File};
use std::io::{self, Write};
use std::marker::PhantomData;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const START_LIMIT: Duration = Duration::from_secs(10);
/// Des paquets envoyés trop tôt peuvent faire planter Betaflight.
const SETTLE: Duration = Duration::from_secs(1);
/// Betaflight ouvre ses deux ports l'un juste après l'autre.
const SECOND_PORT_LIMIT: Duration = Duration::from_secs(1);
pub(crate) const MSP_LIMIT: Duration = Duration::from_millis(500);
/// Un port de Betaflight peut naître fermé ou muet pour toujours : `quiet_start` en dit la cause.
/// Mesuré : 18 % des démarrages, 31 % sur une machine chargée, 1 sur 420 avec `quiet_start`. Rien
/// n'est perdu à ce moment : on recommence.
const START_ATTEMPTS: u32 = 5;
const STOP_LIMIT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct SitlPaths {
    /// Programme Betaflight SITL.
    pub elf: PathBuf,
    /// Réglages du premier lancement, en lignes de commande Betaflight.
    pub settings: String,
    /// Dossier propre au drone, créé au besoin.
    pub workdir: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SitlState {
    Running,
    /// Arrêt volontaire après une sauvegarde : appeler [`SitlProcess::relaunch`].
    Saved,
    /// Plantage, avec sa cause : moteurs à zéro, relance par l'utilisateur.
    Crashed(String),
}

/// Betaflight en marche. Arrêté quand la valeur est libérée.
///
/// Linux tue Betaflight quand le **thread** qui l'a lancé se termine, même si le jeu continue.
/// Le lancer depuis le thread de simulation ; le type ne peut pas changer de thread. Ce thread
/// appelle aussi `raise_current_thread` : Betaflight reçoit sa priorité tout seul.
pub struct SitlProcess {
    network: Network,
    paths: SitlPaths,
    store: EepromStore,
    child: Running,
    relay: Option<Relay>,
    /// Dernière écriture des réglages déjà traitée, puis celle vue au dernier regard.
    written: [Option<SystemTime>; 2],
    _same_thread: PhantomData<*const ()>,
}

impl SitlProcess {
    /// Lance Betaflight et attend qu'il accepte des paquets : 1,7 s en moyenne, 4,6 s au pire
    /// mesuré. Il est prêt à voler au premier paquet moteur reçu.
    ///
    /// `cancelled` est consulté souvent : il permet au jeu de se fermer pendant l'attente.
    pub fn launch(paths: &SitlPaths, cancelled: &dyn Fn() -> bool) -> Result<Self, LinkError> {
        Self::launch_in(&Network::Shared, paths, cancelled)
    }

    /// `network` sert aussi à la configuration et à chaque relance.
    pub fn launch_in(
        network: &Network,
        paths: &SitlPaths,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, LinkError> {
        let (paths, _lock) = prepare(network, paths)?;
        let store = EepromStore::new(&paths.workdir);
        if !store.file().exists() {
            let (_, first) = configure(network, &paths, None, &paths.settings, cancelled)?;
            store.create(&paths.settings, &first)?;
        }
        let child = start(network, &paths, &store, cancelled)?;
        Ok(Self {
            network: network.clone(),
            paths,
            written: [written(&store); 2],
            store,
            child,
            relay: None,
            _same_thread: PhantomData,
        })
    }

    /// Dans un espace isolé, rend le port 5761 à Configurator, sur cet ordinateur seulement, jusqu'à
    /// la fin du vol, relances comprises. Un refus, comme un port déjà pris, n'empêche pas de voler.
    ///
    /// Avant `raise_current_thread` : le relais ne doit pas avoir la priorité du vol.
    pub fn open_to_configurator(&mut self) -> io::Result<()> {
        if let Network::Own(_) = self.network {
            self.relay = Some(Relay::open(&self.network, self.pid())?);
        }
        Ok(())
    }

    /// Un logiciel est relié par le relais. `None` : sans relais, rien ne le dit.
    pub fn configurator_connected(&self) -> Option<bool> {
        self.relay.as_ref().map(Relay::is_taken)
    }

    /// Coûte un appel système ; une fois par dixième de seconde suffit.
    pub fn state(&mut self) -> SitlState {
        match self.child.exit() {
            None => SitlState::Running,
            Some(status) if status.success() => SitlState::Saved,
            Some(status) => SitlState::Crashed(describe(status)),
        }
    }

    /// Arrête Betaflight s'il tourne encore, puis le relance. Appeler ensuite
    /// `SitlLink::on_restart`.
    pub fn relaunch(&mut self, cancelled: &dyn Fn() -> bool) -> Result<(), LinkError> {
        let _lock = self.store.lock()?;
        self.child.stop();
        self.child = start(&self.network, &self.paths, &self.store, cancelled)?;
        self.written = [written(&self.store); 2];
        if let Some(relay) = &self.relay {
            relay.follow(self.pid());
        }
        Ok(())
    }

    pub fn pid(&self) -> i32 {
        self.child.pid()
    }

    /// Priorité obtenue par Betaflight.
    pub fn priority(&self) -> Priority {
        priority_of(self.pid())
    }

    pub fn eeprom(&self) -> &EepromStore {
        &self.store
    }

    /// Betaflight vient de s'arrêter : garde ce qu'il a enregistré, fait sur ce matériel, ou remet
    /// la dernière version si l'écriture a été coupée.
    pub fn settle(&mut self, hardware: &str) -> Result<Saved, LinkError> {
        let now = written(&self.store);
        let saved = self.store.settle(hardware, now != self.written[0])?;
        self.written = [written(&self.store); 2];
        Ok(saved)
    }

    /// Garde ce que Betaflight a enregistré sans s'arrêter. À appeler une fois par seconde : une
    /// écriture ne compte que finie, donc vue deux fois de suite.
    pub fn keep_saved(&mut self, hardware: &str) -> bool {
        let now = written(&self.store);
        let still = std::mem::replace(&mut self.written[1], now) == now;
        still
            && now != self.written[0]
            && self.store.check().is_ok()
            && matches!(self.settle(hardware), Ok(Saved::Kept))
    }

    /// Arrête Betaflight et garde ce qu'il a enregistré.
    pub fn close(mut self, hardware: &str) -> Result<Saved, LinkError> {
        self.relay = None;
        self.child.stop();
        self.settle(hardware)
    }

    /// Betaflight muet, cause inconnue : ajoute l'état de ses threads à `betaflight-muet.txt`, à
    /// lire avant de l'arrêter. Dans l'ordre : principal, TCP, mesures (9003), voies (9004).
    pub fn note_silence(&self) -> io::Result<()> {
        let root = PathBuf::from(format!("/proc/{}", self.pid()));
        let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_else(|e| e.to_string());
        let mut threads: Vec<u32> = fs::read_dir(root.join("task"))?
            .filter_map(|t| t.ok()?.file_name().to_str()?.parse().ok())
            .collect();
        threads.sort_unstable();
        let date = SystemTime::now().duration_since(UNIX_EPOCH);
        let mut text = format!("date {}\n", date.map_or(0, |d| d.as_secs()));
        for t in threads {
            for what in ["stat", "wchan", "syscall"] {
                let said = read(root.join(format!("task/{t}/{what}")));
                text += &format!("{t} {what} {}\n", said.trim_end());
            }
        }
        // Paquets qui attendent, et paquets perdus.
        text += &read(root.join("net/udp"));
        let path = self.paths.workdir.join("betaflight-muet.txt");
        let mut file = File::options().create(true).append(true).open(path)?;
        file.write_all(text.as_bytes())
    }
}

impl Drop for SitlProcess {
    fn drop(&mut self) {
        self.relay = None;
        self.child.stop();
        orphan::forget(&self.paths.workdir);
        // Un fichier abîmé sera signalé au prochain lancement.
        let _ = self.store.record();
    }
}

fn written(store: &EepromStore) -> Option<SystemTime> {
    fs::metadata(store.file()).and_then(|m| m.modified()).ok()
}

/// Chemins réels, ancien processus arrêté, ports libres. Garder le verrou rendu jusqu'à la fin
/// du changement ou du lancement.
pub(crate) fn prepare(
    network: &Network,
    paths: &SitlPaths,
) -> Result<(SitlPaths, File), LinkError> {
    fs::create_dir_all(&paths.workdir).map_err(LinkError::io("Dossier du drone"))?;
    let real = |p: &Path| {
        p.canonicalize().map_err(LinkError::io(format!(
            "Fichier introuvable, {}",
            p.display()
        )))
    };
    let paths = SitlPaths {
        elf: real(&paths.elf)?,
        settings: paths.settings.clone(),
        workdir: real(&paths.workdir)?,
    };
    let lock = EepromStore::new(&paths.workdir).lock()?;
    orphan::stop(&paths.elf, &paths.workdir)?;
    network.check_ports()?;
    Ok((paths, lock))
}

/// Lance Betaflight avec les réglages en place, après les avoir contrôlés et copiés.
fn start(
    network: &Network,
    paths: &SitlPaths,
    store: &EepromStore,
    cancelled: &dyn Fn() -> bool,
) -> Result<Running, LinkError> {
    store.record()?;
    for _ in 1..START_ATTEMPTS {
        match start_once(network, paths, store, true, cancelled) {
            Err(LinkError::MspPortClosed | LinkError::NotResponding) => {}
            result => return result,
        }
    }
    // Voler reste possible sans Configurator, que le pilote peut aussi avoir débranché d'UART1.
    start_once(network, paths, store, false, cancelled)
}

fn start_once(
    network: &Network,
    paths: &SitlPaths,
    store: &EepromStore,
    configurator_too: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<Running, LinkError> {
    network.check_ports()?;
    let settings = store.read_valid()?;
    let log = paths.workdir.join("betaflight.log");
    // Le journal d'un plantage survit à la relance.
    let _ = fs::rename(&log, log.with_extension("precedent.log"));
    let mut child = Running::spawn(network, &paths.elf, &paths.workdir, &log, &[])?;
    orphan::write(&paths.workdir, child.pid())?;

    let changed = || !fs::read(store.file()).is_ok_and(|now| now == settings);
    let result = wait_ready(
        network,
        &mut child,
        &changed,
        configurator_too,
        cancelled,
        &log,
    );
    if result.is_err() {
        child.stop();
        // Seul Betaflight a pu changer le fichier pendant son démarrage.
        if changed() {
            store.write(&settings)?;
        }
    }
    result?;
    quiet_start::release(child.pid());
    Ok(child)
}

/// Attend que MSP réponde, puis que Betaflight accepte des paquets.
fn wait_ready(
    network: &Network,
    child: &mut Running,
    settings_changed: &dyn Fn() -> bool,
    configurator_too: bool,
    cancelled: &dyn Fn() -> bool,
    log: &Path,
) -> Result<(), LinkError> {
    let limit = Instant::now() + START_LIMIT;
    let mut first_port = None;
    while !listening(child.pid(), GAME_PORT) {
        // Betaflight peut juger un groupe de réglages d'une autre version et tout remettre à zéro.
        if settings_changed() {
            let reason = reset_reason(network, child, cancelled, log)?;
            return Err(LinkError::SettingsReset { reason });
        }
        child.pause(cancelled, log)?;
        if first_port.is_none() && listening(child.pid(), CONFIGURATOR_PORT) {
            first_port = Some(Instant::now());
        }
        if first_port.is_some_and(|t| t.elapsed() > SECOND_PORT_LIMIT) {
            return Err(LinkError::MspPortClosed);
        }
        if Instant::now() > limit {
            return Err(LinkError::NotResponding);
        }
    }
    let ready = Instant::now() + SETTLE;
    let answers = |port| {
        let answer =
            MspClient::connect_in(network, port, MSP_LIMIT).and_then(|mut msp| msp.attitude());
        answer.is_ok()
    };
    if !answers(GAME_PORT) || (configurator_too && !answers(CONFIGURATOR_PORT)) {
        return Err(LinkError::NotResponding);
    }
    if let Network::Own(_) = network {
        // Il écoute, et la machine ne doit rien en voir.
        network.check_ports()?;
    }
    // Cette attente laisse aussi Betaflight oublier ces connexions : un seul client par port.
    while Instant::now() < ready {
        child.pause(cancelled, log)?;
    }
    Ok(())
}

/// Remis à zéro, Betaflight n'ouvre plus que le port de Configurator.
fn reset_reason(
    network: &Network,
    child: &mut Running,
    cancelled: &dyn Fn() -> bool,
    log: &Path,
) -> Result<String, LinkError> {
    let limit = Instant::now() + STOP_LIMIT;
    while Instant::now() < limit {
        child.pause(cancelled, log)?;
        let msp = MspClient::connect_in(network, CONFIGURATOR_PORT, MSP_LIMIT);
        if let Ok(reason) = msp.and_then(|mut msp| msp.last_reset()) {
            return Ok(reason);
        }
    }
    Ok("raison inconnue".into())
}

/// Fait appliquer `lines` par Betaflight dans un dossier à part. Rend ce dossier et le fichier de
/// réglages obtenu. Celui de l'utilisateur n'est pas touché.
pub(crate) fn configure(
    network: &Network,
    paths: &SitlPaths,
    settings: Option<&[u8]>,
    lines: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(PathBuf, Vec<u8>), LinkError> {
    let dir = paths.workdir.join("configuration");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(LinkError::io("Dossier de configuration"))?;
    let write = |name, bytes: &[u8]| {
        fs::write(dir.join(name), bytes).map_err(LinkError::io("Préparation de la configuration"))
    };
    if let Some(bytes) = settings {
        write("eeprom.bin", bytes)?;
    }
    // Sans `save`, Betaflight enregistre à la fin du fichier.
    write("config.txt", lines.as_bytes())?;

    let log = dir.join("config.log");
    let mut child = Running::spawn(network, &paths.elf, &dir, &log, &["--config", "config.txt"])?;
    let limit = Instant::now() + START_LIMIT;
    let status = loop {
        if let Some(status) = child.exit() {
            break status;
        }
        if cancelled() {
            return Err(LinkError::Cancelled);
        }
        if Instant::now() > limit {
            return Err(LinkError::NotResponding);
        }
        sleep(Duration::from_millis(10));
    };
    // Le code retour peut valoir 0 malgré des erreurs : la sortie fait foi.
    let text = fs::read(&log).map_err(LinkError::io("Journal de configuration"))?;
    let text = String::from_utf8_lossy(&text);
    let errors = text.lines().filter(|l| l.contains("###ERROR"));
    let errors: Vec<String> = errors.map(str::to_owned).collect();
    if !status.success() || !errors.is_empty() {
        return Err(LinkError::ConfigRejected { log, lines: errors });
    }
    let file = dir.join("eeprom.bin");
    let bytes = fs::read(&file).map_err(LinkError::io("Réglages créés par Betaflight"))?;
    verify(&bytes).map_err(|defect| LinkError::Eeprom { file, defect })?;
    Ok((dir, bytes))
}

fn describe(status: ExitStatus) -> String {
    match (status.signal(), status.code()) {
        (Some(signal), _) => format!("arrêté par le signal {signal}"),
        (None, code) => format!("code {}", code.unwrap_or(-1)),
    }
}

/// Un processus Betaflight, arrêté quand la valeur est libérée.
struct Running(Child);

impl Running {
    fn spawn(
        network: &Network,
        elf: &Path,
        dir: &Path,
        log: &Path,
        args: &[&str],
    ) -> Result<Self, LinkError> {
        let out = File::create(log).map_err(LinkError::io("Journal de Betaflight"))?;
        let err = out
            .try_clone()
            .map_err(LinkError::io("Journal de Betaflight"))?;
        let game = std::process::id() as i32;
        let network = network.clone();
        let mut command = Command::new(elf);
        command
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        // SAFETY: entre `fork` et `exec`, seulement des appels système, sans allocation.
        unsafe {
            command.pre_exec(move || {
                // D'abord : changer d'espace efface le réglage suivant.
                network.enter()?;
                // Betaflight ne doit pas survivre au thread qui l'a lancé.
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // Le jeu est mort juste avant l'appel précédent.
                if libc::getppid() != game {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                raise_current_thread();
                // Un refus du système n'empêche pas de voler.
                let _ = quiet_start::confine();
                Ok(())
            });
        }
        space::spawn(&mut command)
            .map(Self)
            .map_err(LinkError::io("Lancement de Betaflight"))
    }

    fn pid(&self) -> i32 {
        self.0.id() as i32
    }

    fn exit(&mut self) -> Option<ExitStatus> {
        self.0.try_wait().ok().flatten()
    }

    /// Attend un peu pendant le démarrage ; erreur si Betaflight s'arrête ou si on annule.
    fn pause(&mut self, cancelled: &dyn Fn() -> bool, log: &Path) -> Result<(), LinkError> {
        if let Some(status) = self.exit() {
            return Err(LinkError::Crashed {
                detail: describe(status),
                log: log.to_owned(),
            });
        }
        if cancelled() {
            return Err(LinkError::Cancelled);
        }
        sleep(Duration::from_millis(10));
        Ok(())
    }

    fn stop(&mut self) {
        if self.exit().is_some() {
            return;
        }
        // SAFETY: l'enfant n'a pas encore été attendu, son numéro est donc encore le sien.
        unsafe { libc::kill(self.pid(), libc::SIGTERM) };
        let limit = Instant::now() + STOP_LIMIT;
        while self.exit().is_none() {
            if Instant::now() > limit {
                let _ = self.0.kill();
                let _ = self.0.wait();
                return;
            }
            sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}
