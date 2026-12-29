//! Journal de vol : les entrées de chaque pas, rejouables à l'identique.
//!
//! Fichier : 8 octets de signature, puis des blocs `nature (u32), longueur (u32), contenu,
//! contrôle (8 octets de blake3)`, petit-boutistes. Un bloc de nature inconnue est ignoré. Un
//! fichier coupé ou abîmé se lit jusqu'au dernier bloc sain, soit une seconde de perte au plus.
use crate::game::{self, GameSetup, Play, Referee};
use crate::sim::{
    CHECKPOINT_WORDS, Checkpoint, MAX_LASER, Pose, Sim, SimCommand, SimConfig, WeatherTime,
};
use crate::{TickInput, TickOutput};
use drone_core::{Environment, MachCurve, World};
use drone_course::Course;
use drone_damage::Level;
use drone_params::{DroneParams, Table};
use drone_rules::{
    ChaseSetup, Device, Events, GameEvent, GameView, Lesson, LessonEvent, Mode, Pilot, Tick, Zone,
};
use dscol::Scene;
use glam::DVec3;
use serde_json::{Value, json};
use std::fmt;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::{JoinHandle, sleep};
use std::time::Duration;
use weather::{CELL_M, Scenario, Setup, Weather, WindMap};

/// Version 2 : dégâts du drone. Le point de reprise y avait d'abord 256 mots.
const MAGIC: &[u8; 8] = b"DSVOL\0\0\x02";
/// Version du jeu, écrite dans l'en-tête.
const VERSION: &str = env!("CARGO_PKG_VERSION");
const HEADER: u32 = 1;
const TICKS: u32 = 2;
const CHECKPOINT: u32 = 3;
/// Point de reprise d'avant la météo : les mots suivants valaient tous zéro.
const OLD_CHECKPOINT_WORDS: usize = 256;

/// Un point de reprise, qui sert aussi de contrôle, par seconde.
const CHECKPOINT_EVERY: u32 = 1000;
/// Huit secondes d'avance si le disque est occupé.
const RING: usize = 8192;
/// Plus de mille ans de vol.
const MAX_STEPS: u64 = 1 << 45;

/// Pas : indicateurs combinés. Les voies ne sont écrites que si elles changent.
const HAS_MOTORS: u8 = 1;
const NEW_RC: u8 = 2;
const NO_RC: u8 = 4;
const HAS_TILT: u8 = 8;
/// Demandes, à la place d'un pas.
const PAUSE: u8 = 16;
const RESUME: u8 = 17;
const RESET: u8 = 18;
const RESTARTED: u8 = 19;
const ENVIRONMENT: u8 = 20;
/// Milieu en cours au début du journal, imposé même drone armé.
const FIRST_ENVIRONMENT: u8 = 21;
const DAMAGE: u8 = 22;
const REPAIR: u8 = 23;
const WEAR_BLADE: u8 = 24;
/// Demande, ou météo en cours au début du journal.
const WEATHER: u8 = 25;
/// Mode de jeu, au début du journal.
const GAME: u8 = 26;
/// État du pilote, écrit seulement s'il change.
const PILOT: u8 = 27;
/// Retard abandonné avant ce pas, en ns.
const LATE: u8 = 28;
/// Réapparition ailleurs qu'au départ : place, puis cap.
const RESET_TO: u8 = 29;
/// Touches laser d'une hélice.
const LASER: u8 = 30;
/// Remise à l'endroit sur place.
const UPRIGHT: u8 = 31;
/// Geste du pilote sur le terrain, suivi d'un octet : 0, réparer sur place (hélices et batterie ;
/// 23 reste la remise à neuf) ; 1, retourner le drone à la main.
const FIELD: u8 = 33;
/// Panne imposée d'une autre pièce qu'une pale. 30 et 32 sont réservés (laser, véhicules).
const WEAR_PART: u8 = 34;

/// Ce qui ne change pas pendant le vol.
#[derive(Clone, Debug)]
pub struct Header(Vec<u8>);

impl Header {
    pub fn new(c: &SimConfig, world_id: [u8; 32]) -> Self {
        let v = json!({
            "version": VERSION,
            "params": c.params.to_toml(),
            "start": { "ground": c.start.ground.to_array(), "yaw": c.start.yaw },
            // Texte : un nombre JSON perdrait des chiffres au-delà de 2^53.
            "seed": c.seed.to_string(),
            "world": world_id,
            "damage": c.damage as u64,
            "physics": drone_core::PHYSICS_VERSION,
            "weather_restarts": true,
            "solid_person": true,
        });
        Self(v.to_string().into_bytes())
    }

    /// Version qui a écrit cet en-tête, si ce n'est pas celle-ci.
    fn other_version(bytes: &[u8]) -> Option<String> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let version = v["version"].as_str()?;
        (version != VERSION).then(|| version.into())
    }

    /// Faux pour un vol écrit quand le retour au départ gardait le temps de la météo.
    fn weather_restarts(bytes: &[u8]) -> bool {
        Self::has(bytes, "weather_restarts")
    }

    /// Faux pour un vol écrit quand le drone traversait la personne d'une leçon.
    fn solid_person(bytes: &[u8]) -> bool {
        Self::has(bytes, "solid_person")
    }

    fn has(bytes: &[u8], rule: &str) -> bool {
        let v: Option<Value> = serde_json::from_slice(bytes).ok();
        v.is_some_and(|v| v[rule] == true)
    }

    fn read(bytes: &[u8], world: World) -> Option<(SimConfig, [u8; 32])> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let id: Vec<u8> = serde_json::from_value(v["world"].clone()).ok()?;
        let config = SimConfig {
            params: DroneParams::from_recorded(v["params"].as_str()?).ok()?,
            world,
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: vec3(&v["start"]["ground"])?,
                yaw: v["start"]["yaw"].as_f64()?,
            },
            seed: v["seed"].as_str()?.parse().ok()?,
            damage: Level::from_index(v["damage"].as_u64()?)?,
        };
        Some((config, id.try_into().ok()?))
    }
}

fn vec3(v: &Value) -> Option<DVec3> {
    let a: [f64; 3] = serde_json::from_value(v.clone()).ok()?;
    Some(DVec3::from_array(a))
}

