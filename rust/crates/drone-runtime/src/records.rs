//! Records et fantôme d'un vol. La boucle dépose des faits dans une file ([`Tap`]) sans jamais
//! attendre ; un thread à part tient le profil, écrit les tours et relit le fantôme.
use crate::game::{Play, Referee, calm};
use crate::session::lock;
use crate::{Level, PoseSample, Sim, SimConfig};
use drone_core::{Environment, MachCurve, PHYSICS_VERSION};
use drone_params::DroneParams;
use drone_profile::{
    Best, Conditions, DAMAGE_OFF, GAMEPAD, Ghost, Labels, Profile, ProfileError, RADIO, Reason,
    Record, Tries, WeatherKey,
};
use drone_rules::{
    Device, Events, Flight, GameEvent, Lesson, LessonEvent, Mode, Outcome, Pilot, Reasons, Timed,
};
use glam::{DQuat, DVec3};
use std::fmt::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, SystemTime};
use weather::{Scenario, Weather};

/// 80 s de poses : le temps qu'un disque lent finisse d'écrire.
const QUEUE: usize = 8192;
/// Places que les poses laissent aux événements du tour.
const RESERVED: usize = 256;
/// Une pose tous les 10 pas.
const POSE_NS: u64 = 10_000_000;
/// Repos du thread quand la file est vide. La boucle ne le réveille pas : ce serait un appel
/// au système.
const REST: Duration = Duration::from_millis(10);

/// Où garder les records du pilote.
#[derive(Clone, Debug)]
pub struct ProfileSetup {
    /// `<racine>/profiles/<id>/`, créé au besoin.
    pub root: PathBuf,
    pub id: String,
    /// Noms affichés avec un record. La météo et les limites de Betaflight sont remplies ici.
    pub labels: Labels,
}

/// Où en est l'écriture du dernier tour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Saving {
    /// Rien à écrire : aucun tour, ou record non battu.
    #[default]
    Nothing,
    Pending,
    Written,
    Failed,
}

/// Records à battre dans les conditions du tour en cours.
#[derive(Clone, Debug, Default)]
pub struct RecordView {
    pub saving: Saving,
    /// Départ et pilotage du tour auquel répondent les champs suivants.
    pub flown: Option<(u64, Flight, Device)>,
    pub lap: Option<Arc<Record>>,
    pub three_laps: Option<Arc<Record>>,
    pub ghost: Option<Arc<Ghost>>,
}

/// Genre d'une note : le jeu le traduit, le texte va au journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// Fichier du profil illisible, remplacé ou mis de côté.
    File,
    /// Record ou essai impossible à écrire.
    Unsaved,
    /// Temps écarté : disque trop lent.
    SlowDisk,
    /// Temps écarté : simulation ralentie.
    Slowed,
    /// Record gardé sans son fantôme.
    NoGhost,
    /// Radio ou manette changée pendant l'essai.
    Device,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecordNews {
    Beaten {
        what: Best,
        ns: u64,
        ranked: bool,
    },
    /// Essai d'une leçon écrit dans la progression.
    Try(Tries),
    /// À montrer au joueur : profil, record ou fantôme illisible ou impossible à écrire.
    Note(Note, String),
}

/// Choix du joueur avant un vol.
pub struct Choice<'a> {
    /// Voir `drone_course::map_hash`.
    pub map: [u8; 32],
    pub mode: &'a Mode,
    pub params: &'a DroneParams,
    /// Voir [`crate::environment`].
    pub env: Environment,
    pub weather: Option<Arc<Weather>>,
    /// En vol, le vent suivra les obstacles de cette carte.
    pub obstacles: bool,
    pub damage: Level,
}

impl Choice<'_> {
    /// Acro ou assisté, radio ou manette.
    fn conditions(&self) -> Vec<(Flight, Device, Conditions)> {
        let keys = Keys::new(&self.map, self.mode.rules_blake3(), self.params);
        let set = Set {
            weather: self.weather.clone(),
            world: world_key(&self.env, DVec3::ZERO),
            damage: self.damage,
        };
        let mut all = vec![];
        for flight in [Flight::Acro, Flight::Assisted] {
            for device in [Device::Radio, Device::Gamepad] {
                let mut c = keys.of(&set, flight, device);
                if let Some(w) = &mut c.weather {
                    w.obstacles |= self.obstacles;
                }
                all.push((flight, device, c));
            }
        }
        all
    }
}

/// Records d'un pilotage. Au moins un des deux existe.
#[derive(Clone, Debug, PartialEq)]
pub struct BestTimes {
    pub flight: Flight,
    pub device: Device,
    pub ranked: bool,
    pub lap: Option<Record>,
    pub three_laps: Option<Record>,
}

/// Records à battre avant un vol, sans session, et les notes du profil. Quatre au plus : Acro ou
/// assisté, radio ou manette. Attend le disque ; un vol peut écrire dans le même profil.
pub fn best_times(
    root: &Path,
    id: &str,
    choice: Choice,
) -> Result<(Vec<BestTimes>, Vec<String>), ProfileError> {
    // Lire ne crée rien.
    if !Profile::exists(root, id)? {
        return Ok((vec![], vec![]));
    }
    let (profile, notices) = Profile::open(root, id)?;
    let mut all = vec![];
    for (flight, device, c) in choice.conditions() {
        // Les conditions décident du classement : l'autre sorte vient d'une version plus
        // ancienne du jeu.
        all.extend([true, false].into_iter().find_map(|ranked| {
            let best = |what| profile.best(&c, what, ranked).cloned();
            let (lap, three_laps) = (best(Best::Lap), best(Best::ThreeLaps));
            (lap.is_some() || three_laps.is_some()).then_some(BestTimes {
                flight,
                device,
                ranked,
                lap,
                three_laps,
            })
        }));
    }
    Ok((all, notices.iter().map(ToString::to_string).collect()))
}

/// Un temps de ces choix existe sur une autre version de la carte `map`, identifiant complet.
/// Attend le disque.
pub fn has_other_map(
    root: &Path,
    id: &str,
    choice: &Choice,
    map: &str,
) -> Result<bool, ProfileError> {
    if !Profile::exists(root, id)? {
        return Ok(false);
    }
    let (profile, _) = Profile::open(root, id)?;
    let mut all = choice.conditions().into_iter();
    Ok(all.any(|(_, _, c)| profile.has_other_map(&c, map)))
}

/// Progression d'un élève dans une leçon, sans session, et ses notes ; celles des records se lisent
/// avec [`best_times`]. Attend le disque ; un vol peut écrire dans le même profil.
pub fn progress(
    root: &Path,
    id: &str,
    lesson: &Lesson,
    device: Device,
) -> Result<(Tries, Vec<String>), ProfileError> {
    let name = device_name(device);
    // Lire ne crée rien.
    if !Profile::exists(root, id)? {
        return Ok((Tries::default(), vec![]));
    }
    let (profile, _) = Profile::open(root, id)?;
    let (tries, notice) = profile.progress(lesson.id.as_str(), &lesson.rules_blake3(), name)?;
    Ok((tries, notice.iter().map(ToString::to_string).collect()))
}

/// Nom dans le profil.
fn device_name(d: Device) -> &'static str {
    match d {
        Device::Radio => RADIO,
        Device::Gamepad => GAMEPAD,
        Device::Other => "other",
    }
}

/// Ce que le profil doit savoir des conditions, pris dans la boucle sans allouer.
struct Set {
    weather: Option<Arc<Weather>>,
    /// Empreinte de l'air, de la gravité et du vent uniforme. `None` : la Terre, sans vent.
    world: Option<blake3::Hash>,
    damage: Level,
}

