//! Une session de vol : Betaflight, boucle à 1 kHz et publication vers l'affichage.
use crate::game::{self, GameSetup, Referee};
use crate::gates::GateWatch;
use crate::journal::{GameInput, Header, Recorder, Writer};
use crate::pose::{HISTORY, PoseSample, interpolate};
use crate::records::{Limits, ProfileSetup, RecordNews, RecordView, Records, Tap};
use crate::sim::ARMED_ABOVE_US;
use crate::stats::{Meter, Stats};
use crate::watch::{FcReport, News, Watcher};
use crate::{
    ARM_CHANNEL, DamageRefused, Phase, Pose, Sim, SimCommand, SimConfig, TickInput, TickOutput,
};
use arrayvec::ArrayVec;
use drone_bf_link::{
    ArmingBlocks, CONFIGURATOR_PORT, FlightController, GAME_PORT, Network, Priority, Required,
    Saved, SettingProblem, SitlLink, SitlPaths, SitlProcess, SitlState, raise_current_thread,
};
use drone_core::{Environment, Impact, State};
use drone_course::{Crossing, Gate};
use drone_damage::Part;
use drone_damage::{Change, Level, MAX_BLADES, Verdict};
use drone_power::BatteryAlert;
use drone_rules::{ChaseSetup, Device, Events, GameEvent, GameView, Pilot, Request};
use glam::{DQuat, DVec3};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};
use triple_buffer::{Input, Output, triple_buffer};
use weather::Weather;

const STEP: Duration = Duration::from_millis(1);
/// Fin de l'attente en boucle active : le réveil du système est moins précis.
const SPIN: Duration = Duration::from_micros(100);
/// Retard au-delà duquel la simulation ralentit au lieu de rattraper en rafale.
const MAX_LAG: Duration = Duration::from_millis(5);
const MIN_IMPACT_SPEED: f64 = 0.3;
const IMPACT_PAUSE_STEPS: u64 = 50;
const UNSTABLE_PAUSE_STEPS: u64 = 1000;
/// Betaflight muet avant le départ : relancé après ce temps, en pas de 1 ms hors pause [supposé].
/// Vu sur 1 course sur 144, machine surchargée, et dans une série de vols ; cause inconnue.
const SILENT_STEPS: u32 = 3_000;
/// Ensuite, le vol s'arrête.
const MAX_RELAUNCHES: u32 = 2;
const STILL_SILENT: &str = "Betaflight ne répond pas, même relancé deux fois. Quitte le vol, ferme les \
                            programmes lourds, puis repars ; si cela recommence, redémarre le jeu.";
/// Réponses avant de le croire en vol [supposé] : son thread réseau répond seul au premier paquet,
/// même quand sa boucle est bloquée.
const FIRST_ANSWERS: u32 = 10;
/// Sans nouvelle lecture depuis ce nombre de pas, l'état dit par Betaflight est périmé [supposé].
const STALE_STEPS: u32 = 1_000;

/// Ce que voit la source des voies à chaque pas.
pub struct RcView<'a> {
    pub step: u64,
    pub time_s: f64,
    pub phase: Phase,
    pub state: &'a State,
    pub fc: &'a FcReport,
}

/// Radio, manette ou pilote scripté. Appelée à 1 kHz : ni attente ni allocation.
pub trait RcSource: Send {
    /// Voies en µs, ordre AETR puis auxiliaires ; `None` : radio débranchée.
    fn channels(&mut self, view: &RcView) -> Option<[u16; 16]>;

    /// Appareil d'où viennent ces voies. Un essai ou un clavier n'est jamais classé.
    fn device(&self) -> Device {
        Device::Other
    }
}

impl<F: FnMut(&RcView) -> Option<[u16; 16]> + Send> RcSource for F {
    fn channels(&mut self, view: &RcView) -> Option<[u16; 16]> {
        self(view)
    }
}

/// Demandes d'un arbitre après un pas.
pub type Orders = ArrayVec<SimCommand, 8>;

/// Arbitre d'une partie à plusieurs, dans la boucle : il voit chaque pas, une fois, quel que soit le
/// rythme des images. Ni attente ni allocation.
pub trait Umpire: Send {
    /// `now` : l'état qui vient d'être publié. `orders` : suivies avant le pas suivant.
    fn step(&mut self, now: &Snapshot, out: &TickOutput, orders: &mut Orders);
}

pub struct SessionConfig {
    pub sim: SimConfig,
    /// Empreinte du décor, contrôlée au rejeu.
    pub world_id: [u8; 32],
    /// Portiques à surveiller.
    pub gates: Vec<Gate>,
    pub betaflight: SitlPaths,
}

/// Ce qui se choisit pour un vol, en plus du drone et du décor.
#[derive(Clone, Default)]
pub struct Start {
    pub weather: Option<Arc<Weather>>,
    /// Sans mode : ni règles, ni temps de jeu, ni événement de jeu.
    pub game: Option<GameSetup>,
    /// Laisse Betaflight Configurator entrer, depuis cet ordinateur seulement, dans un réseau isolé.
    /// Sans effet dans [`Network::Shared`], où il entre toujours.
    pub configurator: bool,
    /// Établi : USB branché, batterie débranchée. Betaflight commande, aucun moteur ne tourne.
    pub bench: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EventKind {
    Phase(Phase),
    /// Calcul impossible : drone remis au départ, dans cette phase. Une fois par seconde au plus.
    Unstable(Phase),
    /// Choc ; les répétitions rapprochées sont omises, sauf un choc deux fois plus fort.
    Impact(Impact),
    /// Hélice qui s'abîme : début, puis chaque dixième, et la perte d'une pale.
    Damage(Change),
    /// Demande sur les dégâts arrivée trop tard pour être suivie.
    Refused(DamageRefused),
    /// Demande de météo arrivée trop tard : le drone venait d'être armé.
    WeatherRefused,
    Battery(BatteryAlert),
    /// Portique franchi, désigné par son rang.
    Gate {
        index: usize,
        crossing: Crossing,
    },
    /// Règles du mode de jeu.
    Game(GameEvent),
    /// Betaflight s'est arrêté pour redémarrer ; ce que deviennent ses réglages.
    FlightControllerSaved(Saved),
    /// Betaflight s'est arrêté seul : `Session::relaunch` pour continuer.
    FlightControllerCrashed(String),
    /// Betaflight vole mais ne répond pas au jeu : modes et blocages inconnus. Ou il est relancé,
    /// muet avant le départ.
    FlightControllerSilent(String),
    /// Le vol continue, mais Betaflight Configurator ne peut pas s'y brancher.
    ConfiguratorShut(String),
    /// Réglages Betaflight qui empêchent de voler juste : armement bloqué.
    Settings(Vec<SettingProblem>),
    /// Journal arrêté par une erreur du disque ; le début reste lisible.
    RecordingStopped(String),
    /// La session est terminée par cette erreur.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Numéro du pas de 1 ms.
    pub step: u64,
    pub kind: EventKind,
}

/// Dernier état publié.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub phase: Phase,
    pub time_s: f64,
    /// De la plus ancienne à la plus récente.
    pub poses: [PoseSample; HISTORY],
    pub battery_v: f64,
    pub current_a: f64,
    pub used_mah: f64,
    /// Commandes des moteurs, de 0 à 1.
    pub motor_cmd: [f64; 4],
    /// Ce que Betaflight demande, même quand les moteurs n'ont pas de courant.
    pub asked: [f32; 4],
    /// Le logiciel Betaflight est relié. `None` : rien ne le dit.
    pub app: Option<bool>,
    pub alert: BatteryAlert,
    pub damage_level: Level,
    /// Interrupteur levé ou moteurs commandés, même si Betaflight refuse d'armer.
    pub maybe_armed: bool,
    pub still: bool,
    /// Fraction manquante de chaque pale, par rotor ; 0 pour une pale qui n'existe pas.
    pub blades: [[f64; MAX_BLADES]; 4],
    /// Usure des moteurs et des bras par rotor, puis du châssis, des éléments de la batterie et
    /// de sa sangle. 1 : cassé.
    pub motors: [f64; 4],
    pub arms: [f64; 4],
    pub frame: f64,
    pub cells: f64,
    pub strap: f64,
    pub verdict: Verdict,
    /// Écart réel à l'horizontale, en radians.
    pub tilt: f64,
    /// Touches laser de chaque hélice, voir [`Sim::set_laser`].
    pub laser: [u8; 4],
    pub channels: Option<[u16; 16]>,
    pub fc: FcReport,
    /// `None` sans mode de jeu.
    pub game: Option<GameView>,
    /// Moment où cette mesure a été prise.
    at: Instant,
}