fn environment_json(env: &Environment, wind: DVec3) -> Vec<u8> {
    let table = |t: &Table| json!([t.x(), t.y()]);
    let mach = env.mach_curve.as_ref();
    let v = json!({
        "gravity": env.gravity,
        "rho": env.rho,
        "sound_speed": env.sound_speed,
        "battery_r_factor": env.battery_r_factor,
        "thin_air_factor": env.thin_air_factor,
        "mach_curve": mach.map(|m| json!([table(&m.thrust), table(&m.torque)])),
        "wind": wind.to_array(),
    });
    v.to_string().into_bytes()
}

fn read_environment(bytes: &[u8]) -> Option<(Environment, DVec3)> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let table = |v: &Value| {
        let [x, y]: [Vec<f64>; 2] = serde_json::from_value(v.clone()).ok()?;
        Table::new(&x, &y)
    };
    let mach_curve = match &v["mach_curve"] {
        Value::Null => None,
        m => Some(MachCurve {
            thrust: table(&m[0])?,
            torque: table(&m[1])?,
        }),
    };
    let env = Environment {
        gravity: v["gravity"].as_f64()?,
        rho: v["rho"].as_f64()?,
        sound_speed: v["sound_speed"].as_f64()?,
        battery_r_factor: v["battery_r_factor"].as_f64()?,
        thin_air_factor: v["thin_air_factor"].as_f64()?,
        mach_curve,
    };
    Some((env, vec3(&v["wind"])?))
}

fn weather_json(w: Option<&Weather>) -> Vec<u8> {
    let v = w.map(|w| {
        let s = w.setup();
        let mut v = json!({
            "seed": s.seed.to_string(),
            "shelter": s.shelter,
            "ground_z_m": s.ground_z_m,
            "scenario": s.scenario.to_toml(),
        });
        if w.has_map() {
            // Le décor est déjà désigné par l'en-tête : le rejeu refait le champ.
            v["obstacles"] = true.into();
        }
        v
    });
    Value::from(v).to_string().into_bytes()
}

/// Météo, et si son vent suit les obstacles de la carte.
fn read_weather(bytes: &[u8]) -> Option<Option<(Weather, bool)>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if v.is_null() {
        return Some(None);
    }
    let obstacles = match &v["obstacles"] {
        Value::Null => false,
        known => known.as_bool()?,
    };
    let setup = Setup {
        scenario: Scenario::from_toml(v["scenario"].as_str()?).ok()?,
        seed: v["seed"].as_str()?.parse().ok()?,
        shelter: v["shelter"].as_f64()?,
        ground_z_m: v["ground_z_m"].as_f64()?,
    };
    Some(Some((Weather::new(setup).ok()?, obstacles)))
}

fn game_json(g: &GameStart) -> Vec<u8> {
    let course = g.setup.course.to_json();
    let (kind, rules) = match &g.setup.play {
        Play::Mode(m) => ("mode", m.to_toml()),
        Play::Lesson(l) => ("lesson", l.to_toml()),
    };
    let v = json!({
        kind: rules,
        // Contrôlé à son chargement : toujours écrit.
        "course": course.unwrap_or_default(),
        "zone": g.setup.zone,
        "chase": g.setup.chase.as_deref(),
        "ns": g.ns,
        "fresh": g.fresh,
    });
    v.to_string().into_bytes()
}

fn read_game(bytes: &[u8]) -> Option<GameStart> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let play = match v["lesson"].as_str() {
        Some(text) => Play::Lesson(Arc::new(Lesson::from_toml(text, "").ok()?)),
        None => Play::Mode(Arc::new(Mode::from_toml(v["mode"].as_str()?, "").ok()?)),
    };
    let zone: Option<Zone> = serde_json::from_value(v["zone"].clone()).ok()?;
    // Absente d'un ancien journal : rien.
    let chase: Option<ChaseSetup> = serde_json::from_value(v["chase"].clone()).ok()?;
    Some(GameStart {
        setup: Arc::new(GameSetup {
            play,
            course: Arc::new(Course::from_json(v["course"].as_str()?).ok()?),
            zone,
            chase: chase.map(Arc::new),
        }),
        ns: v["ns"].as_u64().filter(|ns| *ns < MAX_STEPS)?,
        fresh: v["fresh"].as_bool()?,
    })
}

/// Le jeu tel qu'il est au premier pas du journal.
struct GameStart {
    setup: Arc<GameSetup>,
    ns: u64,
    /// Voir `drone_rules::Game::is_fresh` : tout sera rejoué.
    fresh: bool,
}

/// Ce que les règles lisent en plus pendant un pas.
pub(crate) struct GameInput<'a> {
    pub referee: &'a Referee,
    pub pilot: Pilot,
    pub late_ns: u64,
}

enum Record {
    Tick(TickInput),
    Game(GameStart),
    Pilot(Pilot),
    Late(u64),
    Command(SimCommand),
    FirstEnvironment(Box<(Environment, DVec3)>),
    FirstWeather(Arc<Weather>),
    /// Le contenu attend dans la seconde file.
    Checkpoint,
}

/// Côté boucle : ne fait que déposer dans une file, sans attendre ni allouer.
pub struct Recorder {
    records: rtrb::Producer<Record>,
    checkpoints: rtrb::Producer<Checkpoint>,
    ticks: u32,
    /// Dernier état du pilote écrit.
    pilot: Option<Pilot>,
    /// File pleine : un journal troué ne se rejoue pas, il s'arrête donc là.
    overflow: Arc<AtomicBool>,
}

/// Côté disque. Le fichier se ferme quand le [`Recorder`] est libéré.
pub struct Writer(JoinHandle<io::Result<()>>);

impl Writer {
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }

    /// Attend que tout soit écrit.
    pub fn finish(self) -> io::Result<()> {
        self.0
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("Écriture du journal interrompue")))
    }
}

impl Recorder {
    /// Refuse d'écraser un fichier existant.
    pub fn create(path: &Path, header: &Header) -> io::Result<(Self, Writer)> {
        let mut file = BufWriter::new(File::create_new(path)?);
        file.write_all(MAGIC)?;
        write_block(&mut file, HEADER, &header.0)?;
        file.flush()?;
        Self::spawn(file)
    }