/// Le texte haché est écrit ici, champ par champ : un nom changé dans le code ne cache aucun record.
/// Un champ ajouté au milieu ne s'écrit que s'il diffère de la Terre. Sans allouer : la boucle de
/// vol s'en sert.
fn world_key(env: &Environment, wind: DVec3) -> Option<blake3::Hash> {
    struct Hashed(blake3::Hasher);
    impl Write for Hashed {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.0.update(s.as_bytes());
            Ok(())
        }
    }
    (*env != Environment::default() || wind != DVec3::ZERO).then(|| {
        let mut h = Hashed(blake3::Hasher::new());
        let Environment {
            gravity,
            rho,
            sound_speed,
            battery_r_factor,
            thin_air_factor,
            mach_curve,
        } = env;
        write!(
            h,
            "Environment {{ gravity: {gravity:?}, rho: {rho:?}, sound_speed: {sound_speed:?}, \
             battery_r_factor: {battery_r_factor:?}, thin_air_factor: {thin_air_factor:?}, \
             mach_curve: "
        )
        .and_then(|()| match mach_curve {
            None => h.write_str("None"),
            Some(MachCurve { thrust, torque }) => {
                let [a, b, c, d] = [thrust.x(), thrust.y(), torque.x(), torque.y()];
                write!(h, "{a:?} {b:?} {c:?} {d:?}")
            }
        })
        .and_then(|()| {
            let DVec3 { x, y, z } = wind;
            write!(h, " }} DVec3({x:?}, {y:?}, {z:?})")
        })
        .expect("une empreinte accepte tout");
        h.0.finalize()
    })
}

impl Set {
    fn of(sim: &Sim) -> Self {
        let (env, wind) = sim.environment();
        Self {
            weather: sim.weather().cloned(),
            world: world_key(env, wind),
            damage: sim.damage().level(),
        }
    }
}

enum Fact {
    Start {
        at_ns: u64,
        set: Set,
        pilot: Pilot,
        ranked: bool,
        /// Le tour d'avant s'est perdu dans la file.
        after_loss: bool,
    },
    Pose {
        ns: u64,
        position: DVec3,
        attitude: DQuat,
        pilot: Pilot,
    },
    Gate {
        lap_ns: u64,
    },
    Lap {
        lap: Timed,
        three: Option<Timed>,
        set: Set,
        /// Aucune pose perdue.
        whole: bool,
    },
    /// Essai d'une leçon fini.
    Try {
        ok: bool,
        device: Device,
        /// Appareil changé en route.
        mixed: bool,
    },
}

/// Côté boucle de vol : ni attente, ni allocation, ni fichier.
pub(crate) struct Tap {
    to: rtrb::Producer<Fact>,
    /// Un fait du tour a été perdu : plus rien jusqu'au prochain départ.
    lost: bool,
    /// Un tour perdu n'a pas encore été dit.
    untold: bool,
    whole: bool,
    /// Appareil au début de l'essai en cours.
    device: Device,
    /// Un autre a servi depuis.
    mixed: bool,
}

impl Tap {
    /// Après chaque pas jugé par les règles.
    pub fn step(&mut self, sim: &Sim, referee: &Referee, pilot: &Pilot, events: &Events) {
        self.mixed |= pilot.device != self.device;
        for e in events {
            match e {
                GameEvent::Lesson(LessonEvent::Step { index: 0 }) => {
                    (self.device, self.mixed) = (pilot.device, false);
                }
                GameEvent::LapStart { at_ns } => {
                    (self.lost, self.whole) = (false, true);
                    let after_loss = std::mem::take(&mut self.untold);
                    self.send(Fact::Start {
                        after_loss,
                        at_ns: *at_ns,
                        set: Set::of(sim),
                        pilot: *pilot,
                        ranked: referee.view().unranked == Reasons::default(),
                    });
                }
                GameEvent::Gate { lap_ns, .. } => self.send(Fact::Gate { lap_ns: *lap_ns }),
                GameEvent::Lap { lap, three, .. } => self.send(Fact::Lap {
                    lap: *lap,
                    three: *three,
                    set: Set::of(sim),
                    whole: self.whole,
                }),
                _ => {}
            }
        }
        self.tries(events);
        let ns = referee.ns();
        // En pause, la même pose revient : le fantôme l'ignore.
        if ns.is_multiple_of(POSE_NS) && referee.view().lap_start_ns.is_some() {
            if self.to.slots() <= RESERVED {
                self.whole = false;
                return;
            }
            self.send(Fact::Pose {
                ns,
                position: sim.state().position,
                attitude: sim.state().attitude,
                pilot: *pilot,
            });
        }
    }

    /// Fins d'essai, y compris celles d'une demande suivie entre deux pas.
    pub fn tries(&mut self, events: &Events) {
        for e in events {
            if let GameEvent::Lesson(LessonEvent::TryEnd { outcome, .. }) = e
                // Sinon l'élève lit dans le conseil que cet essai ne compte pas.
                && outcome.counts()
            {
                let _ = self.to.push(Fact::Try {
                    ok: *outcome == Outcome::Success,
                    device: self.device,
                    mixed: self.mixed,
                });
            }
        }
    }

    fn send(&mut self, fact: Fact) {
        if !self.lost && self.to.push(fact).is_err() {
            (self.lost, self.untold) = (true, true);
        }
    }
}

#[derive(Default)]
struct Shared {
    view: Mutex<RecordView>,
    news: Mutex<Vec<RecordNews>>,
    /// `throttle_limit_percent` et `angle_limit`, lus dans Betaflight.
    limits: Mutex<[Option<String>; 2]>,
}

/// Pour donner les limites lues dans Betaflight, depuis le thread qui l'interroge.
#[derive(Clone)]
pub(crate) struct Limits(Arc<Shared>);

impl Limits {
    pub fn set(&self, limits: [Option<String>; 2]) {
        *lock(&self.0.limits) = limits;
    }
}

/// Côté jeu. Libérer le [`Tap`] d'abord : le thread finit alors d'écrire et s'arrête.
pub(crate) struct Records {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    start: DVec3,
}

impl Records {
    pub fn spawn(
        setup: ProfileSetup,
        config: &SimConfig,
        world_id: [u8; 32],
        play: &Play,
    ) -> std::io::Result<(Self, Tap)> {
        let (to, from) = rtrb::RingBuffer::new(QUEUE);
        let shared = Arc::new(Shared::default());
        let start = config.start.ground;
        let keeper = Keeper {
            keys: Keys::new(&world_id, play.rules_blake3(), &config.params),
            lesson: play.lesson().cloned(),
            labels: setup.labels.clone(),
            start,
            shared: shared.clone(),
            profile: None,
            lap: None,
            series: Vec::new(),
            waiting: Vec::new(),
            shown: None,
            said: String::new(),
        };
        let thread = std::thread::Builder::new()
            .name("profil".into())
            .spawn(move || keeper.run(&setup, from))?;
        let records = Self {
            shared,
            thread: Some(thread),
            start,
        };
        let tap = Tap {
            to,
            lost: true,
            untold: false,
            whole: false,
            device: Device::Other,
            mixed: false,
        };
        Ok((records, tap))
    }

    pub fn limits(&self) -> Limits {
        Limits(self.shared.clone())
    }

    pub fn view(&self) -> RecordView {
        lock(&self.shared.view).clone()
    }

    pub fn poll(&self) -> Vec<RecordNews> {
        std::mem::take(&mut *lock(&self.shared.news))
    }

    /// Fantôme à l'instant de cette pose, dans un tour parti à `lap_start_ns`.
    pub fn ghost(&self, p: &PoseSample, lap_start_ns: u64) -> Option<(DVec3, DQuat)> {
        let ghost = lock(&self.shared.view).ghost.clone()?;
        let (position, attitude) = ghost.at(p.game_ns.checked_sub(lap_start_ns)?)?;
        Some((self.start + position, attitude))
    }