enum Command {
    Sim(SimCommand),
    /// Avec son numéro.
    Weather(u32, Option<Arc<Weather>>),
    Relaunch,
    Umpire(Box<dyn Umpire>),
    Record(Box<Recorder>),
    StopRecording,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    flight_forbidden: AtomicBool,
    priorities: [AtomicU32; 2],
}

/// À utiliser depuis un seul thread, celui du jeu. Tout s'arrête quand elle est libérée.
pub struct Session {
    shared: Arc<Shared>,
    stats: Arc<Meter>,
    commands: rtrb::Producer<Command>,
    events: Arc<Mutex<Vec<Event>>>,
    loop_events: rtrb::Consumer<Event>,
    snapshot: Output<Snapshot>,
    thread: Option<JoinHandle<()>>,
    /// Tout ce qu'un journal doit savoir du vol.
    header: Header,
    /// Journaux dont l'écriture n'est peut-être pas finie.
    writers: Vec<Writer>,
    records: Option<Records>,
    chase: Option<Arc<ChaseSetup>>,
    /// Météos demandées, par numéro croissant. Gardées ici tant qu'une pose peut les citer :
    /// la boucle ne libère donc jamais la dernière copie.
    weathers: Vec<(u32, Arc<Weather>)>,
    /// Numéro de la dernière demande.
    asked: u32,
}

impl Session {
    pub fn start(config: SessionConfig, rc: Box<dyn RcSource>) -> std::io::Result<Self> {
        Self::start_in(config, Start::default(), rc)
    }

    /// Rend la main tout de suite. Un échec du lancement arrive dans les événements. Une course
    /// sans parcours est refusée ici.
    pub fn start_in(
        config: SessionConfig,
        start: Start,
        rc: Box<dyn RcSource>,
    ) -> std::io::Result<Self> {
        Self::start_with(config, start, None, rc)
    }

    /// `profile` : garde les tours du mode de jeu ; sans mode, il ne sert pas. Un profil
    /// illisible n'empêche pas de voler : [`Self::poll_records`] le dit.
    pub fn start_with(
        config: SessionConfig,
        start: Start,
        profile: Option<ProfileSetup>,
        rc: Box<dyn RcSource>,
    ) -> std::io::Result<Self> {
        Self::start_on(Network::Shared, config, start, profile, rc)
    }

    /// `network` : où Betaflight ouvre ses ports. Une partie en réseau exige [`Network::Own`].
    pub fn start_on(
        network: Network,
        config: SessionConfig,
        start: Start,
        profile: Option<ProfileSetup>,
        rc: Box<dyn RcSource>,
    ) -> std::io::Result<Self> {
        let (mut session, mut worker) = Self::prepare(config, start, profile, rc)?;
        worker.network = network;
        let thread = std::thread::Builder::new()
            .name("drone-sim".into())
            .spawn(move || worker.run())?;
        session.thread = Some(thread);
        Ok(session)
    }

    /// Tout est branché, rien ne vole encore.
    fn prepare(
        config: SessionConfig,
        Start {
            weather,
            game,
            configurator,
            bench,
        }: Start,
        profile: Option<ProfileSetup>,
        rc: Box<dyn RcSource>,
    ) -> std::io::Result<(Self, Worker)> {
        let shared = Arc::new(Shared::default());
        let stats = Arc::new(Meter::new());
        let slow_events = Arc::new(Mutex::new(Vec::new()));
        let (commands, command_rx) = rtrb::RingBuffer::new(32);
        let (event_tx, loop_events) = rtrb::RingBuffer::new(1024);
        let header = Header::new(&config.sim, config.world_id);
        // Une poursuite n'a pas de tour : aucun record à garder.
        let profile = profile.filter(|_| game.as_ref().is_none_or(|g| g.chase.is_none()));
        let keep = profile.zip(game.as_ref().map(|g| g.play.clone()));
        let keep = keep.map(|(p, play)| Records::spawn(p, &config.sim, config.world_id, &play));
        let (records, tap) = keep.transpose()?.unzip();
        let chase = game.as_ref().and_then(|g| g.chase.clone());
        let mut sim = Sim::new(config.sim);
        sim.impose_weather(weather.clone());
        sim.enter(game.as_ref());
        let referee = game.map(|g| Referee::new(Arc::new(g), &sim, 0));
        let referee = referee.transpose();
        let referee = referee.map_err(|e| std::io::Error::other(e.to_string()))?;
        let first = Snapshot {
            phase: Phase::Starting,
            time_s: 0.0,
            poses: [pose(&sim, 1, 0); HISTORY],
            battery_v: sim.state().battery.vb,
            current_a: 0.0,
            used_mah: 0.0,
            motor_cmd: [0.0; 4],
            asked: [0.0; 4],
            app: None,
            alert: BatteryAlert::None,
            damage_level: sim.damage().level(),
            maybe_armed: false,
            still: true,
            blades: [[0.0; MAX_BLADES]; 4],
            motors: [0.0; 4],
            arms: [0.0; 4],
            frame: 0.0,
            cells: 0.0,
            strap: 0.0,
            verdict: Verdict::Fit,
            tilt: 0.0,
            laser: [0; 4],
            channels: None,
            fc: FcReport::default(),
            game: referee.as_ref().map(Referee::view),
            at: Instant::now(),
        };
        let (publish, snapshot) = triple_buffer(&first);
        let worker = Worker {
            shared: shared.clone(),
            stats: stats.clone(),
            commands: command_rx,
            events: event_tx,
            slow_events: slow_events.clone(),
            publish,
            view: first,
            network: Network::Shared,
            configurator,
            bench,
            paths: config.betaflight,
            rc,
            sim,
            last_impact: (0, 0.0),
            next_unstable: 0,
            gates: GateWatch::new(config.gates),
            recorder: None,
            weather: 1,
            referee,
            umpire: None,
            tap,
            limits: records.as_ref().map(Records::limits),
            old_report: 0,
        };
        let session = Self {
            shared,
            stats,
            commands,
            events: slow_events,
            loop_events,
            snapshot,
            thread: None,
            header,
            writers: Vec::new(),
            records,
            chase,
            weathers: weather.map(|w| (1, w)).into_iter().collect(),
            asked: 1,
        };
        Ok((session, worker))
    }