    fn spawn(file: BufWriter<File>) -> io::Result<(Self, Writer)> {
        let (records, from_loop) = rtrb::RingBuffer::new(RING);
        let (checkpoints, points) = rtrb::RingBuffer::new(RING / 1000 + 2);
        let overflow = Arc::new(AtomicBool::new(false));
        let too_slow = overflow.clone();
        let thread = std::thread::Builder::new()
            .name("drone-journal".into())
            .spawn(move || {
                write_all(file, from_loop, points)?;
                if too_slow.load(Relaxed) {
                    return Err(io::Error::other("le disque est trop lent"));
                }
                Ok(())
            })?;
        let recorder = Self {
            records,
            checkpoints,
            ticks: 0,
            pilot: None,
            overflow,
        };
        Ok((recorder, Writer(thread)))
    }

    /// `false` : le journal s'est arrêté ; [`Writer::finish`] dit pourquoi.
    pub fn is_healthy(&self) -> bool {
        !self.overflow.load(Relaxed) && !self.records.is_abandoned()
    }

    /// Un essai va plus vite que le temps réel : laisse le disque suivre.
    #[cfg(test)]
    pub(crate) fn wait_for_disk(&self) {
        while self.records.slots() < RING / 2 && self.is_healthy() {
            sleep(Duration::from_millis(1));
        }
    }

    fn overflow(&self) {
        self.overflow.store(true, Relaxed);
    }

    /// À appeler avant [`Sim::apply`].
    pub fn command(&mut self, c: &SimCommand) {
        // Avant le premier pas, le point de reprise contiendra déjà son effet.
        if self.ticks > 0 {
            self.push(Record::Command(c.clone()));
        }
    }

    /// À appeler avant [`Sim::advance`], avec la même entrée.
    pub fn tick(&mut self, sim: &mut Sim, input: &TickInput) {
        self.tick_in_game(sim, input, None);
    }

    pub(crate) fn tick_in_game(
        &mut self,
        sim: &mut Sim,
        input: &TickInput,
        game: Option<GameInput>,
    ) {
        if self.ticks == 0 {
            let (env, wind) = sim.environment();
            let first = Box::new((env.clone(), wind));
            self.push(Record::FirstEnvironment(first));
            if let Some(w) = sim.weather() {
                self.push(Record::FirstWeather(w.clone()));
            }
        }
        if self.ticks.is_multiple_of(CHECKPOINT_EVERY) {
            if self.checkpoints.push(sim.checkpoint()).is_err() {
                self.overflow();
            }
            self.push(Record::Checkpoint);
        }
        if let Some(g) = game {
            if self.ticks == 0 {
                self.push(Record::Game(GameStart {
                    setup: g.referee.setup.clone(),
                    ns: g.referee.ns(),
                    fresh: g.referee.is_fresh(),
                }));
            }
            if self.pilot != Some(g.pilot) {
                self.pilot = Some(g.pilot);
                self.push(Record::Pilot(g.pilot));
            }
            if g.late_ns > 0 {
                self.push(Record::Late(g.late_ns));
            }
        }
        self.push(Record::Tick(*input));
        self.ticks += 1;
    }

    fn push(&mut self, r: Record) {
        if self.is_healthy() && self.records.push(r).is_err() {
            self.overflow();
        }
    }
}

fn write_all(
    mut file: BufWriter<File>,
    mut records: rtrb::Consumer<Record>,
    mut checkpoints: rtrb::Consumer<Checkpoint>,
) -> io::Result<()> {
    let mut block = Vec::with_capacity(64 * 1024);
    let mut rc = None;
    loop {
        // Lu avant de vider la file : rien ne peut plus arriver ensuite.
        let last = records.is_abandoned();
        while let Ok(r) = records.pop() {
            match r {
                Record::Tick(t) => encode_tick(&mut block, &t, &mut rc),
                Record::Command(c) => encode_command(&mut block, &c),
                Record::Game(g) => encode_text(&mut block, GAME, &game_json(&g)),
                Record::Pilot(p) => encode_pilot(&mut block, &p),
                Record::Late(ns) => {
                    block.push(LATE);
                    block.extend(ns.to_le_bytes());
                }
                Record::FirstEnvironment(e) => {
                    encode_environment(&mut block, FIRST_ENVIRONMENT, &e);
                }
                Record::FirstWeather(w) => {
                    encode_text(&mut block, WEATHER, &weather_json(Some(&w)));
                }
                Record::Checkpoint => {
                    flush_ticks(&mut file, &mut block)?;
                    let Ok(words) = checkpoints.pop() else {
                        return Err(io::Error::other("Point de reprise absent"));
                    };
                    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                    write_block(&mut file, CHECKPOINT, &bytes)?;
                    file.flush()?;
                }
            }
        }
        if last {
            flush_ticks(&mut file, &mut block)?;
            file.flush()?;
            return file.get_ref().sync_all();
        }
        sleep(Duration::from_millis(50));
    }
}

fn flush_ticks(file: &mut impl Write, block: &mut Vec<u8>) -> io::Result<()> {
    if !block.is_empty() {
        write_block(file, TICKS, block)?;
        block.clear();
    }
    Ok(())
}

fn seal(kind: u32, content: &[u8]) -> [u8; 8] {
    let mut h = blake3::Hasher::new();
    h.update(&kind.to_le_bytes());
    h.update(content);
    let hash = h.finalize();
    std::array::from_fn(|i| hash.as_bytes()[i])
}

fn write_block(file: &mut impl Write, kind: u32, content: &[u8]) -> io::Result<()> {
    let len = u32::try_from(content.len()).map_err(io::Error::other)?;
    file.write_all(&kind.to_le_bytes())?;
    file.write_all(&len.to_le_bytes())?;
    file.write_all(content)?;
    file.write_all(&seal(kind, content))
}

fn encode_tick(out: &mut Vec<u8>, t: &TickInput, rc: &mut Option<[u16; 16]>) {
    let changed = t.rc.filter(|c| *rc != Some(*c));
    let flag = |on: bool, f: u8| if on { f } else { 0 };
    out.push(
        flag(t.motors.is_some(), HAS_MOTORS)
            | flag(changed.is_some(), NEW_RC)
            | flag(t.rc.is_none(), NO_RC)
            | flag(t.estimated_tilt.is_some(), HAS_TILT),
    );
    for m in t.motors.iter().flatten() {
        out.extend(m.to_le_bytes());
    }
    for c in changed.iter().flatten() {
        out.extend(c.to_le_bytes());
    }
    if let Some(tilt) = t.estimated_tilt {
        out.extend(tilt.to_le_bytes());
    }
    *rc = changed.or(*rc);
}