    /// Attend la dernière écriture.
    pub fn finish(&mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Tour en cours, vu du profil.
struct Current {
    at_ns: u64,
    /// Celles du départ.
    set: Set,
    flight: Flight,
    device: Device,
    ranked: bool,
    splits_ns: Vec<u64>,
    ghost: Ghost,
}

impl Current {
    /// Vrai si le tour a changé de pilotage, donc de record à battre.
    fn saw(&mut self, pilot: &Pilot) -> bool {
        let before = (self.flight, self.device);
        if pilot.assisted {
            self.flight = Flight::Assisted;
        }
        if pilot.device != self.device {
            self.device = Device::Other;
        }
        before != (self.flight, self.device)
    }
}

/// Conditions d'un temps : la même clé pendant le vol et avant.
struct Keys {
    /// Ce qui ne change pas pendant la session.
    fixed: Conditions,
    calm: Option<Scenario>,
}

impl Keys {
    fn new(map: &[u8; 32], rules_blake3: String, params: &DroneParams) -> Self {
        let fixed = Conditions {
            map_hash: map_format::tagged(map),
            rules_blake3,
            params_blake3: params.physics_hash(),
            physics_version: comparable(PHYSICS_VERSION),
            flight: String::new(),
            device: String::new(),
            world: "etherfpv.base/terre".into(),
            weather: None,
            damage: DAMAGE_OFF.into(),
            damage_hash: params.damage_hash(),
        };
        Self {
            fixed,
            calm: calm(),
        }
    }

    fn of(&self, set: &Set, flight: Flight, device: Device) -> Conditions {
        let mut c = self.fixed.clone();
        c.flight = match flight {
            Flight::Acro => "acro",
            Flight::Assisted => "assisted",
        }
        .into();
        c.device = device_name(device).into();
        if let Some(world) = set.world {
            c.world = world.to_hex().to_string();
        }
        let calm = self.calm.as_ref();
        let weather = set.weather.as_ref();
        let weather = weather.filter(|w| Some(&w.setup().scenario) != calm);
        c.weather = weather.map(|w| {
            let s = w.setup();
            WeatherKey {
                scenario_blake3: blake3::hash(s.scenario.to_toml().as_bytes())
                    .to_hex()
                    .to_string(),
                seed: s.seed,
                shelter: s.shelter,
                obstacles: w.has_map(),
            }
        });
        c.damage = match set.damage {
            Level::Off => DAMAGE_OFF,
            Level::Simplified => "simplified",
            Level::Realistic => "realistic",
        }
        .into();
        c
    }
}

/// Version de la physique dans la clé. Seul un autre majeur change le vol : un ajout neutre ne
/// cache aucun record.
fn comparable(version: &str) -> String {
    let major = version.split('.').next().unwrap_or(version);
    format!("{major}.0.0")
}

/// Record à écrire.
struct Unsaved {
    conditions: Conditions,
    what: Best,
    record: Record,
    ghost: Option<Ghost>,
    /// Le joueur sait déjà que le disque l'a refusé.
    told: bool,
}

struct Keeper {
    keys: Keys,
    /// Leçon dont garder les essais.
    lesson: Option<Arc<Lesson>>,
    labels: Labels,
    start: DVec3,
    shared: Arc<Shared>,
    /// `None` : illisible, le vol continue sans records.
    profile: Option<Profile>,
    lap: Option<Current>,
    /// Passages des tours finis qui se suivent, trois au plus.
    series: Vec<Vec<u64>>,
    /// Refusés par le disque, à proposer encore : le meilleur de chaque sorte.
    waiting: Vec<Unsaved>,
    /// Fantôme montré, ou impossible à lire : une seule lecture, une seule note.
    shown: Option<String>,
    /// Dernière note.
    said: String,
}

impl Keeper {
    fn run(mut self, setup: &ProfileSetup, mut from: rtrb::Consumer<Fact>) {
        match Profile::open(&setup.root, &setup.id) {
            Ok((profile, notices)) => {
                self.profile = Some(profile);
                for n in notices {
                    self.note(Note::File, n.to_string());
                }
            }
            Err(e) => {
                self.note(Note::File, format!("Records indisponibles : {e}"));
                lock(&self.shared.view).saving = Saving::Failed;
            }
        }
        loop {
            // Lu avant la file : rien ne peut plus y entrer après.
            let last = from.is_abandoned();
            while let Ok(fact) = from.pop() {
                self.see(fact);
            }
            if last {
                if !self.waiting.is_empty() {
                    let saving = self.retry();
                    lock(&self.shared.view).saving = saving;
                }
                return;
            }
            sleep(REST);
        }
    }

    fn see(&mut self, fact: Fact) {
        if self.profile.is_none() {
            return;
        }
        match fact {
            Fact::Start {
                at_ns,
                set,
                pilot,
                ranked,
                after_loss,
            } => {
                if after_loss {
                    self.refused(Note::SlowDisk, "Tour non gardé : disque trop lent");
                }
                let mut lap = Current {
                    at_ns,
                    set,
                    flight: Flight::Acro,
                    device: pilot.device,
                    ranked,
                    splits_ns: vec![],
                    ghost: Ghost::default(),
                };
                lap.saw(&pilot);
                self.lap = Some(lap);
                self.aim();
            }
            Fact::Pose {
                ns,
                position,
                attitude,
                pilot,
            } => {
                let Some(lap) = &mut self.lap else { return };
                let lap_ns = ns.saturating_sub(lap.at_ns);
                lap.ghost.push(lap_ns, position - self.start, attitude);
                if lap.saw(&pilot) {
                    self.aim();
                }
            }
            Fact::Gate { lap_ns } => {
                if let Some(lap) = &mut self.lap {
                    lap.splits_ns.push(lap_ns);
                }
            }
            Fact::Lap {
                lap,
                three,
                set,
                whole,
            } => self.finish(&lap, three.as_ref(), &set, whole),
            Fact::Try { mixed: true, .. } => {
                let text = "Radio ou manette changée pendant l'essai : il n'est pas gardé";
                lock(&self.shared.news).push(RecordNews::Note(Note::Device, text.into()));
            }
            Fact::Try { ok, device, .. } => self.keep_try(ok, device),
        }
    }

    fn keep_try(&mut self, ok: bool, device: Device) {
        let (Some(profile), Some(l)) = (&mut self.profile, &self.lesson) else {
            return;
        };
        let (id, rules, device) = (l.id.as_str(), l.rules_blake3(), device_name(device));
        match profile.add_try(id, &rules, device, ok, l.needed, l.last) {
            Ok((tries, notice)) => {
                lock(&self.shared.news).push(RecordNews::Try(tries));
                if let Some(n) = notice {
                    self.note(Note::File, n.to_string());
                }
            }
            // Au clavier.
            Err(ProfileError::Refused(_)) => {}
            Err(e) => self.note(Note::Unsaved, format!("Essai non enregistré : {e}")),
        }
    }

    fn finish(&mut self, lap: &Timed, three: Option<&Timed>, set: &Set, whole: bool) {
        let Some(flown) = self.lap.take() else {
            return;
        };
        let at = |set| self.keys.of(set, lap.flight, lap.device);
        if at(&flown.set) != at(set) {
            self.series.clear();
            return;
        }
        lock(&self.shared.view).saving = Saving::Pending;
        let late = self.retry();
        let ghost = whole.then_some(flown.ghost);
        let mut saving = self.save(Best::Lap, lap, set, &flown.splits_ns, ghost);
        if saving == Saving::Written && !whole {
            let text = "Tour gardé sans son fantôme : disque trop lent";
            lock(&self.shared.news).push(RecordNews::Note(Note::NoGhost, text.into()));
        }
        self.series.push(flown.splits_ns);
        if self.series.len() > 3 {
            self.series.remove(0);
        }
        // Un départ perdu a pu cacher un tour : les passages ne font alors plus le temps annoncé.
        let splits = in_a_row(&self.series);
        if let Some(three) = three {
            if splits.last() == Some(&three.ns) {
                saving = saving.max(self.save(Best::ThreeLaps, three, set, &splits, None));
            } else {
                self.refused(
                    Note::SlowDisk,
                    "Trois tours non gardés : un tour s'est perdu, disque trop lent",
                );
            }
            // Le tour, lui, compte : rien d'autre ne le dirait.
            if slowed(three) && !slowed(lap) {
                self.refused(
                    Note::Slowed,
                    "Trois tours non gardés : simulation ralentie dans l'un d'eux",
                );
            }
        }
        lock(&self.shared.view).saving = saving.max(late);
    }

    fn save(
        &mut self,
        what: Best,
        t: &Timed,
        set: &Set,
        splits_ns: &[u64],
        ghost: Option<Ghost>,
    ) -> Saving {
        let Some(unranked) = reasons(t.unranked) else {
            return Saving::Failed;
        };
        let [throttle_limit, angle_limit] = lock(&self.shared.limits).clone();
        let weather = set.weather.as_ref();
        let record = Record {
            ns: t.ns,
            unix_s: SystemTime::UNIX_EPOCH
                .elapsed()
                .map_or(0, |since| since.as_secs()),
            splits_ns: splits_ns.to_vec(),
            unranked,
            ghost: None,
            labels: Labels {
                weather: weather.map_or("calme".into(), |w| w.setup().scenario.id.clone()),
                throttle_limit,
                angle_limit,
                ..self.labels.clone()
            },
        };
        self.submit(Unsaved {
            conditions: self.keys.of(set, t.flight, t.device),
            what,
            record,
            ghost,
            told: false,
        })
    }

    /// Propose de nouveau ce que le disque a refusé.
    fn retry(&mut self) -> Saving {
        let waiting = std::mem::take(&mut self.waiting);
        let written = waiting.into_iter().map(|u| self.submit(u));
        written.max().unwrap_or_default()
    }

    fn submit(&mut self, mut u: Unsaved) -> Saving {
        let Some(profile) = &mut self.profile else {
            return Saving::Failed;
        };
        let (what, ns, ranked) = (u.what, u.record.ns, u.record.ranked());
        match profile.submit(&u.conditions, what, u.record.clone(), u.ghost.as_ref()) {
            Ok(saved) => {
                for n in saved.notices {
                    self.note(Note::File, n.to_string());
                }
                if !saved.beaten {
                    return Saving::Nothing;
                }
                let news = RecordNews::Beaten { what, ns, ranked };
                lock(&self.shared.news).push(news);
                Saving::Written
            }
            // Ralenti, gelé ou au clavier : le tour dit déjà pourquoi il n'est pas classé.
            Err(ProfileError::Refused(_)) => Saving::Nothing,
            Err(e) => {
                if !u.told {
                    self.note(Note::Unsaved, format!("Record non enregistré : {e}"));
                }
                u.told = true;
                if e.is_passing() {
                    self.keep(u);
                }
                Saving::Failed
            }
        }
    }

    fn keep(&mut self, u: Unsaved) {
        let same = |w: &&mut Unsaved| {
            (&w.conditions, w.what, w.record.ranked()) == (&u.conditions, u.what, u.record.ranked())
        };
        match self.waiting.iter_mut().find(same) {
            Some(known) if known.record.ns <= u.record.ns => {}
            Some(known) => *known = u,
            None => self.waiting.push(u),
        }
    }

    /// Montre les records à battre pour le tour en cours, et leur fantôme.
    fn aim(&mut self) {
        let (Some(profile), Some(lap)) = (&self.profile, &self.lap) else {
            return;
        };
        let c = self.keys.of(&lap.set, lap.flight, lap.device);
        let best = |what| profile.best(&c, what, lap.ranked).cloned().map(Arc::new);
        let (one, three_laps) = (best(Best::Lap), best(Best::ThreeLaps));
        let name = one.as_ref().and_then(|r| r.ghost.clone());
        let read = (name != self.shown).then(|| match &one {
            Some(r) if name.is_some() => profile.ghost(&c, r).map(|g| Some(Arc::new(g))),
            _ => Ok(None),
        });
        self.shown = name;
        let mut why = None;
        let mut view = lock(&self.shared.view);
        view.flown = Some((lap.at_ns, lap.flight, lap.device));
        (view.lap, view.three_laps) = (one, three_laps);
        if let Some(read) = read {
            view.ghost = read.unwrap_or_else(|e| {
                why = Some(e);
                None
            });
        }
        drop(view);
        if let Some(e) = why {
            self.note(Note::NoGhost, format!("Record sans son fantôme : {e}"));
        }
    }

    /// Un temps écarté : dit chaque fois.
    fn refused(&self, note: Note, text: &str) {
        lock(&self.shared.news).push(RecordNews::Note(note, text.into()));
    }

    /// La même note de suite n'est dite qu'une fois.
    fn note(&mut self, note: Note, text: String) {
        if self.said != text {
            self.said.clone_from(&text);
            lock(&self.shared.news).push(RecordNews::Note(note, text));
        }
    }
}

/// Une simulation ralentie ou gelée fausse le temps : le profil le refuse.
fn slowed(t: &Timed) -> bool {
    t.unranked.contains(Reasons::SLOWED) || t.unranked.contains(Reasons::FROZEN)
}

/// Passages de ces tours, comptés depuis le départ du premier.
fn in_a_row(laps: &[Vec<u64>]) -> Vec<u64> {
    let mut all: Vec<u64> = vec![];
    for lap in laps {
        let from = all.last().copied().unwrap_or(0);
        all.extend(lap.iter().map(|ns| from + ns));
    }
    all
}

/// `None` : raison inconnue du profil. Le temps n'est alors pas gardé, plutôt que classé à tort.
fn reasons(r: Reasons) -> Option<Vec<Reason>> {
    const ALL: [(Reasons, Reason); 8] = [
        (Reasons::SLOWED, Reason::Slowed),
        (Reasons::FROZEN, Reason::Frozen),
        (Reasons::DAMAGE, Reason::Damage),
        (Reasons::WEATHER, Reason::Weather),
        (Reasons::WORLD, Reason::World),
        (Reasons::DEVICE, Reason::Device),
        (Reasons::MODE, Reason::Mode),
        (Reasons::PHYSICS, Reason::Physics),
    ];
    let known = ALL.iter().filter(|(bit, _)| r.contains(*bit));
    let left = known.clone().fold(r.0, |left, (bit, _)| left & !bit.0);
    (left == 0).then(|| known.map(|(_, reason)| *reason).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::game::apply;
    use crate::game::tests::{drone, lesson_setup, setup, still_sim};
    use crate::{GameSetup, Phase, SimCommand, TickInput};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    thread_local!(static ALLOCATED: Cell<usize> = const { Cell::new(0) });
    struct Counting;

    // SAFETY: délègue tout à `System` ; le compteur est une simple cellule du thread.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            ALLOCATED.with(|c| c.set(c.get() + 1));
            // SAFETY: mêmes garanties que l'appelant.
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            // SAFETY: mêmes garanties que l'appelant.
            unsafe { System.dealloc(p, l) }
        }
    }
    #[global_allocator]
    static GLOBAL: Counting = Counting;

    /// Dossier d'essai, effacé même si l'essai échoue.
    pub struct Folder(PathBuf);

    impl std::ops::Deref for Folder {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn folder(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("records-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    pub const PILOT: Pilot = Pilot {
        armed: true,
        assisted: false,
        switch_up: true,
        device: Device::Radio,
        blocks: 0,
    };

    /// Pose forcée du pas `k` : un tour monte et redescend, `period_s` par tour.
    pub fn carry(sim: &mut Sim, k: u32, period_s: f64) {
        let phase = std::f64::consts::TAU * f64::from(k) * 1e-3 / period_s;
        let mut s = *sim.state();
        s.position = DVec3::new(phase.cos(), 0.0, 3.0 - 2.0 * (phase + 0.3).cos());
        s.attitude = DQuat::from_rotation_z(phase);
        sim.set_state(s);
    }

    /// Comme la boucle de vol, avec un drone promené de force à travers le cadre.
    struct Loop {
        sim: Sim,
        referee: Referee,
        records: Option<Records>,
        tap: Option<Tap>,
        pilot: Pilot,
        /// Retard à annoncer aux règles, une fois.
        late_ns: u64,
        k: u32,
        /// Temps de jeu et pose de chaque pas.
        path: Vec<(u64, DVec3, DQuat)>,
        laps: Vec<(u64, u64)>,
        /// Fins d'essai, réussi ou non.
        ends: Vec<Outcome>,
        news: Vec<RecordNews>,
    }

    impl Loop {
        fn new(root: &Path, map: u8) -> Self {
            Self::play(root, map, setup())
        }

        fn play(root: &Path, map: u8, setup: GameSetup) -> Self {
            let sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
            let play = setup.play.clone();
            let mut config = sim.config().clone();
            // Loin de l'origine : le fantôme compte depuis le départ.
            config.start.ground = DVec3::new(100.0, -50.0, 2.0);
            let profile = ProfileSetup {
                root: root.into(),
                id: "essai".into(),
                labels: Labels::default(),
            };
            let (records, tap) = Records::spawn(profile, &config, [map; 32], &play).unwrap();
            let referee = Referee::new(Arc::new(setup), &sim, 0).unwrap();
            Self {
                sim,
                referee,
                records: Some(records),
                tap: Some(tap),
                pilot: PILOT,
                late_ns: 0,
                k: 0,
                path: vec![],
                laps: vec![],
                ends: vec![],
                news: vec![],
            }
        }

        fn order(&mut self, c: SimCommand) {
            let mut events = Events::new();
            apply(&mut self.sim, Some(&mut self.referee), c, &mut events);
            self.tap.as_mut().unwrap().tries(&events);
            self.ended(&events);
        }

        fn ended(&mut self, events: &Events) {
            for e in events {
                if let GameEvent::Lesson(LessonEvent::TryEnd { outcome, .. }) = e {
                    self.ends.push(*outcome);
                }
            }
        }

        fn step(&mut self, period_s: f64) {
            self.k += 1;
            carry(&mut self.sim, self.k, period_s);
            let done = self.sim.advance(&TickInput {
                motors: Some([0.0; 4]),
                rc: Some([1000; 16]),
                estimated_tilt: None,
            });
            let mut events = Events::new();
            let late_ns = std::mem::take(&mut self.late_ns);
            self.referee
                .step(&self.sim, &done, &self.pilot, late_ns, &mut events);
            let tap = self.tap.as_mut().unwrap();
            tap.step(&self.sim, &self.referee, &self.pilot, &events);
            self.ended(&events);
            for e in &events {
                match e {
                    GameEvent::LapStart { at_ns } => self.laps.push((*at_ns, 0)),
                    GameEvent::Lap { lap, .. } => self.laps.last_mut().unwrap().1 = lap.ns,
                    _ => {}
                }
            }
            let s = self.sim.state();
            self.path.push((self.referee.ns(), s.position, s.attitude));
        }

        fn fly(&mut self, steps: u32, period_s: f64) -> &mut Self {
            for _ in 0..steps {
                self.step(period_s);
            }
            self
        }

        fn view(&self) -> RecordView {
            self.records.as_ref().unwrap().view()
        }

        /// Attend que le thread ait tout lu.
        fn settle(&mut self, ready: impl Fn(&RecordView) -> bool) -> RecordView {
            let end = Instant::now() + Duration::from_secs(3);
            while !ready(&self.view()) {
                assert!(Instant::now() < end, "{:?}", self.view().saving);
                sleep(Duration::from_millis(2));
            }
            self.view()
        }

        /// Ferme la session et rend ce que le profil a dit.
        fn close(mut self) -> (RecordView, Vec<RecordNews>) {
            drop(self.tap.take());
            let mut r = self.records.take().unwrap();
            r.finish();
            self.news.extend(r.poll());
            (r.view(), self.news)
        }
    }

    fn mode() -> Arc<Mode> {
        match setup().play {
            Play::Mode(m) => m,
            Play::Lesson(_) => unreachable!(),
        }
    }

    fn beaten(news: &[RecordNews]) -> Vec<(Best, u64)> {
        let beaten = |n: &RecordNews| match n {
            RecordNews::Beaten { what, ns, ranked } => {
                assert!(ranked);
                Some((*what, *ns))
            }
            RecordNews::Note(..) | RecordNews::Try(_) => None,
        };
        news.iter().filter_map(beaten).collect()
    }

    fn notes(news: &[RecordNews]) -> Vec<&str> {
        let mut all = vec![];
        for n in news {
            if let RecordNews::Note(_, text) = n {
                all.push(text.as_str());
            }
        }
        all
    }

    /// Quatre essais avec cet appareil ; `spoil` agit pendant le troisième. Rend les fins et ce que
    /// le profil a dit.
    fn four_tries(
        root: &Path,
        device: Device,
        spoil: fn(&mut Loop),
    ) -> (Vec<Outcome>, Vec<RecordNews>) {
        let mut f = Loop::play(root, 1, lesson_setup());
        f.pilot.device = device;
        for k in 0..4 {
            while f.referee.view().lesson.unwrap().step.is_none() {
                assert!(f.k < 30_000, "essai {k} jamais commencé");
                f.fly(1, 5.0);
            }
            if k == 2 {
                spoil(&mut f);
            }
            f.fly(600, 5.0);
            f.pilot.device = device;
            f.order(SimCommand::Reset);
        }
        let ends = f.ends.clone();
        (ends, f.close().1)
    }

    fn kept(news: &[RecordNews]) -> Vec<Vec<bool>> {
        let kept = |n: &RecordNews| match n {
            RecordNews::Try(t) => Some(t.last.clone()),
            _ => None,
        };
        news.iter().filter_map(kept).collect()
    }

    /// La leçon continue, et l'élève lit une fois que sa progression était abîmée.
    #[test]
    fn a_damaged_progress_is_told_in_flight() {
        let root = folder("progression-abimee");
        four_tries(&root, Device::Radio, |_| {});
        let pages = fs::read_dir(root.join("profiles/essai/progress")).unwrap();
        let revs = pages.map(|p| p.unwrap().path().join("rev"));
        for rev in revs.filter_map(|rev| fs::read_dir(rev).ok()).flatten() {
            fs::write(rev.unwrap().path(), "abîmé").unwrap();
        }
        let (_, news) = four_tries(&root, Device::Radio, |_| {});
        let [note] = notes(&news)[..] else {
            panic!("{news:?}")
        };
        assert!(note.contains("repart de zéro"), "{note}");
        assert_eq!(kept(&news).len(), 4);
    }

    #[test]
    fn each_try_is_kept_apart_from_the_records() {
        let root = folder("essais");
        let Play::Lesson(lesson) = lesson_setup().play else {
            panic!("une leçon attendue")
        };
        let read = |device| progress(&root, "essai", &lesson, device).unwrap().0;
        let (ends, news) = four_tries(&root, Device::Radio, |f| f.order(SimCommand::Reset));
        let ok: Vec<_> = ends.iter().map(|o| *o == Outcome::Success).collect();
        // Un retour au départ en plein essai est un essai manqué.
        assert_eq!(ends[2], Outcome::Respawned);
        assert_eq!(ok, [true, true, false, true]);
        // La leçon d'essai ne regarde que le dernier.
        let one: Vec<_> = ok.iter().map(|ok| vec![*ok]).collect();
        assert_eq!((kept(&news), notes(&news).len()), (one, 0));
        let radio = read(Device::Radio);
        assert!(radio.total == 4 && radio.done_unix_s.is_some(), "{radio:?}");
        assert_eq!(read(Device::Gamepad), Tries::default());

        // Changer d'appareil, ou de météo, en plein essai : il ne compte pas.
        let swap: fn(&mut Loop) = |f| {
            f.pilot.device = Device::Radio;
            f.fly(1, 5.0);
        };
        let wind: fn(&mut Loop) = |f| {
            f.order(weather(BREEZE, 5, 1.0));
            f.order(SimCommand::Weather(None));
        };
        // Betaflight relancé, ou muet quand l'élève recommence, même en pause ; calcul impossible.
        let relaunched: fn(&mut Loop) = |f| f.order(SimCommand::Restarted);
        let silent: fn(&mut Loop) = |f| {
            for _ in 0..200 {
                f.sim.advance(&TickInput {
                    motors: None,
                    rc: Some([1000; 16]),
                    estimated_tilt: None,
                });
            }
            assert_eq!(f.sim.phase(), Phase::Frozen);
            f.order(SimCommand::Pause(true));
            f.order(SimCommand::Reset);
        };
        let unstable: fn(&mut Loop) = |f| {
            let mut s = *f.sim.state();
            s.angular_momentum = DVec3::NAN;
            f.sim.set_state(s);
            f.fly(1, 5.0);
        };
        let mut total = 0;
        for (spoil, end, said) in [
            (swap, Outcome::Success, 1),
            (wind, Outcome::Refused, 0),
            (relaunched, Outcome::Betaflight, 0),
            (silent, Outcome::Betaflight, 0),
            (unstable, Outcome::Unstable, 0),
        ] {
            let (ends, news) = four_tries(&root, Device::Gamepad, spoil);
            assert_eq!((ends[2], notes(&news).len()), (end, said));
            // Seul l'essai gâché manque.
            total += ends.len() - 1;
            assert_eq!(kept(&news).len(), ends.len() - 1, "{ends:?}");
        }
        assert_eq!(read(Device::Radio), radio);
        assert_eq!(read(Device::Gamepad).total as usize, total);
        // Au clavier, rien.
        let (ends, news) = four_tries(&root, Device::Other, |_| {});
        assert!(!ends.is_empty() && news.is_empty(), "{news:?}");
        // Aucun record : le dossier n'a que le journal de ses écritures.
        let records = fs::read_dir(root.join("profiles/essai/records")).unwrap();
        assert_eq!(
            records
                .filter(|e| e.as_ref().unwrap().path().is_dir())
                .count(),
            0
        );
    }

    #[test]
    fn the_ghost_follows_the_first_lap_from_the_line() {
        let root = folder("fantome");
        let mut f = Loop::new(&root, 1);
        // Premier tour, puis début du second, plus lent.
        f.fly(2_500, 2.0);
        let view = f.settle(|v| v.ghost.is_some());
        assert_eq!(view.saving, Saving::Written);
        let (start_ns, lap_ns) = f.laps[0];
        assert_eq!(view.lap.unwrap().ns, lap_ns);
        assert!(start_ns > 100_000_000, "la ligne se passe au départ du vol");
        let second = f.laps[1].0;
        let records = f.records.as_ref().unwrap();
        let mut seen = 0;
        for (ns, position, attitude) in &f.path {
            if !(start_ns..start_ns + lap_ns).contains(ns) {
                continue;
            }
            let now = PoseSample {
                game_ns: second + ns - start_ns,
                ..PoseSample::default()
            };
            let (at, turned) = records.ghost(&now, second).unwrap();
            let gap = at.distance(*position);
            assert!(gap < 0.01, "{gap} m à {ns} ns");
            assert!(turned.angle_between(*attitude).to_degrees() < 0.5);
            seen += 1;
        }
        assert!(seen > 1_500, "{seen}");
    }

    #[test]
    fn records_are_read_back_to_the_nanosecond_and_per_map() {
        let root = folder("relecture");
        let mut f = Loop::new(&root, 1);
        f.records
            .as_ref()
            .unwrap()
            .limits()
            .set([Some("80".into()), None]);
        f.fly(7_500, 2.0);
        let laps = f.laps.clone();
        let (view, news) = f.close();
        assert_eq!(notes(&news), [""; 0]);
        let best = laps[..3].iter().map(|l| l.1).min().unwrap();
        let three: u64 = laps[..3].iter().map(|l| l.1).sum();
        let told = beaten(&news);
        assert!(told.contains(&(Best::Lap, best)), "{told:?}");
        assert!(told.contains(&(Best::ThreeLaps, three)), "{told:?}");
        assert_eq!(view.saving, Saving::Written);

        // Autre session : les records sont montrés dès la ligne du premier tour.
        let mut again = Loop::new(&root, 1);
        again.fly(1_000, 2.0);
        let view = again.settle(|v| v.ghost.is_some());
        let (lap, three_laps) = (view.lap.unwrap(), view.three_laps.unwrap());
        assert_eq!((lap.ns, three_laps.ns), (best, three));
        assert_eq!(lap.labels.throttle_limit.as_deref(), Some("80"));
        assert_eq!(lap.labels.weather, "calme");
        assert_eq!((lap.splits_ns.len(), lap.splits_ns[1]), (2, best));
        assert_eq!(three_laps.splits_ns.len(), 6);
        // Mode Angle pendant le tour : plus le même record à battre.
        again.pilot.assisted = true;
        again.fly(20, 2.0);
        again.settle(|v| v.lap.is_none() && v.ghost.is_none());

        // Autre version de la carte : aucun record, aucun fantôme.
        let mut other = Loop::new(&root, 2);
        other.fly(1_000, 2.0);
        let (view, news) = other.close();
        assert!(view.lap.is_none() && view.ghost.is_none() && news.is_empty());
    }

    #[test]
    fn a_cut_ghost_is_said_once_and_the_flight_goes_on() {
        let root = folder("coupe");
        let mut f = Loop::new(&root, 1);
        f.fly(2_500, 2.0);
        f.close();
        let ghosts = root.join("profiles/essai/ghosts");
        let file = fs::read_dir(&ghosts)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();

        let mut f = Loop::new(&root, 1);
        // Deux tours plus lents que le record, puis un plus rapide.
        f.fly(6_500, 3.0);
        let view = f.settle(|v| v.lap.is_some());
        assert!(view.ghost.is_none());
        f.fly(3_000, 1.0);
        let (view, news) = f.close();
        assert_eq!(
            notes(&news),
            ["Record sans son fantôme : fantôme : fichier abîmé"]
        );
        assert!(view.ghost.is_some(), "le nouveau record a son fantôme");
    }

    /// Meilleurs tours annoncés, classés ou non.
    fn best_laps(news: &[RecordNews]) -> usize {
        let lap = |n: &&RecordNews| {
            matches!(
                n,
                RecordNews::Beaten {
                    what: Best::Lap,
                    ..
                }
            )
        };
        news.iter().filter(lap).count()
    }

    const BREEZE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml");

    /// La brise, déviée par un mur loin du parcours : seule la clé du record en dépend.
    fn walled() -> SimCommand {
        let SimCommand::Weather(Some(open)) = weather(BREEZE, 5, 1.0) else {
            unreachable!()
        };
        let scene = dscol::Scene {
            materials: vec![dscol::Material {
                id: 2,
                restitution: 0.3,
                friction: 0.5,
            }],
            meshes: vec![dscol::Mesh {
                vertices: vec![[500.0, 0.0, 0.0], [500.0, 16.0, 0.0], [500.0, 0.0, 9.0]],
                triangles: vec![[0, 1, 2]],
                triangle_materials: vec![0],
            }],
            instances: vec![dscol::Instance {
                mesh: 0,
                object_id: 1,
                position: [0.0; 3],
                rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: 1.0,
            }],
            ..Default::default()
        };
        // Même abri que le vol d'avant ; à 1, la brise ignorerait la carte.
        let mut setup = open.setup().clone();
        setup.shelter = 0.5;
        let map = weather::WindMap::new(&scene, &setup.scenario, 0.0, weather::CELL_M);
        let map = map.unwrap().expect("un mur");
        let made = Weather::new(setup).unwrap().with_map(Arc::new(map));
        SimCommand::Weather(Some(Arc::new(made)))
    }

    fn weather(text: &str, seed: u64, shelter: f64) -> SimCommand {
        let made = Weather::new(weather::Setup {
            scenario: Scenario::from_toml(text).unwrap(),
            seed,
            shelter,
            ground_z_m: 0.0,
        });
        SimCommand::Weather(Some(Arc::new(made.unwrap())))
    }

    /// Chaque vol est plus lent que le précédent : il ne bat un record que s'il a le sien. Lu
    /// ensuite sans session, avec les mêmes choix, c'est bien ce record.
    #[test]
    fn each_weather_and_damage_level_has_its_own_record() {
        let calm = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");
        let root = folder("cle");
        let breeze = || weather(BREEZE, 5, 1.0);
        // Les dégâts dans la brise : sans eux, le temps n'est déjà pas classé.
        let flights = [
            (vec![], 1),
            (vec![weather(calm, 5, 1.0)], 0),
            (vec![breeze()], 1),
            (vec![weather(BREEZE, 6, 1.0)], 1),
            (vec![weather(BREEZE, 5, 0.5)], 1),
            (vec![walled()], 1),
            (vec![breeze(), SimCommand::Damage(Level::Simplified)], 1),
            (vec![breeze(), SimCommand::Damage(Level::Realistic)], 1),
            (vec![breeze()], 0),
        ];
        let mut times = vec![];
        for (k, (orders, beaten)) in (0u32..).zip(flights) {
            let mut f = Loop::new(&root, 1);
            for c in orders {
                f.order(c);
            }
            f.order(SimCommand::Reset);
            let period_s = 2.0 + 0.1 * f64::from(k);
            f.fly((1_250.0 * period_s) as u32, period_s);
            assert_eq!(f.laps.iter().filter(|l| l.1 > 0).count(), 1, "vol {k}");
            times.push(f.laps[0].1);
            let felt = f.sim.weather();
            let choice = Choice {
                map: [1; 32],
                mode: &mode(),
                params: &f.sim.params().clone(),
                env: f.sim.environment().0.clone(),
                // Comme les menus : la même météo, sans calculer le vent de la carte.
                weather: felt.map(|w| Arc::new(Weather::new(w.setup().clone()).unwrap())),
                obstacles: felt.is_some_and(|w| w.has_map()),
                damage: f.sim.damage().level(),
            };
            let (_, news) = f.close();
            assert_eq!(
                (best_laps(&news), notes(&news).len()),
                (beaten, 0),
                "vol {k}"
            );
            let (found, said) = best_times(&root, "essai", choice).unwrap();
            let read = found
                .iter()
                .map(|b| (b.flight, b.device, b.ranked, b.lap.as_ref().unwrap().ns));
            let holder = [0, 0, 2, 3, 4, 5, 6, 7, 2][k as usize];
            let expected = (Flight::Acro, Device::Radio, k < 2, times[holder]);
            assert_eq!(
                (read.collect::<Vec<_>>(), said),
                (vec![expected], vec![]),
                "vol {k}"
            );
        }
    }

    /// Un tour sur Titan, puis un tour plus rapide sur Terre : chacun garde son record, classé.
    #[test]
    fn records_of_two_worlds_never_meet() {
        const TITAN: &str =
            include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml");
        let root = folder("mondes");
        let planet = weather::Planet::from_toml(TITAN).unwrap();
        let params = Loop::new(&root, 1).sim.params().clone();
        let titan = crate::environment(Some(&planet), &params).unwrap();
        let go = |env: &Environment| {
            let mut f = Loop::new(&root, 1);
            let there = SimCommand::Environment(Box::new((env.clone(), DVec3::ZERO)));
            f.order(there);
            f.order(SimCommand::Reset);
            f
        };
        let mut times = vec![];
        for (env, period_s) in [(titan, 2.2), (Environment::default(), 2.0)] {
            let mut f = go(&env);
            f.fly((1_250.0 * period_s) as u32, period_s);
            times.push((env, f.laps[0].1));
            f.close();
        }
        assert!(times[1].1 < times[0].1);
        for (env, ns) in times {
            // En vol aussi : le temps à battre et le fantôme sont ceux de ce monde.
            let mut again = go(&env);
            again.fly(1_000, 2.0);
            let view = again.settle(|v| v.lap.is_some() && v.ghost.is_some());
            assert_eq!(view.lap.unwrap().ns, ns);
            assert!(view.ghost.unwrap().at(ns - 20_000_000).is_some());
            // Le nom d'avant les mondes : les anciens records restent ceux de la Terre.
            let set = Set {
                weather: None,
                world: world_key(&env, DVec3::ZERO),
                damage: Level::Off,
            };
            let keys = Keys::new(&[1; 32], String::new(), &params);
            let name = keys.of(&set, Flight::Acro, Device::Radio).world;
            let earth = env == Environment::default();
            assert_eq!(name == "etherfpv.base/terre", earth);
            let choice = Choice {
                map: [1; 32],
                mode: &mode(),
                params: &params,
                env,
                weather: None,
                obstacles: false,
                damage: Level::Off,
            };
            let (found, said) = best_times(&root, "essai", choice).unwrap();
            assert_eq!((found.len(), said.len()), (1, 0));
            assert!(found[0].ranked);
            assert_eq!(found[0].lap.as_ref().unwrap().ns, ns);
        }
    }

    /// Ces empreintes sont sur le disque des joueurs : une autre cache leurs records de ce monde.
    #[test]
    fn the_key_of_each_world_is_frozen() {
        let params = DroneParams::from_toml(&drone()).unwrap();
        for (text, frozen) in [
            (
                include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml"),
                "5987bfbe170dd5b5",
            ),
            (
                include_str!("../../../../extensions/etherfpv.base/data/worlds/lune.toml"),
                "986486ac98c4922a",
            ),
            (
                include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml"),
                "25f6e811dbfcd8ee",
            ),
        ] {
            let planet = weather::Planet::from_toml(text).unwrap();
            let env = crate::environment(Some(&planet), &params).unwrap();
            let key = world_key(&env, DVec3::ZERO).unwrap().to_hex();
            assert_eq!(&key[..16], frozen);
        }
    }

    #[test]
    fn only_a_major_physics_version_sets_records_apart() {
        // Écrit tel quel dans les records déjà gardés.
        assert_eq!(comparable("2.0.0"), "2.0.0");
        assert_ne!(comparable("2.0.0"), comparable("1.1.0"));
        assert_eq!(comparable("2.1.3"), comparable("2.0.0"));
    }

    /// Dans la brise aucun temps n'est classé : le record à battre s'affiche quand même.
    #[test]
    fn an_unranked_lap_has_its_record_to_beat() {
        let root = folder("non-classe");
        let windy = || {
            let mut f = Loop::new(&root, 1);
            f.order(weather(BREEZE, 5, 1.0));
            f
        };
        let mut f = windy();
        f.fly(2_500, 2.0);
        let best = f.laps[0].1;
        f.close();
        let mut f = windy();
        f.fly(1_000, 2.0);
        assert_eq!(f.settle(|v| v.lap.is_some()).lap.unwrap().ns, best);
    }

    /// Radio, puis manette dans le même tour : ni le record de l'une, ni celui de l'autre.
    #[test]
    fn a_controller_changed_mid_lap_leaves_the_radio_record_alone() {
        let root = folder("manette");
        let mut f = Loop::new(&root, 1);
        f.fly(2_500, 2.0);
        f.settle(|v| v.lap.is_some() && v.ghost.is_some());
        f.pilot.device = Device::Gamepad;
        f.fly(20, 2.0);
        f.settle(|v| v.lap.is_none() && v.ghost.is_none());
    }

    /// Le thread du profil est bloqué par le disque : la file se remplit.
    #[test]
    fn full_queue_drops_only_the_ghost() {
        let root = folder("file-pleine");
        let mut f = Loop::new(&root, 1);
        let (to, from) = rtrb::RingBuffer::new(QUEUE);
        let real = std::mem::replace(&mut f.tap.as_mut().unwrap().to, to);
        // Un tour de 100 s : 10 000 poses.
        f.path.reserve(130_000);
        f.laps.reserve(10);
        f.fly(1_000, 100.0);
        let before = ALLOCATED.with(Cell::get);
        f.fly(122_000, 100.0);
        assert_eq!(ALLOCATED.with(Cell::get), before, "la boucle alloue");
        assert!(!f.tap.as_ref().unwrap().whole);
        // Le disque répond de nouveau.
        relay(from, real, &mut f);
        let lap_ns = f.laps[0].1;
        let (_, news) = f.close();
        assert_eq!(
            notes(&news),
            ["Tour gardé sans son fantôme : disque trop lent"]
        );
        assert_eq!(beaten(&news), [(Best::Lap, lap_ns)]);
        assert!(!root.join("profiles/essai/ghosts").exists());
    }

    /// Rend au thread les faits retenus.
    fn relay(mut from: rtrb::Consumer<Fact>, real: rtrb::Producer<Fact>, f: &mut Loop) {
        let tap = f.tap.as_mut().unwrap();
        tap.to = real;
        while let Ok(fact) = from.pop() {
            let mut fact = Some(fact);
            while let Some(waiting) = fact.take() {
                if let Err(rtrb::PushError::Full(back)) = tap.to.push(waiting) {
                    fact = Some(back);
                    sleep(Duration::from_millis(1));
                }
            }
        }
    }

    /// File pleine jusqu'aux événements : le tour est perdu, le suivant est juste.
    #[test]
    fn a_lost_event_never_makes_a_false_record() {
        let root = folder("fait-perdu");
        let mut f = Loop::new(&root, 1);
        f.fly(2_300, 2.0);
        // Une file sans place : le passage, l'arrivée et le départ suivant se perdent.
        let (to, from) = rtrb::RingBuffer::new(0);
        let real = std::mem::replace(&mut f.tap.as_mut().unwrap().to, to);
        f.fly(2_000, 2.0);
        relay(from, real, &mut f);
        f.fly(4_000, 2.0);
        let laps = f.laps.clone();
        let (_, news) = f.close();
        let lost = [
            "Tour non gardé : disque trop lent",
            "Trois tours non gardés : un tour s'est perdu, disque trop lent",
        ];
        assert_eq!(notes(&news), lost);
        let told = beaten(&news);
        assert!(!told.is_empty());
        for (what, ns) in told {
            assert_eq!(what, Best::Lap);
            assert!(laps.iter().any(|l| l.1 == ns), "{ns}");
        }
    }

    /// Machine chargée pendant le premier tour : la série est refusée, et le joueur le sait.
    #[test]
    fn three_laps_refused_for_a_slowed_one_are_told() {
        let root = folder("ralenti");
        let mut f = Loop::new(&root, 1);
        f.fly(1_300, 2.0);
        f.late_ns = 21_000_000;
        f.fly(5_300, 2.0);
        assert_eq!(f.laps.iter().filter(|l| l.1 > 0).count(), 3);
        let (view, news) = f.close();
        assert_eq!(view.saving, Saving::Written, "le dernier tour compte");
        assert!(beaten(&news).iter().all(|b| b.0 == Best::Lap));
        let told = ["Trois tours non gardés : simulation ralentie dans l'un d'eux"];
        assert_eq!(notes(&news), told);
    }

    /// Un seul passage perdu : ce tour n'est pas gardé avec un temps de passage en moins.
    #[test]
    fn a_lap_with_a_lost_gate_is_not_kept() {
        let root = folder("passage-perdu");
        let mut f = Loop::new(&root, 1);
        f.fly(1_300, 2.0);
        let (to, from) = rtrb::RingBuffer::new(0);
        let real = std::mem::replace(&mut f.tap.as_mut().unwrap().to, to);
        f.fly(200, 2.0);
        relay(from, real, &mut f);
        f.fly(3_200, 2.0);
        let view = f.settle(|v| v.lap.is_some());
        assert_eq!(view.lap.unwrap().splits_ns.len(), 2);
        assert_eq!(beaten(&f.close().1).len(), 1);
    }

    #[test]
    fn conditions_changed_mid_lap_are_not_saved() {
        let root = folder("conditions");
        let mut f = Loop::new(&root, 1);
        f.fly(3_000, 2.0);
        // Changé sans prévenir les règles, qui annuleraient déjà ce tour et la série.
        let wind = SimCommand::Environment(Box::new((Environment::default(), DVec3::X)));
        f.sim.apply(wind);
        assert_eq!(f.sim.environment().1, DVec3::X);
        f.fly(1_800, 2.0);
        // Le deuxième tour, à cheval, n'est pas gardé ; les deux suivants sont dans le vent.
        assert_eq!(f.laps.len(), 3);
        f.settle(|v| v.saving == Saving::Written);
        assert_eq!(beaten(&f.records.as_ref().unwrap().poll()).len(), 1);
        f.fly(4_000, 2.0);
        assert_eq!(f.laps.len(), 5);
        let (_, news) = f.close();
        let told = beaten(&news);
        assert!(told.iter().all(|(what, _)| *what == Best::Lap), "{told:?}");
    }

    #[test]
    fn profile_unavailable() {
        let root = folder("interdit");
        fs::set_permissions(&*root, fs::Permissions::from_mode(0o555)).unwrap();
        let mut f = Loop::new(&root, 1);
        f.fly(6_500, 2.0);
        assert!(f.laps.len() > 2, "le vol s'est arrêté");
        let (view, news) = f.close();
        assert_eq!(view.saving, Saving::Failed);
        assert_eq!(notes(&news).len(), 1, "{news:?}");
        assert!(beaten(&news).is_empty());

        // Interdit après l'ouverture : un message aussi, et le record n'est pas annoncé.
        fs::set_permissions(&*root, fs::Permissions::from_mode(0o755)).unwrap();
        let mut f = Loop::new(&root, 1);
        let records = root.join("profiles/essai/records");
        let end = Instant::now() + Duration::from_secs(3);
        while !records.exists() && Instant::now() < end {
            sleep(Duration::from_millis(2));
        }
        fs::set_permissions(&records, fs::Permissions::from_mode(0o555)).unwrap();
        f.fly(4_500, 2.0);
        let (view, news) = f.close();
        fs::set_permissions(&records, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(view.saving, Saving::Failed);
        assert_eq!(notes(&news).len(), 1, "{news:?}");
        assert!(beaten(&news).is_empty());
    }

    /// Disque plein ou occupé pendant un tour : le record est proposé de nouveau, avec son fantôme.
    #[test]
    fn a_record_refused_by_the_disk_is_written_later() {
        let root = folder("reessai");
        let mut f = Loop::new(&root, 1);
        let records = root.join("profiles/essai/records");
        let end = Instant::now() + Duration::from_secs(3);
        while !records.exists() && Instant::now() < end {
            sleep(Duration::from_millis(2));
        }
        fs::set_permissions(&records, fs::Permissions::from_mode(0o555)).unwrap();
        f.fly(2_500, 2.0);
        f.settle(|v| v.saving == Saving::Failed);
        fs::set_permissions(&records, fs::Permissions::from_mode(0o755)).unwrap();
        let ns = f.laps[0].1;
        let (view, news) = f.close();
        assert_eq!(beaten(&news), [(Best::Lap, ns)]);
        assert_eq!((view.saving, notes(&news).len()), (Saving::Written, 1));

        let mut again = Loop::new(&root, 1);
        again.fly(1_000, 2.0);
        let view = again.settle(|v| v.ghost.is_some());
        assert_eq!(view.lap.unwrap().ns, ns);
    }

    /// Une raison ajoutée aux règles sans l'être au profil ne donne jamais un temps classé.
    #[test]
    fn every_reason_is_known_to_the_profile() {
        assert_eq!(reasons(Reasons::default()), Some(vec![]));
        let count = Reasons(u32::MAX).texts().count();
        for bit in 0..count {
            let one = reasons(Reasons(1 << bit));
            assert!(one.is_some_and(|r| r.len() == 1), "raison {bit}");
        }
        assert_eq!(reasons(Reasons(1 << count)), None);
        assert_eq!(reasons(Reasons(1 << count | 1)), None);
    }
}