    pub fn snapshot(&mut self) -> &Snapshot {
        self.snapshot.read()
    }

    /// Pose il y a `delay_s` secondes, pour un mouvement fluide à toute cadence d'affichage.
    pub fn sample(&mut self, delay_s: f64) -> PoseSample {
        let s = self.snapshot.read();
        let newest = s.poses[HISTORY - 1].step as f64;
        let elapsed = s.at.elapsed().as_secs_f64() - delay_s;
        interpolate(&s.poses, newest + elapsed * 1e3)
    }

    pub fn poll_events(&mut self) -> Vec<Event> {
        // Ces événements ne viennent pas de la boucle : ils portent le pas en cours.
        let now = self.snapshot.read().poses[HISTORY - 1].step;
        let mut all = std::mem::take(&mut *lock(&self.events));
        for e in &mut all {
            e.step = now;
        }
        for w in self.writers.extract_if(.., |w| w.is_finished()) {
            if let Err(e) = w.finish() {
                let kind = EventKind::RecordingStopped(e.to_string());
                all.push(Event { step: now, kind });
            }
        }
        all.extend(std::iter::from_fn(|| self.loop_events.pop().ok()));
        all.sort_by_key(|e| e.step);
        all
    }

    /// Records à battre pour le tour en cours. `None` : session sans profil.
    pub fn records(&self) -> Option<RecordView> {
        self.records.as_ref().map(Records::view)
    }

    /// Records battus et notes du profil, depuis le dernier appel.
    pub fn poll_records(&mut self) -> Vec<RecordNews> {
        self.records.as_ref().map_or(vec![], Records::poll)
    }

    /// Position et attitude du fantôme à l'instant de `p`, calé sur le passage de la ligne.
    /// `None` : ni tour en cours, ni record avec fantôme, ou record plus court que ce temps.
    pub fn ghost(&mut self, p: &PoseSample) -> Option<(DVec3, DQuat)> {
        let start_ns = self.snapshot.read().game?.lap_start_ns?;
        self.records.as_ref()?.ghost(p, start_ns)
    }

    pub fn stats(&self) -> Stats {
        self.stats.read()
    }

    pub fn clear_stats(&self) {
        self.stats.clear();
    }

    /// Priorités obtenues : simulation, puis Betaflight.
    pub fn priorities(&self) -> [Priority; 2] {
        std::array::from_fn(|i| match self.shared.priorities[i].load(Relaxed) {
            2 => Priority::Realtime,
            1 => Priority::Nice,
            _ => Priority::Normal,
        })
    }

    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Ces demandes sont suivies au pas suivant. `false` : trop de demandes en attente.
    pub fn set_paused(&mut self, paused: bool) -> bool {
        self.commands
            .push(Command::Sim(SimCommand::Pause(paused)))
            .is_ok()
    }

    /// Position et attitude du drone de tête d'une poursuite, à l'instant de `p`. `None` : autre
    /// partie.
    pub fn lead(&mut self, p: &PoseSample) -> Option<(DVec3, DQuat)> {
        let view = self.snapshot.read().game?.chase?;
        Some(self.chase.as_ref()?.lead_pose(&view, p.game_ns))
    }

    /// Repose le drone au départ, ou à la dernière place d'une poursuite s'il reste une reprise.
    pub fn reset(&mut self) -> bool {
        self.commands.push(Command::Sim(SimCommand::Reset)).is_ok()
    }