fn encode_command(out: &mut Vec<u8>, c: &SimCommand) {
    match c {
        SimCommand::Pause(true) => out.push(PAUSE),
        SimCommand::Pause(false) => out.push(RESUME),
        SimCommand::Reset => out.push(RESET),
        SimCommand::ResetTo(place) => {
            out.push(RESET_TO);
            for x in place.ground.to_array().into_iter().chain([place.yaw]) {
                out.extend(x.to_le_bytes());
            }
        }
        SimCommand::Upright => out.push(UPRIGHT),
        SimCommand::Restarted => out.push(RESTARTED),
        SimCommand::Environment(e) => encode_environment(out, ENVIRONMENT, e),
        SimCommand::Weather(w) => encode_text(out, WEATHER, &weather_json(w.as_deref())),
        SimCommand::Damage(level) => out.extend([DAMAGE, *level as u8]),
        SimCommand::Repair => out.push(REPAIR),
        SimCommand::Mend => out.extend([FIELD, 0]),
        SimCommand::TurnOver => out.extend([FIELD, 1]),
        SimCommand::WearBlade {
            rotor,
            blade,
            missing,
        } => {
            out.extend([WEAR_BLADE, *rotor, *blade]);
            out.extend(missing.to_le_bytes());
        }
        SimCommand::WearPart { part, rotor, level } => {
            out.extend([WEAR_PART, *part as u8, *rotor]);
            out.extend(level.to_le_bytes());
        }
        SimCommand::Laser { rotor, hits } => out.extend([LASER, *rotor, *hits]),
    }
}

fn encode_pilot(out: &mut Vec<u8>, p: &Pilot) {
    let flags = u8::from(p.armed) | u8::from(p.assisted) << 1 | u8::from(p.switch_up) << 2;
    out.extend([PILOT, flags, p.device as u8]);
    out.extend(p.blocks.to_le_bytes());
}

fn read_pilot(from: &mut &[u8]) -> Option<Pilot> {
    let [flags, device] = take(from)?;
    Some(Pilot {
        armed: flags & 1 != 0,
        assisted: flags & 2 != 0,
        switch_up: flags & 4 != 0,
        device: match device {
            1 => Device::Radio,
            2 => Device::Gamepad,
            _ => Device::Other,
        },
        blocks: u32::from_le_bytes(take(from)?),
    })
}

fn encode_environment(out: &mut Vec<u8>, tag: u8, e: &(Environment, DVec3)) {
    encode_text(out, tag, &environment_json(&e.0, e.1));
}

fn encode_text(out: &mut Vec<u8>, tag: u8, text: &[u8]) {
    out.push(tag);
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(text);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    NotAReplay,
    /// Écrit par une autre version du jeu.
    OtherVersion,
    /// En-tête abîmé, ou écrit par une version incompatible.
    BadHeader,
    /// Ce vol a eu lieu dans un autre décor.
    OtherWorld,
    /// Le vent suivait les obstacles : il faut le décor, voir [`Replay::with_scene`].
    NoScene,
    /// La physique a changé depuis l'enregistrement.
    Diverged {
        step: u64,
        /// Version du jeu qui a enregistré le vol, si c'est une autre.
        recorded_by: Option<String>,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAReplay => write!(f, "Ce fichier n'est pas un journal de vol"),
            Self::OtherVersion => write!(
                f,
                "Ce vol a été enregistré par une autre version du jeu : il ne peut plus être rejoué"
            ),
            Self::BadHeader => write!(f, "Journal de vol illisible par cette version"),
            Self::OtherWorld => write!(f, "Ce vol a été enregistré dans un autre décor"),
            Self::NoScene => write!(
                f,
                "Le vent de ce vol suivait les obstacles de la carte : il faut son décor pour le rejouer"
            ),
            Self::Diverged { step, recorded_by } => {
                write!(f, "Le vol rejoué s'écarte de l'original au pas {step} : ")?;
                match recorded_by {
                    Some(v) => write!(f, "enregistré par la version {v}, rejoué par la {VERSION}"),
                    None => write!(f, "la simulation a changé"),
                }
            }
        }
    }
}

impl std::error::Error for ReplayError {}

/// Rejoue un journal. Les octets sont ceux du fichier entier.
pub struct Replay<'a> {
    sim: Sim,
    scene: Option<&'a Scene>,
    /// Version du jeu qui a enregistré le vol, si c'est une autre.
    recorded_by: Option<String>,
    blocks: &'a [u8],
    ticks: &'a [u8],
    rc: Option<[u16; 16]>,
    started: bool,
    referee: Option<Referee>,
    pilot: Pilot,
    late_ns: u64,
    /// Journal commencé en plein essai : rien à dire avant la réapparition suivante.
    quiet: bool,
    /// Fins d'essai à taire : leur conseil dépend d'essais que ce journal n'a pas.
    unsure: u8,
    events: Vec<(u64, GameEvent)>,
}

impl<'a> Replay<'a> {
    pub fn new(bytes: &'a [u8], world: World, world_id: [u8; 32]) -> Result<Self, ReplayError> {
        let (name, version) = MAGIC.split_at(7);
        let mut blocks = bytes.strip_prefix(name).ok_or(ReplayError::NotAReplay)?;
        blocks = blocks
            .strip_prefix(version)
            .ok_or(ReplayError::OtherVersion)?;
        let Some((HEADER, header)) = next_block(&mut blocks) else {
            return Err(ReplayError::BadHeader);
        };
        let recorded_by = Header::other_version(header);
        let (config, id) = Header::read(header, world).ok_or(match recorded_by {
            Some(_) => ReplayError::OtherVersion,
            None => ReplayError::BadHeader,
        })?;
        if id != world_id {
            return Err(ReplayError::OtherWorld);
        }
        let mut sim = Sim::new(config);
        if !Header::weather_restarts(header) {
            sim.weather_time = WeatherTime::Old;
        }
        sim.wants_person = Header::solid_person(header);
        Ok(Self {
            sim,
            scene: None,
            recorded_by,
            blocks,
            ticks: &[],
            rc: None,
            started: false,
            referee: None,
            pilot: Pilot::default(),
            late_ns: 0,
            quiet: false,
            unsure: 0,
            events: vec![],
        })
    }