    /// Repose le drone à cette place, pour cette fois seulement.
    pub fn reset_to(&mut self, place: Pose) -> bool {
        let command = SimCommand::ResetTo(place);
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Touches laser d'une hélice, décidées par l'arbitre d'un duel. Voir [`Sim::set_laser`].
    pub fn set_laser(&mut self, rotor: u8, hits: u8) -> bool {
        let command = SimCommand::Laser { rotor, hits };
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Confie la partie à cet arbitre, dès le pas suivant. Remplace le précédent.
    pub fn set_umpire(&mut self, umpire: Box<dyn Umpire>) -> bool {
        self.commands.push(Command::Umpire(umpire)).is_ok()
    }

    /// Relance Betaflight après un plantage ou un changement de réglages.
    pub fn relaunch(&mut self) -> bool {
        self.commands.push(Command::Relaunch).is_ok()
    }

    /// Commence un journal du vol, dès le pas suivant. Remplace celui en cours.
    ///
    /// Le fichier est écrit par un thread à part ; une erreur d'écriture l'arrête là.
    pub fn start_recording(&mut self, path: &Path) -> std::io::Result<bool> {
        let (recorder, writer) = Recorder::create(path, &self.header)?;
        self.writers.push(writer);
        let command = Command::Record(Box::new(recorder));
        Ok(self.commands.push(command).is_ok())
    }

    pub fn stop_recording(&mut self) -> bool {
        self.commands.push(Command::StopRecording).is_ok()
    }

    /// Suivi à la prochaine réapparition. Ignoré si le drone est armé.
    pub fn set_damage(&mut self, level: Level) -> bool {
        let command = SimCommand::Damage(level);
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Panne imposée en vol d'une autre pièce qu'une pale. Voir [`Sim::wear_part`].
    pub fn wear_part(&mut self, part: Part, rotor: u8, level: f64) -> bool {
        let command = SimCommand::WearPart { part, rotor, level };
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Panne imposée en vol, pour un essai ou une leçon. Voir [`Sim::wear_blade`].
    pub fn wear_blade(&mut self, rotor: u8, blade: u8, missing: f64) -> bool {
        let command = SimCommand::WearBlade {
            rotor,
            blade,
            missing,
        };
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Remet à neuf sur place (stand du duel, réglages). Ignoré si le drone est armé ou bouge.
    pub fn repair(&mut self) -> bool {
        self.commands.push(Command::Sim(SimCommand::Repair)).is_ok()
    }

    /// Le pilote va retourner son drone à la main. Voir [`Sim::upright`] : sans la place de le
    /// poser à un mètre à la ronde, rien ne bouge et un refus le dit.
    pub fn upright(&mut self) -> bool {
        self.commands
            .push(Command::Sim(SimCommand::TurnOver))
            .is_ok()
    }

    /// Réparation de terrain, sur place : hélices et batterie. Ignoré si le drone est armé ou
    /// bouge. Voir [`Sim::mend`].
    pub fn mend(&mut self) -> bool {
        self.commands.push(Command::Sim(SimCommand::Mend)).is_ok()
    }

    /// Ignoré si le drone est armé.
    pub fn set_environment(&mut self, env: Environment, wind: DVec3) -> bool {
        let command = SimCommand::Environment(Box::new((env, wind)));
        self.commands.push(Command::Sim(command)).is_ok()
    }

    /// Ignoré si le drone est armé : un événement le dit. `None` : retour au vent uniforme.
    pub fn set_weather(&mut self, w: Option<Arc<Weather>>) -> bool {
        self.asked += 1;
        if self
            .commands
            .push(Command::Weather(self.asked, w.clone()))
            .is_err()
        {
            return false;
        }
        // Les plus anciennes ne serviront plus.
        let oldest = self.snapshot.read().poses[0].weather.0;
        self.weathers.retain(|(n, _)| *n >= oldest);
        self.weathers.extend(w.map(|w| (self.asked, w)));
        true
    }

    /// Météo de cette pose : celle que le vol a vraiment subie.
    pub fn weather(&self, p: &PoseSample) -> Option<&Arc<Weather>> {
        let found = self.weathers.iter().find(|(n, _)| *n == p.weather.0);
        found.map(|(_, w)| w)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // La boucle est finie : le profil écrit les derniers tours et s'arrête.
        if let Some(r) = &mut self.records {
            r.finish();
        }
        // Les journaux en dernier. Une erreur de disque n'empêche pas de fermer le jeu.
        for w in self.writers.drain(..) {
            let _ = w.finish();
        }
    }
}

/// Une nouvelle de Betaflight, reçue par le thread qui l'interroge.
fn hear(news: News, shared: &Shared, slow: &Mutex<Vec<Event>>, records: Option<&Limits>) {
    let kind = match news {
        News::Settings(problems) => {
            shared.flight_forbidden.store(!problems.is_empty(), Relaxed);
            if problems.is_empty() {
                return;
            }
            EventKind::Settings(problems)
        }
        News::Limits(limits) => {
            if let Some(r) = records {
                r.set(limits);
            }
            return;
        }
        News::Silent(why) => EventKind::FlightControllerSilent(why),
    };
    lock(slow).push(Event { step: 0, kind });
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `weather` : numéro de la dernière météo suivie. `game_ns` : temps de jeu.
fn pose(sim: &Sim, weather: u32, game_ns: u64) -> PoseSample {
    let s = sim.state();
    PoseSample {
        step: sim.steps(),
        position: s.position,
        attitude: s.attitude,
        velocity: s.velocity,
        omega: s.omega,
        weather: (sim.weather().map_or(0, |_| weather), sim.weather_steps()),
        game_ns,
    }
}

fn level(p: Priority) -> u32 {
    match p {
        Priority::Realtime => 2,
        Priority::Nice => 1,
        Priority::Normal => 0,
    }
}

/// Moment du pas suivant, quand celui prévu à `due` commence à `start`, et retard abandonné en
/// ns : au-delà de `MAX_LAG`, la simulation ralentit au lieu de rattraper.
fn following(due: Instant, start: Instant) -> (Instant, u64) {
    if start - due > MAX_LAG {
        (start + STEP, (start - due).as_nanos() as u64)
    } else {
        (due + STEP, 0)
    }
}

/// Ce que les règles savent du pilote. `fc` : voir [`trusted`].
fn pilot(channels: Option<[u16; 16]>, device: Device, fc: &FcReport) -> Pilot {
    Pilot {
        armed: fc.armed,
        assisted: fc.assisted,
        switch_up: channels.is_some_and(|c| c[ARM_CHANNEL] > ARMED_ABOVE_US),
        device,
        blocks: fc.blocks.0,
    }
}

/// Ce qu'on peut croire du dernier rapport, lu il y a `age` pas de vol. Jusqu'au premier depuis la
/// relance (`old` : le dernier d'avant), rien n'est sûr. Périmé, il bloque l'armement, et seuls des
/// moteurs qui tournent disent encore « armé ».
fn trusted(fc: FcReport, old: u64, age: u32, turning: bool) -> FcReport {
    let blocks = ArmingBlocks::BOOT_GRACE_TIME;
    if fc.seq <= old {
        FcReport {
            blocks,
            ..FcReport::default()
        }
    } else if age > STALE_STEPS {
        FcReport {
            armed: fc.armed && turning,
            blocks,
            ..fc
        }
    } else {
        fc
    }
}

/// Betaflight muet : relancé seulement avant le départ, jamais une fois le vol commencé.
#[derive(Default)]
struct Silence {
    /// Un moteur a déjà été commandé depuis la dernière relance demandée.
    flown: bool,
    steps: u32,
    /// Réponses depuis le lancement, comptées jusqu'à [`FIRST_ANSWERS`].
    answers: u32,
    relaunches: u32,
}

impl Silence {
    /// Betaflight vient d'être relancé, drone reposé. `asked` : par le joueur ou une sauvegarde ;
    /// c'est alors un nouveau départ.
    fn relaunched(&mut self, asked: bool) {
        if asked {
            *self = Self::default();
        }
        self.answers = 0;
    }

    /// Ordre reçu, une fois que Betaflight a assez répondu pour être cru.
    fn believed(&mut self, motors: Option<[f32; 4]>) -> Option<[f32; 4]> {
        self.answers = (self.answers + u32::from(motors.is_some())).min(FIRST_ANSWERS);
        motors.filter(|_| self.answers == FIRST_ANSWERS)
    }

    /// À chaque pas ; `motors` : ordre reçu ; `paused` : ne pas compter ce pas. Rend le numéro de la
    /// relance à faire, ou une erreur après la dernière.
    fn step(&mut self, motors: Option<[f32; 4]>, paused: bool) -> Result<Option<u32>, String> {
        if let Some(m) = motors {
            self.flown |= m.iter().any(|c| *c > 0.0);
            self.steps = 0;
        } else if !paused {
            self.steps = self.steps.saturating_add(1);
        }
        if self.flown || self.steps < SILENT_STEPS {
            return Ok(None);
        }
        if self.relaunches == MAX_RELAUNCHES {
            return Err(STILL_SILENT.into());
        }
        (self.steps, self.relaunches) = (0, self.relaunches + 1);
        Ok(Some(self.relaunches))
    }
}

struct Worker {
    shared: Arc<Shared>,
    stats: Arc<Meter>,
    commands: rtrb::Consumer<Command>,
    events: rtrb::Producer<Event>,
    /// Événements rares, venus d'ailleurs que de la boucle.
    slow_events: Arc<Mutex<Vec<Event>>>,
    publish: Input<Snapshot>,
    view: Snapshot,
    network: Network,
    configurator: bool,
    bench: bool,
    paths: SitlPaths,
    rc: Box<dyn RcSource>,
    sim: Sim,
    /// Pas et impulsion du dernier choc annoncé.
    last_impact: (u64, f64),
    /// Pas à partir duquel un calcul impossible est annoncé de nouveau.
    next_unstable: u64,
    gates: GateWatch,
    recorder: Option<Recorder>,
    /// Numéro de la dernière météo suivie.
    weather: u32,
    referee: Option<Referee>,
    umpire: Option<Box<dyn Umpire>>,
    /// Vers le profil. `None` : aucun record gardé.
    tap: Option<Tap>,
    limits: Option<Limits>,
    /// Dernier rapport d'avant la relance de Betaflight : il ne vaut plus rien.
    old_report: u64,
}

impl Worker {
    fn run(mut self) {
        let result = catch_unwind(AssertUnwindSafe(|| self.fly()));
        let message = match result {
            Ok(Ok(())) => return,
            Ok(Err(e)) => e,
            Err(_) => "Erreur interne de la simulation : relancez le vol".into(),
        };
        let step = self.sim.steps();
        let kind = EventKind::Failed(message);
        lock(&self.slow_events).push(Event { step, kind });
    }

    fn emit(&mut self, kind: EventKind) {
        let step = self.sim.steps();
        if self.events.push(Event { step, kind }).is_err() {
            self.stats.events_lost.fetch_add(1, Relaxed);
        }
    }

    fn fly(&mut self) -> Result<(), String> {
        let shared = self.shared.clone();
        let stopped = || shared.stop.load(Relaxed);
        let mut link = SitlLink::new(&self.network).map_err(|e| e.to_string())?;
        let mut sitl = match SitlProcess::launch_in(&self.network, &self.paths, &stopped) {
            Err(_) if stopped() => return Ok(()),
            r => r.map_err(|e| e.to_string())?,
        };
        if self.configurator
            && let Err(e) = sitl.open_to_configurator()
        {
            self.emit(EventKind::ConfiguratorShut(format!(
                "Betaflight Configurator ne peut pas se brancher, port {CONFIGURATOR_PORT} : {e}"
            )));
        }
        let required = Required {
            yaw_motors_reversed: self.sim.params().bf_required.yaw_motors_reversed,
        };
        let (forbid, slow) = (self.shared.clone(), self.slow_events.clone());
        let to_records = self.limits.take();
        let (watcher, mut fc) =
            Watcher::spawn(self.network.clone(), GAME_PORT, required, move |news| {
                hear(news, &forbid, &slow, to_records.as_ref());
            })
            .map_err(|e| format!("Surveillance de Betaflight : {e}"))?;
        // Après Watcher, Betaflight et le relais : seul ce thread garde la priorité obtenue ici.
        let own = raise_current_thread();
        self.shared.priorities[0].store(level(own), Relaxed);
        self.shared.priorities[1].store(level(sitl.priority()), Relaxed);

        // Ce qu'il a envoyé en démarrant ne répond à aucune mesure.
        link.poll_motors();
        // Même jamais en vol, ses réglages en disent la raison.
        watcher.suspend(false);
        let hardware = self.sim.params().physics_hash();
        let (mut fc_seq, mut fc_age) = (0, 0u32);
        let mut second = (0u64, 0u64);
        let mut gap = 0u64;
        // Dernière phase annoncée : les demandes en changent aussi, hors du calcul d'un pas.
        let mut known = self.sim.phase();
        let mut received = link.stats().motors_received;
        let mut silence = Silence::default();
        let mut next = Instant::now() + STEP;
        while !stopped() {
            if let Some(d) = next.checked_duration_since(Instant::now() + SPIN) {
                sleep(d);
            }
            while Instant::now() < next {
                std::hint::spin_loop();
            }
            let start = Instant::now();
            let wake = start - next;
            let late_ns;
            (next, late_ns) = following(next, start);
            if late_ns > 0 {
                self.stats.slowed();
            }

            let motors = link.poll_motors();
            let mut relaunch = false;
            while let Ok(c) = self.commands.pop() {
                match c {
                    Command::Sim(SimCommand::TurnOver) => self.turn_over(),
                    Command::Sim(c) => self.obey(c),
                    Command::Weather(n, w) => self.change_weather(n, w),
                    Command::Relaunch => relaunch = true,
                    Command::Umpire(u) => self.umpire = Some(u),
                    c => self.record(c),
                }
            }
            if self.sim.steps().is_multiple_of(100) {
                match sitl.state() {
                    SitlState::Running => {}
                    SitlState::Saved => {
                        // Un refus se dira à la relance, avec sa raison.
                        let kept = sitl.settle(&hardware);
                        let kept = kept.unwrap_or(Saved::Unchanged);
                        self.emit(EventKind::FlightControllerSaved(kept));
                        relaunch = true;
                    }
                    SitlState::Crashed(why) => {
                        if let Ok(kept @ (Saved::Kept | Saved::Restored)) = sitl.settle(&hardware) {
                            self.emit(EventKind::FlightControllerSaved(kept));
                        }
                        self.emit(EventKind::FlightControllerCrashed(why));
                        watcher.suspend(true);
                        relaunch = self.wait_for_relaunch();
                    }
                }
            }
            // Certains onglets du logiciel enregistrent sans redémarrer.
            if self.bench
                && !relaunch
                && self.sim.steps().is_multiple_of(1000)
                && sitl.keep_saved(&hardware)
            {
                self.emit(EventKind::FlightControllerSaved(Saved::Kept));
            }
            let asked = relaunch;
            // Un réglage à corriger rend aussi muet, et le joueur en est déjà averti. Seulement si ce
            // Betaflight a répondu : l'interdiction peut dater d'avant sa relance.
            let explained =
                self.shared.flight_forbidden.load(Relaxed) && fc.read().seq > self.old_report;
            let wait = self.sim.phase() == Phase::Paused || explained;
            let verdict = if asked {
                Ok(None)
            } else {
                silence.step(motors, wait)
            };
            if !matches!(verdict, Ok(None)) {
                let _ = sitl.note_silence();
            }
            if let Some(n) = verdict? {
                // Dit à chaque fois : la relance ne doit pas cacher la panne.
                self.emit(EventKind::FlightControllerSilent(format!(
                    "Betaflight ne répond pas avant le départ : relance {n} sur {MAX_RELAUNCHES}"
                )));
                relaunch = true;
            }
            if relaunch {
                watcher.suspend(true);
                match sitl.relaunch(&stopped) {
                    Err(_) if stopped() => return Ok(()),
                    r => r.map_err(|e| e.to_string())?,
                }
                link.on_restart();
                watcher.relaunched();
                // Déjà « au départ », la phase ne change pas : personne d'autre ne la réveillerait.
                watcher.suspend(false);
                silence.relaunched(asked);
                self.view.asked = [0.0; 4];
                self.old_report = fc.read().seq;
                self.obey(SimCommand::Restarted);
                self.shared.priorities[1].store(level(sitl.priority()), Relaxed);
                next = Instant::now() + STEP;
                continue;
            }

            let motors = silence.believed(motors);
            if let Some(asked) = motors {
                self.view.asked = asked;
            }
            let last = *fc.read();
            let fresh = last.seq != fc_seq;
            fc_seq = last.seq;
            fc_age = match self.sim.phase() {
                _ if fresh => 0,
                Phase::Paused | Phase::Frozen => fc_age,
                _ => fc_age.saturating_add(1),
            };
            let turning = self.sim.motor_cmd().iter().any(|c| *c > 0.0);
            let report = trusted(last, self.old_report, fc_age, turning);
            let mut channels = self.rc.channels(&RcView {
                step: self.sim.steps(),
                time_s: self.sim.time_s(),
                phase: self.sim.phase(),
                state: self.sim.state(),
                fc: &report,
            });
            if self.shared.flight_forbidden.load(Relaxed) {
                // Sans voies, Betaflight refuse d'armer, quel que soit son réglage.
                channels = None;
            }
            // Batterie débranchée : l'ordre arrive, le courant manque.
            let powered = motors.map(|m| if self.bench { [0.0; 4] } else { m });
            let input = TickInput {
                motors: powered,
                rc: channels,
                estimated_tilt: fresh.then_some(report.estimated_tilt),
            };
            let pilot = pilot(channels, self.rc.device(), &report);
            if let Some(r) = &mut self.recorder {
                let game = self.referee.as_ref().map(|referee| GameInput {
                    referee,
                    pilot,
                    late_ns,
                });
                r.tick_in_game(&mut self.sim, &input, game);
                if !r.is_healthy() {
                    self.recorder = None; // `poll_events` dira pourquoi
                }
            }
            let out = self.sim.advance(&input);
            link.send_fdm(&out.fdm);
            if let Some(c) = &out.rc {
                link.send_rc(out.fdm.time_s, c);
            }

            let phase = self.sim.phase();
            if phase != known {
                known = phase;
                self.emit(EventKind::Phase(phase));
                watcher.suspend(matches!(phase, Phase::Paused | Phase::Frozen));
            }
            let step = self.sim.steps();
            if out.unstable && step >= self.next_unstable {
                self.next_unstable = step + UNSTABLE_PAUSE_STEPS;
                self.emit(EventKind::Unstable(phase));
            }
            let position = (phase == Phase::Flying).then_some(self.sim.state().position);
            for (index, crossing) in self.gates.step(position) {
                let kind = EventKind::Gate { index, crossing };
                if self.events.push(Event { step, kind }).is_err() {
                    self.stats.events_lost.fetch_add(1, Relaxed);
                }
            }
            if let Some(i) = out.impact {
                let steps = self.sim.steps();
                let (last, strongest) = self.last_impact;
                let repeated = steps <= last + IMPACT_PAUSE_STEPS && i.impulse < 2.0 * strongest;
                if i.speed > MIN_IMPACT_SPEED && !repeated {
                    self.last_impact = (steps, i.impulse);
                    self.emit(EventKind::Impact(i));
                }
            }
            for c in out.damage.into_iter().flatten() {
                let tenth = |x: f64| (10.0 * x).floor();
                if c.before == 0.0 || tenth(c.after) > tenth(c.before) {
                    self.emit(EventKind::Damage(c));
                }
            }
            self.judge(&out, &pilot, late_ns);
            self.view.app = sitl.configurator_connected();
            self.publish(channels, report);
            if let Some(u) = &mut self.umpire {
                let mut orders = Orders::new();
                u.step(&self.view, &out, &mut orders);
                orders.into_iter().for_each(|c| self.obey(c));
            }

            let total = link.stats().motors_received;
            let replies = total - received;
            received = total;
            gap = if replies > 0 { 0 } else { gap + 1 };
            if matches!(phase, Phase::Flying | Phase::Frozen) {
                self.stats.step(wake, start.elapsed(), gap, replies);
                second = (second.0 + 1, second.1 + replies);
                if second.0 == 1000 {
                    self.stats.second(second.1);
                    second = (0, 0);
                }
            } else {
                (second, gap) = ((0, 0), 0);
            }
        }
        if self.bench {
            // Le pilote débranche : le réglage enregistré juste avant compte aussi.
            let _ = sitl.close(&hardware);
        }
        Ok(())
    }

    /// Toute demande passe par ici : elle est écrite au journal avant d'être suivie.
    fn obey(&mut self, c: SimCommand) {
        // Le joueur demande à repartir : au milieu d'une poursuite, c'est une reprise.
        let again = self.referee.as_ref().and_then(Referee::again);
        let c = match (c, again) {
            (SimCommand::Reset, Some(spot)) => game::reset_to(spot),
            (c, _) => c,
        };
        if let Some(r) = &mut self.recorder {
            r.command(&c);
        }
        if let Some(why) = self.sim.refusal(&c) {
            self.emit(EventKind::Refused(why));
        }
        let mut events = Events::new();
        game::apply(&mut self.sim, self.referee.as_mut(), c, &mut events);
        if let Some(t) = &mut self.tap {
            t.tries(&events);
        }
        self.tell(events);
    }

    /// Le joueur demande à retourner son drone. Refusé, rien ne bouge et il sait pourquoi :
    /// revenir au départ reste son choix.
    fn turn_over(&mut self) {
        match self.sim.upright_refusal(true) {
            Some(why) => self.emit(EventKind::Refused(why)),
            None => self.obey(SimCommand::TurnOver),
        }
    }

    fn tell(&mut self, events: Events) {
        for e in events {
            self.emit(EventKind::Game(e));
        }
    }

    /// Les règles jugent le pas qui vient d'être calculé.
    fn judge(&mut self, out: &TickOutput, pilot: &Pilot, late_ns: u64) {
        let Some(r) = &mut self.referee else { return };
        let mut events = Events::new();
        let request = r.step(&self.sim, out, pilot, late_ns, &mut events);
        if let Some(t) = &mut self.tap {
            t.step(&self.sim, r, pilot, &events);
        }
        self.tell(events);
        match request {
            Some(Request::Respawn) => self.obey(SimCommand::Reset),
            Some(Request::Again(spot)) => self.obey(game::reset_to(spot)),
            Some(Request::Upright) => self.obey(SimCommand::Upright),
            None => {}
        }
    }

    fn change_weather(&mut self, number: u32, w: Option<Arc<Weather>>) {
        if self.sim.maybe_armed() {
            self.emit(EventKind::WeatherRefused);
        } else {
            self.weather = number;
        }
        self.obey(SimCommand::Weather(w));
    }

    fn record(&mut self, c: Command) {
        // L'ancien journal se ferme sur son propre thread, pas ici.
        self.recorder = match c {
            Command::Record(r) => Some(*r),
            _ => None,
        };
    }

    /// Betaflight a planté : tout est figé jusqu'à la demande du joueur ou l'arrêt.
    fn wait_for_relaunch(&mut self) -> bool {
        while !self.shared.stop.load(Relaxed) {
            while let Ok(c) = self.commands.pop() {
                match c {
                    // Le joueur ne revient pas au départ de lui-même : Betaflight n'est plus là.
                    Command::Sim(SimCommand::Reset) => self.obey(SimCommand::Restarted),
                    // Betaflight n'est plus là : personne à qui montrer le drone retourné.
                    Command::Sim(SimCommand::TurnOver) => {}
                    Command::Sim(c) => self.obey(c),
                    Command::Weather(n, w) => self.change_weather(n, w),
                    Command::Relaunch => return true,
                    Command::Umpire(u) => self.umpire = Some(u),
                    c => self.record(c),
                }
            }
            sleep(Duration::from_millis(5));
        }
        false
    }

    fn publish(&mut self, channels: Option<[u16; 16]>, fc: FcReport) {
        let (sim, v) = (&self.sim, &mut self.view);
        let s = sim.state();
        let capacity = &sim.params().battery;
        v.poses.rotate_left(1);
        v.poses[HISTORY - 1] = pose(
            sim,
            self.weather,
            self.referee.as_ref().map_or(0, Referee::ns),
        );
        v.phase = sim.phase();
        v.time_s = sim.time_s();
        v.battery_v = s.battery.vb;
        v.current_a = s.current;
        v.used_mah = (1.0 - s.battery.soc) * capacity.capacity_c / 3.6;
        v.motor_cmd = sim.motor_cmd();
        v.damage_level = sim.damage().level();
        (v.maybe_armed, v.still) = (sim.maybe_armed(), sim.is_still());
        for (rotor, to) in v.blades.iter_mut().enumerate() {
            let from = sim.damage().blades(rotor);
            to[..from.len()].copy_from_slice(from);
        }
        let d = sim.damage();
        v.motors = std::array::from_fn(|k| d.part(Part::Motor, k));
        v.arms = std::array::from_fn(|k| d.part(Part::Arm, k));
        (v.frame, v.cells, v.strap) = (
            d.part(Part::Frame, 0),
            d.part(Part::Cells, 0),
            d.part(Part::Strap, 0),
        );
        v.verdict = d.verdict();
        v.tilt = (s.attitude * DVec3::Z).angle_between(DVec3::Z);
        v.laser = *sim.laser();
        v.channels = channels;
        v.fc = fc;
        v.game = self.referee.as_ref().map(Referee::view);
        v.at = Instant::now();
        let alert = s.battery.alert(sim.params());
        if alert != v.alert {
            v.alert = alert;
            self.emit(EventKind::Battery(alert));
        }
        self.publish.write(self.view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{drone, setup, still_sim};
    use crate::records::tests::{PILOT, carry, folder};
    use drone_profile::Labels;

    /// Pas sans réponse jusqu'à la prochaine décision.
    fn silent_steps(s: &mut Silence, paused: bool) -> (u32, Result<Option<u32>, String>) {
        for k in 1..=2 * SILENT_STEPS {
            match s.step(None, paused) {
                Ok(None) => {}
                other => return (k, other),
            }
        }
        (0, Ok(None))
    }

    #[test]
    fn a_silent_start_is_relaunched_twice_then_given_up() {
        let mut s = Silence::default();
        assert_eq!(silent_steps(&mut s, true).0, 0, "relancé pendant une pause");
        // Désarmé, il répond : chaque réponse remet l'attente à zéro.
        for _ in 0..SILENT_STEPS - 1 {
            assert_eq!(s.step(None, false), Ok(None));
        }
        assert_eq!(s.step(Some([0.0; 4]), false), Ok(None));
        for n in 1..=2 {
            assert_eq!(silent_steps(&mut s, false), (3_000, Ok(Some(n))));
        }
        assert_eq!(
            silent_steps(&mut s, false),
            (3_000, Err(STILL_SILENT.into()))
        );
    }

    /// Bloqué, Betaflight répond quand même une fois ; et une fois encore après 500 ms sans paquet.
    #[test]
    fn a_lone_answer_is_not_a_flight() {
        let mut s = Silence::default();
        let still = Some([0.0; 4]);
        assert_eq!([s.believed(still), s.believed(still)], [None; 2]);
        s.answers = 0;
        for _ in 1..FIRST_ANSWERS {
            assert_eq!(s.believed(still), None);
            assert_eq!(s.believed(None), None);
        }
        assert_eq!(s.believed(still), still);
        assert_eq!(s.believed(None), None);
        assert_eq!(s.believed(still), still);
    }

    /// Une relance demandée repose le drone : tout recommence. Celle de la surveillance se compte.
    #[test]
    fn an_asked_relaunch_is_a_new_start() {
        let mut s = Silence::default();
        assert_eq!(silent_steps(&mut s, false), (SILENT_STEPS, Ok(Some(1))));
        s.relaunched(false);
        assert_eq!(silent_steps(&mut s, false), (SILENT_STEPS, Ok(Some(2))));
        s.step(Some([0.1; 4]), false).unwrap();
        s.relaunched(true);
        for _ in 1..SILENT_STEPS {
            assert_eq!(s.step(None, false), Ok(None));
        }
        s.relaunched(true);
        assert_eq!(silent_steps(&mut s, false), (SILENT_STEPS, Ok(Some(1))));
    }

    #[test]
    fn a_flight_already_started_is_never_relaunched() {
        let mut s = Silence::default();
        assert_eq!(s.step(Some([0.05; 4]), false), Ok(None));
        // Reposé et désarmé : ce vol a quand même commencé.
        assert_eq!(s.step(Some([0.0; 4]), false), Ok(None));
        assert_eq!(silent_steps(&mut s, false), (0, Ok(None)));
    }

    /// 3 ms de retard se rattrapent ; 50 ms ne lancent pas une rafale de pas.
    #[test]
    fn a_small_delay_is_caught_up_and_a_long_one_slows_the_flight() {
        let ms = Duration::from_millis;
        let zero = Instant::now();
        // Pas lancés sans attendre dès que leur moment est passé, après un blocage.
        let burst = |late: Duration| {
            let (mut due, mut steps, mut slowed) = (zero, 0, 0);
            while due <= zero + late {
                let (next, slow) = following(due, zero + late);
                (due, steps, slowed) = (next, steps + 1, slowed + slow);
            }
            (steps, slowed)
        };
        assert_eq!(burst(ms(3)), (4, 0));
        // Tout le retard compte pour le classement du tour.
        assert_eq!(burst(ms(50)), (1, 50_000_000));
    }

    /// Le dernier rapport d'avant une relance dit « armé », et ne vaut plus rien.
    #[test]
    fn a_report_from_before_the_relaunch_is_ignored() {
        let report = |seq| FcReport {
            seq,
            armed: true,
            assisted: true,
            ..FcReport::default()
        };
        let mut channels = [1000; 16];
        channels[ARM_CHANNEL] = 2000;
        let at = |seq, age, turning| {
            let fc = trusted(report(seq), 7, age, turning);
            pilot(Some(channels), Device::Radio, &fc)
        };
        let seen = |seq| at(seq, 0, false);
        let old = Pilot {
            armed: false,
            assisted: false,
            switch_up: true,
            device: Device::Radio,
            blocks: ArmingBlocks::BOOT_GRACE_TIME.0,
        };
        assert_eq!(seen(7), old);
        let new = Pilot {
            armed: true,
            assisted: true,
            blocks: 0,
            ..old
        };
        assert_eq!(seen(8), new);
        // Plus lu depuis une seconde : on ne peut plus armer ; en vol, les moteurs disent la suite.
        assert_eq!(at(8, STALE_STEPS, false), new);
        let blocks = old.blocks;
        assert_eq!(at(8, STALE_STEPS + 1, true), Pilot { blocks, ..new });
        let armed = false;
        let stale = at(8, STALE_STEPS + 1, false);
        assert_eq!(
            stale,
            Pilot {
                armed,
                blocks,
                ..new
            }
        );
    }

    /// Le vent lu à une pose, à la place d'une hélice, est au bit près celui du pas suivant.
    #[test]
    fn the_shown_wind_is_the_felt_wind() {
        let toml =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let gusty = include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml");
        let mut sim = Sim::new(SimConfig {
            params: drone_params::DroneParams::from_toml(toml).unwrap(),
            world: drone_core::World::flat(0.0),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: crate::Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 1,
            damage: Level::Off,
        });
        let weather = Weather::new(weather::Setup {
            scenario: weather::Scenario::from_toml(gusty).unwrap(),
            seed: 9,
            shelter: 0.0,
            ground_z_m: 0.0,
        });
        let weather = Arc::new(weather.unwrap());
        sim.set_weather(Some(weather.clone())).unwrap();
        let turn = DQuat::from_rotation_y(0.6);
        let mut start = drone_core::State::new(sim.params(), DVec3::Z * 20.0, turn);
        start.velocity = DVec3::X * 15.0;
        sim.set_state(start);
        for _ in 0..1_000 {
            let shown = pose(&sim, 4, 0);
            assert_eq!(shown.weather.0, 4);
            sim.advance(&crate::TickInput {
                motors: Some([0.0; 4]),
                rc: None,
                estimated_tilt: None,
            });
            let r = DVec3::from_array(sim.params().rotors[2].pos_m);
            let read = weather.wind(shown.weather.1, shown.position + shown.attitude * r);
            assert_eq!(read, sim.wind()[2]);
        }
    }

    /// Au milieu d'une poursuite, « recommencer » pose le drone à la dernière place ; le drone de
    /// tête attend 10 m plus loin.
    #[test]
    fn asking_again_in_a_chase_resumes_it() {
        let root = folder("poursuite");
        let sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let (_, course) = crate::chase::tests::round();
        let chase = Arc::new(crate::chase::tests::setup(&drone_core::World::flat(0.0)));
        let config = SessionConfig {
            sim: sim.config().clone(),
            world_id: [1; 32],
            gates: vec![],
            betaflight: SitlPaths {
                elf: "absent".into(),
                settings: String::new(),
                workdir: root.join("betaflight"),
            },
        };
        let game = GameSetup {
            course: Arc::new(course),
            zone: None,
            chase: Some(chase.clone()),
            ..setup()
        };
        let start = Start {
            game: Some(game),
            ..Start::default()
        };
        let rc = |_: &RcView| None;
        let made = Session::prepare(config, start, None, Box::new(rc));
        let (mut session, mut worker) = made.unwrap();
        let route = chase.lead().route();
        // Le long du tracé, à 10 m/s, jusqu'après la première place de reprise.
        for k in 0..3_500 {
            let mut s = *worker.sim.state();
            let d = route.dot(0.01 * f64::from(k));
            (s.position, s.velocity) = (d.at, d.direction * 10.0);
            worker.sim.set_state(s);
            let out = worker.sim.advance(&TickInput {
                motors: Some([0.0; 4]),
                rc: Some([1000; 16]),
                estimated_tilt: None,
            });
            worker.judge(&out, &PILOT, 0);
            worker.publish(None, FcReport::default());
        }
        let now = session.snapshot().poses[HISTORY - 1];
        let view = session.snapshot().game.unwrap().chase.unwrap();
        assert_eq!(
            session.lead(&now),
            Some(chase.lead_pose(&view, now.game_ns))
        );

        worker.obey(SimCommand::Reset);
        worker.publish(None, FcReport::default());
        let spot = chase.spots()[1];
        let now = session.snapshot().poses[HISTORY - 1];
        assert!(now.position.distance(spot.ground) < 0.2, "{}", now.position);
        let (lead, _) = session.lead(&now).unwrap();
        assert_eq!(lead, route.dot(spot.along_m + 10.0).at);
        // Plus de reprise : la demande suivante recommence la partie.
        worker.obey(SimCommand::Reset);
        assert!(worker.sim.state().position.length() < 0.2);
        drop(session);
    }

    /// Une session sans Betaflight : les pas sont faits à la main.
    #[test]
    fn the_flight_feeds_the_records_and_closing_waits_for_them() {
        let root = folder("session");
        let sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let config = || SessionConfig {
            sim: sim.config().clone(),
            world_id: [1; 32],
            gates: vec![],
            betaflight: SitlPaths {
                elf: "absent".into(),
                settings: String::new(),
                workdir: root.join("betaflight"),
            },
        };
        let start = || Start {
            weather: None,
            game: Some(setup()),
            ..Start::default()
        };
        let profile = ProfileSetup {
            root: root.to_path_buf(),
            id: "essai".into(),
            labels: Labels::default(),
        };
        let rc = |_: &RcView| None;
        let (session, _) = Session::prepare(config(), start(), None, Box::new(rc)).unwrap();
        assert!(session.records().is_none());

        let made = Session::prepare(config(), start(), Some(profile.clone()), Box::new(rc));
        let (mut session, mut worker) = made.unwrap();
        let limits = [Some("80".into()), Some("45".into())];
        let to_records = worker.limits.take();
        hear(
            News::Limits(limits.clone()),
            &worker.shared,
            &worker.slow_events,
            to_records.as_ref(),
        );
        drop(to_records);
        let fly = |worker: &mut Worker, from: u32, to: u32| {
            for k in from..to {
                carry(&mut worker.sim, k, 2.0);
                let out = worker.sim.advance(&TickInput {
                    motors: Some([0.0; 4]),
                    rc: Some([1000; 16]),
                    estimated_tilt: None,
                });
                worker.judge(&out, &PILOT, 0);
                worker.publish(None, FcReport::default());
            }
        };
        fly(&mut worker, 1, 2_500);
        let end = Instant::now() + Duration::from_secs(3);
        while session.records().unwrap().ghost.is_none() {
            assert!(Instant::now() < end, "aucun record");
            sleep(Duration::from_millis(2));
        }
        let now = session.snapshot().poses[HISTORY - 1];
        assert!(session.ghost(&now).is_some());
        let beaten = |n: &RecordNews| matches!(n, RecordNews::Beaten { .. });
        assert_eq!(
            session.poll_records().iter().filter(|n| beaten(n)).count(),
            1
        );
        let lap = session.records().unwrap().lap.unwrap();
        assert_eq!(
            [&lap.labels.throttle_limit, &lap.labels.angle_limit],
            limits.each_ref()
        );

        // Trois tours à la suite, écrits seulement pendant la fermeture.
        let lock = std::fs::File::options()
            .append(true)
            .open(root.join("profiles/essai/.ghosts.lock"))
            .unwrap();
        lock.lock().unwrap();
        fly(&mut worker, 2_500, 6_500);
        drop(worker);
        let free = std::thread::spawn(move || {
            sleep(Duration::from_millis(200));
            drop(lock);
        });
        let sheets = std::fs::read_dir(root.join("profiles/essai/records")).unwrap();
        let sheet = sheets.map(|e| e.unwrap().path()).find(|p| p.is_dir());
        let revisions = || {
            std::fs::read_dir(sheet.as_ref().unwrap().join("rev"))
                .unwrap()
                .count()
        };
        let before = revisions();
        drop(session);
        assert!(revisions() > before, "fermée avant la dernière écriture");
        free.join().unwrap();
    }
}