    /// Décor d'où vient `world`, pour refaire le vent autour de ses obstacles.
    pub fn with_scene(mut self, scene: &'a Scene) -> Self {
        self.scene = Some(scene);
        self
    }

    pub fn sim(&mut self) -> &mut Sim {
        &mut self.sim
    }

    /// Pas rendu par [`Self::advance`], tel que d'autres règles le verraient. Le pilote n'est connu
    /// que d'un vol fait avec un mode de jeu.
    pub fn tick(&self, done: &TickOutput) -> Tick<'_> {
        game::tick(&self.sim, done, &self.pilot)
    }

    /// Événements du jeu depuis le dernier appel, avec leur pas : ceux du vol, à la nanoseconde.
    /// Un journal commencé en plein essai n'en donne qu'à partir de la réapparition suivante. Une
    /// leçon commencée avant lui tait les premières fins d'essai : le conseil du vol comptait des
    /// essais absents d'ici.
    pub fn poll_game(&mut self) -> Vec<(u64, GameEvent)> {
        std::mem::take(&mut self.events)
    }

    /// État du jeu après le dernier pas. `None` : journal sans mode de jeu.
    pub fn game_view(&self) -> Option<GameView> {
        self.referee.as_ref().map(Referee::view)
    }

    fn tell(&mut self, new: &Events) {
        let step = self.sim.steps();
        for e in new {
            self.quiet &= *e != GameEvent::Respawn;
            if self.quiet {
                continue;
            }
            if let GameEvent::Lesson(LessonEvent::TryEnd { outcome, .. }) = e
                && self.unsure > 0
            {
                // Une panne n'entre dans aucun conseil.
                self.unsure -= u8::from(outcome.counts());
                continue;
            }
            self.events.push((step, *e));
        }
    }

    fn apply(&mut self, c: SimCommand) {
        let mut new = Events::new();
        // Une reprise continue une partie dont le début manque peut-être : le silence reste.
        let quiet = self.quiet && matches!(c, SimCommand::ResetTo(_));
        game::apply(&mut self.sim, self.referee.as_mut(), c, &mut new);
        if !quiet {
            self.tell(&new);
        }
    }

    fn play(&mut self, input: &TickInput) -> TickOutput {
        let done = self.sim.advance(input);
        let late_ns = std::mem::take(&mut self.late_ns);
        if let Some(r) = &mut self.referee {
            let mut new = Events::new();
            // La réapparition demandée ici est déjà dans le journal.
            let _ = r.step(&self.sim, &done, &self.pilot, late_ns, &mut new);
            self.tell(&new);
        }
        done
    }

    /// Joue un pas. `None` : fin du journal, ou début d'un passage abîmé.
    pub fn advance(&mut self) -> Result<Option<TickOutput>, ReplayError> {
        loop {
            if self.ticks.is_empty() {
                match next_block(&mut self.blocks) {
                    None => return Ok(None),
                    Some((TICKS, content)) => self.ticks = content,
                    Some((CHECKPOINT, content)) => self.checkpoint(content)?,
                    Some(_) => {}
                }
                continue;
            }
            if self.ticks[0] == WEATHER {
                // Une météo illisible n'est pas la fin du vol : le dire.
                self.weather()?;
                continue;
            }
            if self.ticks[0] == GAME {
                self.game().ok_or(ReplayError::OtherVersion)?;
                continue;
            }
            // Sceau correct, entrée inconnue : s'arrêter là ferait croire le vol fini.
            if let Some(input) = self.entry().ok_or(ReplayError::BadHeader)? {
                return Ok(Some(self.play(&input)));
            }
        }
    }

    /// Rend le nombre de pas joués.
    pub fn run_to_end(&mut self) -> Result<u64, ReplayError> {
        let mut n = 0;
        while self.advance()?.is_some() {
            n += 1;
        }
        Ok(n)
    }

    /// Le premier fixe le départ ; les suivants contrôlent le calcul, bit à bit.
    fn checkpoint(&mut self, content: &[u8]) -> Result<(), ReplayError> {
        let (read, rest) = content.as_chunks::<8>();
        if !rest.is_empty() || ![CHECKPOINT_WORDS, OLD_CHECKPOINT_WORDS].contains(&read.len()) {
            return Err(ReplayError::BadHeader);
        }
        let mut words: Checkpoint = [0; CHECKPOINT_WORDS];
        for (word, bytes) in words.iter_mut().zip(read) {
            *word = u64::from_le_bytes(*bytes);
        }
        if !self.started {
            self.started = true;
            self.sim.restore(&words);
            // Fichier forgé : les compteurs déborderaient.
            let steps = self.sim.steps().max(self.sim.weather_steps());
            if steps > MAX_STEPS || self.sim.time_s() > MAX_STEPS as f64 {
                return Err(ReplayError::BadHeader);
            }
        } else if self.sim.checkpoint() != words {
            let step = self.sim.steps();
            return Err(ReplayError::Diverged {
                step,
                recorded_by: self.recorded_by.clone(),
            });
        }
        Ok(())
    }

    fn weather(&mut self) -> Result<(), ReplayError> {
        self.ticks = &self.ticks[1..];
        let read = self.text().and_then(read_weather);
        let w = match read.ok_or(ReplayError::OtherVersion)? {
            None => None,
            Some((w, false)) => Some(w),
            Some((w, true)) => {
                let scene = self.scene.ok_or(ReplayError::NoScene)?;
                let s = w.setup();
                let map = WindMap::new(scene, &s.scenario, s.ground_z_m, CELL_M);
                // Ce décor ne donne plus de champ : le calcul a changé depuis.
                let map = map.ok().flatten().ok_or(ReplayError::OtherVersion)?;
                Some(w.with_map(Arc::new(map)))
            }
        };
        self.apply(SimCommand::Weather(w.map(Arc::new)));
        Ok(())
    }

    fn game(&mut self) -> Option<()> {
        self.ticks = &self.ticks[1..];
        let text = self.text()?;
        let start = read_game(text)?;
        self.quiet = !start.fresh;
        self.unsure = match start.setup.play.lesson() {
            Some(l) if !start.fresh => l.advice.iter().map(|a| a.last).max().unwrap_or(0),
            _ => 0,
        };
        self.sim.enter(Some(&start.setup));
        self.referee = Some(Referee::new(start.setup, &self.sim, start.ns).ok()?);
        Some(())
    }

    /// Longueur, puis texte.
    fn text(&mut self) -> Option<&'a [u8]> {
        let len = u32::from_le_bytes(take(&mut self.ticks)?) as usize;
        let (text, rest) = self.ticks.split_at_checked(len)?;
        self.ticks = rest;
        Some(text)
    }

    /// Lit une entrée : un pas à jouer, ou une demande déjà suivie. `None` : illisible.
    fn entry(&mut self) -> Option<Option<TickInput>> {
        let [tag] = take(&mut self.ticks)?;
        if tag < PAUSE {
            let motors = if tag & HAS_MOTORS != 0 {
                let mut m = [0.0; 4];
                for x in &mut m {
                    *x = f32::from_le_bytes(take(&mut self.ticks)?);
                }
                Some(m)
            } else {
                None
            };
            if tag & NEW_RC != 0 {
                let mut c = [0; 16];
                for x in &mut c {
                    *x = u16::from_le_bytes(take(&mut self.ticks)?);
                }
                self.rc = Some(c);
            }
            let estimated_tilt = if tag & HAS_TILT != 0 {
                Some(f64::from_le_bytes(take(&mut self.ticks)?))
            } else {
                None
            };
            return Some(Some(TickInput {
                motors,
                rc: self.rc.filter(|_| tag & NO_RC == 0),
                estimated_tilt,
            }));
        }
        let command = match tag {
            PAUSE => SimCommand::Pause(true),
            RESUME => SimCommand::Pause(false),
            RESET => SimCommand::Reset,
            RESET_TO => {
                let mut n = [0.0; 4];
                for x in &mut n {
                    *x = f64::from_le_bytes(take(&mut self.ticks)?);
                }
                let [x, y, z, yaw] = n;
                // Fichier forgé : le calcul n'aurait plus de sens.
                n.iter().all(|x| x.is_finite()).then_some(())?;
                SimCommand::ResetTo(Pose {
                    ground: DVec3::new(x, y, z),
                    yaw,
                })
            }
            UPRIGHT => SimCommand::Upright,
            RESTARTED => SimCommand::Restarted,
            DAMAGE => {
                let [level] = take(&mut self.ticks)?;
                SimCommand::Damage(Level::from_index(level.into())?)
            }
            REPAIR => SimCommand::Repair,
            FIELD => match take(&mut self.ticks)? {
                [0] => SimCommand::Mend,
                [1] => SimCommand::TurnOver,
                _ => return None,
            },
            WEAR_BLADE => {
                let [rotor, blade] = take(&mut self.ticks)?;
                let missing = f64::from_le_bytes(take(&mut self.ticks)?);
                SimCommand::WearBlade {
                    rotor,
                    blade,
                    missing,
                }
            }
            WEAR_PART => {
                let [part, rotor] = take(&mut self.ticks)?;
                let level = f64::from_le_bytes(take(&mut self.ticks)?);
                SimCommand::WearPart {
                    part: drone_damage::Part::from_index(part)?,
                    rotor,
                    level,
                }
            }
            LASER => {
                let [rotor, hits] = take(&mut self.ticks)?;
                (rotor < 4 && hits <= MAX_LASER).then_some(())?;
                SimCommand::Laser { rotor, hits }
            }
            ENVIRONMENT | FIRST_ENVIRONMENT => {
                let (env, wind) = read_environment(self.text()?)?;
                if tag == FIRST_ENVIRONMENT {
                    self.sim.impose_environment(env, wind);
                    return Some(None);
                }
                SimCommand::Environment(Box::new((env, wind)))
            }
            PILOT => {
                self.pilot = read_pilot(&mut self.ticks)?;
                return Some(None);
            }
            LATE => {
                self.late_ns = u64::from_le_bytes(take(&mut self.ticks)?);
                return Some(None);
            }
            _ => return None,
        };
        self.apply(command);
        Some(None)
    }
}

fn take<const N: usize>(from: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = from.split_first_chunk::<N>()?;
    *from = rest;
    Some(*head)
}

/// Bloc suivant, s'il est entier et intact.
fn next_block<'a>(from: &mut &'a [u8]) -> Option<(u32, &'a [u8])> {
    let mut at = *from;
    let kind = u32::from_le_bytes(take(&mut at)?);
    let len = u32::from_le_bytes(take(&mut at)?) as usize;
    let (content, rest) = at.split_at_checked(len)?;
    at = rest;
    let sum: [u8; 8] = take(&mut at)?;
    if sum != seal(kind, content) {
        return None;
    }
    *from = at;
    Some((kind, content))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim() -> Sim {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        Sim::new(SimConfig {
            params: DroneParams::from_toml(text).unwrap(),
            world: World::flat(0.0),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 1,
            damage: Level::Off,
        })
    }

    #[test]
    fn a_full_disk_is_reported() {
        let full = File::options().write(true).open("/dev/full").unwrap();
        let (mut r, w) = Recorder::spawn(BufWriter::new(full)).unwrap();
        let mut sim = sim();
        r.tick(&mut sim, &TickInput::default());
        assert!(w.finish().is_err());
        assert!(!r.is_healthy());
    }

    #[test]
    fn too_many_steps_for_the_disk_is_reported() {
        let null = File::options().write(true).open("/dev/null").unwrap();
        let (r, w) = Recorder::spawn(BufWriter::new(null)).unwrap();
        r.overflow();
        assert!(!r.is_healthy());
        drop(r);
        assert!(w.finish().is_err());
    }

    /// Un vol d'une autre version reste rejouable ; s'il ne l'est plus, le message le dit.
    #[test]
    fn another_game_version_is_named_when_the_replay_fails() {
        let mut sim = sim();
        let header = String::from_utf8(Header::new(sim.config(), [0; 32]).0).unwrap();
        let point: Vec<u8> = sim
            .checkpoint()
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect();
        let play = |header: &str, points: usize| {
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, header.as_bytes()).unwrap();
            for _ in 0..points {
                write_block(&mut file, CHECKPOINT, &point).unwrap();
                write_block(&mut file, TICKS, &[0, 0]).unwrap();
            }
            Replay::new(&file, World::flat(0.0), [0; 32])?.run_to_end()
        };
        let old = header.replace(VERSION, "0.0.9");
        assert_ne!(old, header);
        assert_eq!(play(&old, 1), Ok(2));
        let diverged = |recorded_by| {
            Err(ReplayError::Diverged {
                step: 2,
                recorded_by,
            })
        };
        assert_eq!(play(&header, 2), diverged(None));
        assert_eq!(play(&old, 2), diverged(Some("0.0.9".into())));
        let unreadable = |h: &str| play(&h.replace("params", "autre"), 1);
        assert_eq!(unreadable(&header), Err(ReplayError::BadHeader));
        assert_eq!(unreadable(&old), Err(ReplayError::OtherVersion));
    }

    /// Sceaux corrects, contenu absurde : refusé, sans panique.
    #[test]
    fn forged_checkpoints_are_refused() {
        let mut sim = sim();
        let header = Header::new(sim.config(), [0; 32]);
        let forge = |words: &[u64]| {
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &header.0).unwrap();
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            write_block(&mut file, CHECKPOINT, &bytes).unwrap();
            write_block(&mut file, TICKS, &[0, 0]).unwrap();
            let mut replay = Replay::new(&file, World::flat(0.0), [0; 32]).unwrap();
            replay.run_to_end()
        };
        let good = sim.checkpoint();
        assert_eq!(forge(&good), Ok(2));
        assert_eq!(
            forge(&[&good[..], &[0]].concat()),
            Err(ReplayError::BadHeader)
        );
        assert_eq!(
            forge(&[u64::MAX; CHECKPOINT_WORDS]),
            Err(ReplayError::BadHeader)
        );
    }

    /// Sceaux corrects, demande d'une autre version ou entrée coupée : jamais « rejeu identique ».
    #[test]
    fn an_unknown_entry_is_an_error() {
        let mut sim = sim();
        let header = Header::new(sim.config(), [0; 32]);
        let point = sim.checkpoint();
        let point: Vec<u8> = point.iter().flat_map(|w| w.to_le_bytes()).collect();
        let play = |ticks: &[u8]| {
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &header.0).unwrap();
            write_block(&mut file, CHECKPOINT, &point).unwrap();
            write_block(&mut file, TICKS, ticks).unwrap();
            Replay::new(&file, World::flat(0.0), [0; 32])?.run_to_end()
        };
        assert_eq!(play(&[0, RESET, 0]), Ok(2));
        for bad in [&[0, 255, 0][..], &[0, HAS_MOTORS, 0], &[0, DAMAGE]] {
            assert_eq!(play(bad), Err(ReplayError::BadHeader), "{bad:?}");
        }
    }

    /// Sceaux corrects, météo impossible : le vol n'est pas donné pour fini.
    #[test]
    fn a_forged_weather_is_refused() {
        let mut sim = sim();
        let header = Header::new(sim.config(), [0; 32]);
        let point = sim.checkpoint();
        let point: Vec<u8> = point.iter().flat_map(|w| w.to_le_bytes()).collect();
        let scenario = include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml");
        let good = json!({ "seed": "5", "shelter": 0.0, "ground_z_m": 0.0, "scenario": scenario });
        let play = |text: &str, cut: usize| {
            let mut entry = vec![];
            encode_text(&mut entry, WEATHER, text.as_bytes());
            entry.truncate(entry.len() - cut);
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &header.0).unwrap();
            write_block(&mut file, CHECKPOINT, &point).unwrap();
            write_block(&mut file, TICKS, &entry).unwrap();
            write_block(&mut file, TICKS, &[0, 0]).unwrap();
            Replay::new(&file, World::flat(0.0), [0; 32])?.run_to_end()
        };
        let refused = Err(ReplayError::OtherVersion);
        assert_eq!(play(&good.to_string(), 0), Ok(2));
        assert_eq!(play("null", 0), Ok(2));
        assert_eq!(play(&good.to_string(), 5), refused);
        for (field, value) in [
            ("shelter", json!(2.0)),
            ("ground_z_m", json!(null)),
            ("seed", json!("-1")),
            (
                "scenario",
                json!(scenario.replace("wind_mps = 3.0", "wind_mps = 300.0")),
            ),
            ("scenario", json!(&scenario[..scenario.len() / 2])),
        ] {
            let mut bad = good.clone();
            assert_ne!(bad[field], value);
            bad[field] = value;
            assert_eq!(play(&bad.to_string(), 0), refused, "{field}");
        }
    }

    /// Temps de la météo démesuré, sceaux corrects : refusé, sans panique.
    #[test]
    fn a_forged_weather_time_is_refused() {
        let text = include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml");
        let setup = Setup {
            scenario: Scenario::from_toml(text).unwrap(),
            seed: 5,
            shelter: 0.0,
            ground_z_m: 0.0,
        };
        let mut sim = sim();
        let weather = Weather::new(setup).unwrap();
        sim.set_weather(Some(Arc::new(weather))).unwrap();
        let fly = TickInput {
            motors: Some([0.0; 4]),
            ..Default::default()
        };
        sim.advance(&fly);
        assert_eq!(sim.weather_steps(), 1);
        let mut first = vec![];
        encode_text(
            &mut first,
            WEATHER,
            &weather_json(sim.weather().map(|w| &**w)),
        );
        let mut tick = vec![];
        encode_tick(&mut tick, &fly, &mut None);
        let point = sim.checkpoint();
        // Le temps de la météo est le dernier mot écrit.
        let at = point.iter().rposition(|w| *w != 0).unwrap();
        let play = |weather_steps: u64| {
            let mut words = point;
            words[at] = weather_steps;
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &Header::new(sim.config(), [0; 32]).0).unwrap();
            write_block(&mut file, TICKS, &first).unwrap();
            write_block(&mut file, CHECKPOINT, &bytes).unwrap();
            write_block(&mut file, TICKS, &tick).unwrap();
            let mut replay = Replay::new(&file, World::flat(0.0), [0; 32]).unwrap();
            replay
                .run_to_end()
                .map(|n| (n, replay.sim().weather_steps()))
        };
        assert_eq!(play(7), Ok((1, 8)));
        assert_eq!(play(MAX_STEPS), Ok((1, MAX_STEPS + 1)));
        for forged in [MAX_STEPS + 1, u64::MAX] {
            assert_eq!(play(forged), Err(ReplayError::BadHeader));
        }
    }

    /// Retour au départ sous une météo : à zéro dans un vol récent, inchangé dans un ancien.
    #[test]
    fn an_old_flight_keeps_its_weather_time_after_a_reset() {
        let text = include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml");
        let setup = Setup {
            scenario: Scenario::from_toml(text).unwrap(),
            seed: 5,
            shelter: 0.0,
            ground_z_m: 0.0,
        };
        let fly = TickInput {
            motors: Some([0.0; 4]),
            ..Default::default()
        };
        let mut ticks = vec![];
        encode_text(
            &mut ticks,
            WEATHER,
            &weather_json(Some(&Weather::new(setup).unwrap())),
        );
        (0..3).for_each(|_| encode_tick(&mut ticks, &fly, &mut None));
        encode_command(&mut ticks, &SimCommand::Reset);
        encode_tick(&mut ticks, &fly, &mut None);
        let header = Header::new(sim().config(), [0; 32]).0;
        let mut old: Value = serde_json::from_slice(&header).unwrap();
        old.as_object_mut().unwrap().remove("weather_restarts");
        for (header, left) in [(header, 0), (old.to_string().into_bytes(), 3)] {
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &header).unwrap();
            write_block(&mut file, TICKS, &ticks).unwrap();
            let mut replay = Replay::new(&file, World::flat(0.0), [0; 32]).unwrap();
            assert_eq!(replay.run_to_end(), Ok(4));
            assert_eq!(replay.sim().weather_steps(), left);
        }
    }

    /// Les pieds de la personne sont au-dessus du départ : le drone monte et les heurte. La faute est
    /// dite. Un vol écrit quand il la traversait se rejoue comme il a été volé.
    #[test]
    fn the_person_of_a_lesson_stops_the_drone_but_not_in_an_old_flight() {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/lessons/a2-un-pour-un.toml");
        let text = text.replace("[-37.5, 40.0, 0.0]\ntext", "[0.0, 0.09, 1.5]\ntext");
        let lesson = Lesson::from_toml(&text, "etherfpv.base").unwrap();
        assert_eq!(lesson.person_m, Some(DVec3::new(0.0, 0.09, 1.5)));
        // Le départ de la carte est ailleurs que l'origine : la personne le suit.
        let start = DVec3::new(2.0, -1.0, 0.0);
        let mut setup = game::tests::setup();
        setup.play = Play::Lesson(Arc::new(lesson));
        let mut course = (*setup.course).clone();
        course.start.position_m = start.to_array();
        setup.course = Arc::new(course);
        let mut config = sim().config().clone();
        config.start.ground = start;
        let world = game::tests::under(9.0);
        let game = GameStart {
            setup: Arc::new(setup),
            ns: 0,
            fresh: true,
        };
        let mut ticks = vec![];
        encode_text(&mut ticks, GAME, &game_json(&game));
        let pilot = Pilot {
            armed: true,
            assisted: true,
            ..Pilot::default()
        };
        encode_pilot(&mut ticks, &pilot);
        let climb = TickInput {
            motors: Some([0.5; 4]),
            ..TickInput::default()
        };
        (0..1_000).for_each(|_| encode_tick(&mut ticks, &climb, &mut None));
        let header = Header::new(&config, [0; 32]).0;
        let mut old: Value = serde_json::from_slice(&header).unwrap();
        old.as_object_mut().unwrap().remove("solid_person");
        for (header, solid) in [(header, true), (old.to_string().into_bytes(), false)] {
            let mut file = MAGIC.to_vec();
            write_block(&mut file, HEADER, &header).unwrap();
            write_block(&mut file, TICKS, &ticks).unwrap();
            let mut replay = Replay::new(&file, world.clone(), [0; 32]).unwrap();
            assert_eq!(replay.run_to_end(), Ok(1_000));
            let height = replay.sim().state().position.z;
            assert_eq!(height < 1.5, solid, "{height} m");
            let person = |(_, e): &(u64, GameEvent)| {
                let GameEvent::Lesson(LessonEvent::TryEnd { outcome, .. }) = e else {
                    return false;
                };
                *outcome == drone_rules::Outcome::Person
            };
            assert_eq!(replay.poll_game().iter().any(person), solid);
        }
    }

    /// Un journal d'avant la version de la physique se rejoue comme avant.
    #[test]
    fn the_physics_version_is_written_but_not_required() {
        let mut sim = sim();
        let header = Header::new(sim.config(), [0; 32]);
        let mut fields: Value = serde_json::from_slice(&header.0).unwrap();
        let physics = fields.as_object_mut().unwrap().remove("physics");
        assert_eq!(physics, Some(drone_core::PHYSICS_VERSION.into()));
        let point = sim.checkpoint();
        let point: Vec<u8> = point.iter().flat_map(|w| w.to_le_bytes()).collect();
        let mut file = MAGIC.to_vec();
        write_block(&mut file, HEADER, fields.to_string().as_bytes()).unwrap();
        write_block(&mut file, CHECKPOINT, &point).unwrap();
        write_block(&mut file, TICKS, &[0, 0]).unwrap();
        let mut replay = Replay::new(&file, World::flat(0.0), [0; 32]).unwrap();
        assert_eq!(replay.run_to_end(), Ok(2));
    }

    /// La règle d'identifiant vaut pour un contenu nouveau : un vieux vol garde sa fiche.
    #[test]
    fn a_flight_of_an_oddly_named_drone_is_still_replayed() {
        let mut config = sim().config().clone();
        config.params.identity.drone_id = "Mon drone".into();
        let header = Header::new(&config, [0; 32]);
        let (read, _) = Header::read(&header.0, World::flat(0.0)).unwrap();
        assert_eq!(read.params, config.params);
    }
}
