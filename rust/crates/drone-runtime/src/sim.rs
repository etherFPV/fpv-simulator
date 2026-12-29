use crate::ARM_CHANNEL;
use crate::game::GameSetup;
use drone_bf_link::Fdm;
use drone_core::{
    Environment, Fields, Impact, Inputs, SUBSTEP_S, SensorFrame, SensorNoise, Sensors, State,
    Touches, World, brake_rotor, contact_points, step, step_faulty, step_touching,
};
use drone_damage::{Change, Damage, Level, MAX_CHANGES, Part};
use drone_params::DroneParams;
use glam::{DQuat, DVec3};
use std::fmt;
use std::sync::Arc;
use weather::Weather;

const SUBSTEPS: usize = 4;
const STEP_NS: u64 = 1_000_000;
/// Betaflight muet : dernière commande gardée ce nombre de pas, puis gel.
const HOLD_STEPS: u32 = 20;
/// Pendant un gel, un vrai pas de temps de loin en loin : Betaflight ne calcule, donc ne
/// répond, que si son horloge avance.
const PROBE_STEPS: u64 = 100;
/// Voies envoyées un pas sur deux : 500 Hz.
const RC_EVERY: u64 = 2;
pub(crate) const ARMED_ABOVE_US: u16 = 1300;

/// Réapparition : durée de la rotation montrée au gyro, puis attente de l'estimation.
const TURN_STEPS: u32 = 200;
const SETTLE_LIMIT_STEPS: u32 = TURN_STEPS + 2_000;
/// Une estimation reçue plus tôt pourrait dater d'avant la réapparition.
const FRESH_AFTER_STEPS: u32 = TURN_STEPS + 150;
/// Un drone posé tremble moins que cela.
const STILL_MPS: f64 = 0.05;
const STILL_RAD_S: f64 = 0.5;
/// Jeu sous le drone cherché pour le remettre à l'endroit : un sol penché de 20° passe encore.
const ROOM_M: f64 = 0.005;
/// Jusqu'où le pilote pose son drone quand il n'y a pas la place là où il est tombé [Supposé :
/// un pas].
const NEAR_M: f64 = 1.0;
const NEAR_STEPS: [f64; 4] = [0.25, 0.5, 0.75, NEAR_M];
const LEVEL_RAD: f64 = 3.0 * std::f64::consts::PI / 180.0;

/// Hélice bridée par les touches laser d'un duel : ce qu'il en reste, selon le nombre de touches.
const LASER: [f64; 4] = [1.0, 0.85, 0.65, 0.45];
/// Une touche de plus ne bride plus l'hélice.
pub const MAX_LASER: u8 = LASER.len() as u8 - 1;

/// Point de départ : drone posé à plat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub ground: DVec3,
    /// Radians, sens antihoraire depuis l'est.
    pub yaw: f64,
}

#[derive(Clone, Debug)]
pub struct SimConfig {
    pub params: DroneParams,
    pub world: World,
    pub env: Environment,
    /// Vent uniforme, dans le monde.
    pub wind: DVec3,
    pub start: Pose,
    pub seed: u64,
    pub damage: Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Betaflight n'a pas encore répondu.
    Starting,
    Flying,
    Paused,
    /// Betaflight muet en vol : tout est figé jusqu'à sa réponse.
    Frozen,
    Respawning,
}

impl Phase {
    /// Dans l'ordre de déclaration.
    const ALL: [Self; 5] = [
        Self::Starting,
        Self::Flying,
        Self::Paused,
        Self::Frozen,
        Self::Respawning,
    ];
}

/// Tout ce qui vient de l'extérieur pendant un pas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TickInput {
    /// Commande reçue de Betaflight depuis le pas précédent.
    pub motors: Option<[f32; 4]>,
    /// Voies de la radio ; `None` si elle est débranchée.
    pub rc: Option<[u16; 16]>,
    /// Inclinaison estimée par Betaflight, en radians, si une mesure vient d'arriver.
    pub estimated_tilt: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickOutput {
    pub fdm: Fdm,
    /// Voies à envoyer pendant ce pas.
    pub rc: Option<[u16; 16]>,
    /// Choc le plus fort du pas.
    pub impact: Option<Impact>,
    /// Somme des impulsions normales du pas, N·s.
    pub impulse: f64,
    /// Pièces abîmées pendant ce pas.
    pub damage: [Option<Change>; MAX_CHANGES],
    /// L'état calculé n'était plus un nombre : le drone est revenu au départ.
    pub unstable: bool,
}

/// Manches au repos, interrupteurs en bas.
const DISARMED: [u16; 16] = {
    let mut c = [1000; 16];
    (c[0], c[1], c[3]) = (1500, 1500, 1500);
    c
};

/// Demande faite entre deux pas.
#[derive(Clone, Debug, PartialEq)]
pub enum SimCommand {
    Pause(bool),
    /// Voir [`Sim::reset`].
    Reset,
    /// Voir [`Sim::reset_to`].
    ResetTo(Pose),
    /// Voir [`Sim::upright`]. Ignoré sans la place qu'il faut.
    Upright,
    /// Voir [`Sim::flight_controller_restarted`].
    Restarted,
    /// Milieu et vent. Ignoré si le drone est armé, ou si une valeur est impossible.
    Environment(Box<(Environment, DVec3)>),
    /// Voir [`Sim::set_weather`]. Ignoré si le drone est armé.
    Weather(Option<Arc<Weather>>),
    /// Voir [`Sim::set_damage`]. Ignoré si c'est refusé.
    Damage(Level),
    /// Voir [`Sim::repair`]. Ignoré si c'est refusé.
    Repair,
    /// Voir [`Sim::mend`]. Ignoré si c'est refusé.
    Mend,
    /// Voir [`Sim::turn_over`]. Ignoré si c'est refusé.
    TurnOver,
    /// Voir [`Sim::wear_blade`].
    WearBlade {
        rotor: u8,
        blade: u8,
        missing: f64,
    },
    /// Voir [`Sim::wear_part`].
    WearPart {
        part: Part,
        rotor: u8,
        level: f64,
    },
    /// Voir [`Sim::set_laser`].
    Laser {
        rotor: u8,
        hits: u8,
    },
}

/// Mots d'un point de reprise. Les derniers, encore libres, valent zéro.
pub const CHECKPOINT_WORDS: usize = 320;
pub type Checkpoint = [u64; CHECKPOINT_WORDS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentRefused {
    Armed,
    /// Valeur infinie, négative, absente ou démesurée.
    Impossible,
}

impl fmt::Display for EnvironmentRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Armed => "Désarmez le drone avant de changer de monde ou de météo",
            Self::Impossible => "Ce monde ou cette météo a des valeurs impossibles",
        })
    }
}

impl std::error::Error for EnvironmentRefused {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageRefused {
    Armed,
    Moving,
    /// Le fichier du drone ne décrit pas sa solidité.
    Undescribed,
    Paused,
    /// Drone en cours de remise en place, ou Betaflight muet : ce n'est pas une pause.
    Settling,
    /// Nulle part où poser le drone à plat à un mètre à la ronde.
    NoRoom,
}

impl fmt::Display for DamageRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Armed => "Désarmez le drone avant de changer ou de réparer ses dégâts",
            Self::Moving => "Le drone doit être immobile pour être réparé",
            Self::Undescribed => "Ce drone n'a pas de données de solidité : dégâts impossibles",
            Self::Paused => "Le vol est en pause : reprendre d'abord",
            Self::Settling => "Le drone n'est pas encore prêt : réessayer dans un instant",
            Self::NoRoom => {
                "Pas la place de poser le drone ici : « Réapparaître » le ramène au départ"
            }
        })
    }
}

impl std::error::Error for DamageRefused {}

/// Quand le temps de la météo repart de zéro, et quand il avance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WeatherTime {
    /// Seul en vol : un retour au départ est une épreuve nouvelle, avec les mêmes rafales.
    Own,
    /// Des adversaires continuent : le temps reste le leur, aussi pendant un retour au départ ou
    /// un silence de Betaflight. Le décompte de la course le remet à zéro pour tous.
    Shared,
    /// Vol écrit avant ces règles : jamais de remise à zéro, et il n'avance qu'en vol.
    Old,
}

#[derive(Clone, Debug)]
pub struct Sim {
    /// Avec les paramètres du drone neuf.
    config: SimConfig,
    /// Milieu et vent uniforme demandés, sans la météo.
    base: (Environment, DVec3),
    weather: Option<Arc<Weather>>,
    /// Pas de vol vécus par la météo.
    weather_steps: u64,
    pub(crate) weather_time: WeatherTime,
    /// La personne d'une leçon arrête le drone, une fois posée dans le décor. Faux : elle y est
    /// déjà, ou le vol date d'avant ce choix.
    pub(crate) wants_person: bool,
    /// Ceux du drone dans son état actuel.
    worn: DroneParams,
    damage: Damage,
    /// Touches laser de chaque hélice, au plus [`MAX_LASER`]. Ni une réapparition ni une
    /// réparation ne les efface : l'arbitre du duel seul en décide, et les efface à la fin.
    laser: [u8; 4],
    /// Réglage de la prochaine réapparition.
    next_level: Level,
    touches: Touches,
    state: State,
    sensors: Sensors,
    phase: Phase,
    /// Phase retrouvée après la pause.
    resume: Phase,
    steps: u64,
    time_ns: u64,
    /// Commande, vent et milieu ; gardés ici pour ne rien copier dans la boucle.
    inputs: Inputs,
    /// Pas écoulés depuis la dernière réponse de Betaflight.
    motor_age: u32,
    /// Dernières voies reçues hors pause.
    sticks: Option<[u16; 16]>,
    /// Armement interdit tant que l'interrupteur n'est pas passé en bas.
    arm_locked: bool,
    last_fdm: Fdm,
    respawn: Respawn,
}

/// Chocs d'un pas.
struct Shocks {
    strongest: Option<Impact>,
    impulse: f64,
    damage: [Option<Change>; MAX_CHANGES],
}

impl Default for Shocks {
    fn default() -> Self {
        Self {
            strongest: None,
            impulse: 0.0,
            damage: [None; MAX_CHANGES],
        }
    }
}

/// Rotation montrée à Betaflight, de l'ancienne attitude vers le départ.
#[derive(Clone, Copy, Debug)]
struct Respawn {
    step: u32,
    from: DQuat,
    turn: DVec3,
}

impl Sim {
    pub fn new(config: SimConfig) -> Self {
        let state = State::on_ground(&config.params, config.start.ground, config.start.yaw);
        let mut sensors = Sensors::new(config.seed, SensorNoise::default());
        let frame = sensors.sample(&state, config.env.gravity);
        Self {
            damage: Damage::new(&config.params, config.damage, config.seed),
            worn: config.params.clone(),
            laser: [0; 4],
            next_level: config.damage,
            base: (config.env.clone(), config.wind),
            weather: None,
            weather_steps: 0,
            weather_time: WeatherTime::Own,
            wants_person: true,
            touches: Touches::default(),
            state,
            sensors,
            phase: Phase::Starting,
            resume: Phase::Starting,
            steps: 0,
            time_ns: 0,
            inputs: Inputs {
                motor_cmd: [0.0; 4],
                wind: [config.wind; 5],
                env: config.env.clone(),
            },
            motor_age: 0,
            sticks: None,
            arm_locked: false,
            last_fdm: to_fdm(&frame, 0),
            respawn: Respawn {
                step: 0,
                from: state.attitude,
                turn: DVec3::ZERO,
            },
            config,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Remplace l'état, pour un essai ou un point de contrôle du journal.
    pub fn set_state(&mut self, state: State) {
        self.state = state;
    }

    pub fn params(&self) -> &DroneParams {
        &self.config.params
    }

    /// Le drone dans son état actuel, dégâts compris.
    pub fn worn(&self) -> &DroneParams {
        &self.worn
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Betaflight ne répond plus, même si le joueur a mis en pause depuis.
    pub(crate) fn is_frozen(&self) -> bool {
        let paused = self.phase == Phase::Paused;
        (if paused { self.resume } else { self.phase }) == Phase::Frozen
    }

    /// Nombre de pas de 1 ms calculés, pauses comprises.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn time_s(&self) -> f64 {
        self.time_ns as f64 * 1e-9
    }

    pub fn config(&self) -> &SimConfig {
        &self.config
    }

    /// Milieu et vent uniforme demandés. La météo, s'il y en a une, passe avant.
    pub fn environment(&self) -> (&Environment, DVec3) {
        (&self.base.0, self.base.1)
    }

    pub fn weather(&self) -> Option<&Arc<Weather>> {
        self.weather.as_ref()
    }

    /// Vent du dernier pas, à chaque hélice puis sur le châssis.
    pub fn wind(&self) -> &[DVec3; 5] {
        &self.inputs.wind
    }

    /// Temps de la météo, en pas : il ne passe qu'en vol.
    pub fn weather_steps(&self) -> u64 {
        self.weather_steps
    }

    pub fn apply(&mut self, command: SimCommand) {
        match command {
            SimCommand::Pause(paused) => self.set_paused(paused),
            SimCommand::Reset => self.reset(),
            SimCommand::ResetTo(place) => self.reset_to(place),
            // Le jeu, lui, ramène alors le drone au départ.
            SimCommand::Upright => {
                let _ = self.upright();
            }
            SimCommand::Restarted => self.flight_controller_restarted(),
            SimCommand::Environment(e) => {
                let _ = self.set_environment(e.0, e.1);
            }
            SimCommand::Weather(w) => {
                let _ = self.set_weather(w);
            }
            // `Session` annonce ces refus, voir `refusal`.
            SimCommand::Damage(level) => {
                let _ = self.set_damage(level);
            }
            SimCommand::Repair => {
                let _ = self.repair();
            }
            SimCommand::Mend => {
                let _ = self.mend();
            }
            SimCommand::TurnOver => {
                let _ = self.turn_over();
            }
            SimCommand::WearBlade {
                rotor,
                blade,
                missing,
            } => self.wear_blade(rotor.into(), blade.into(), missing),
            SimCommand::WearPart { part, rotor, level } => {
                self.wear_part(part, rotor.into(), level)
            }
            SimCommand::Laser { rotor, hits } => self.set_laser(rotor, hits),
        }
    }

    /// Tout ce qui évolue, sauf le milieu. Avec les mêmes entrées, la suite est identique.
    pub fn checkpoint(&mut self) -> Checkpoint {
        let mut words = [0; CHECKPOINT_WORDS];
        self.visit(&mut Fields::save(&mut words));
        words
    }

    /// Reprend un point écrit par [`Sim::checkpoint`], avec la même configuration.
    pub fn restore(&mut self, checkpoint: &Checkpoint) {
        let mut words = *checkpoint;
        self.visit(&mut Fields::load(&mut words));
        // Les défauts se recalculent ; l'élan des balourds, lui, vient du point de reprise.
        let carried = self.damage.faults().carried;
        self.dress();
        self.damage.faults_mut().carried = carried;
    }

    fn visit(&mut self, f: &mut Fields) {
        self.state.visit(f);
        self.sensors.visit(f);
        for phase in [&mut self.phase, &mut self.resume] {
            let mut n = *phase as u64;
            f.u64(&mut n);
            *phase = Phase::ALL[n as usize % Phase::ALL.len()];
        }
        f.u64(&mut self.steps);
        f.u64(&mut self.time_ns);
        f.f64s(&mut self.inputs.motor_cmd);
        f.u32(&mut self.motor_age);
        let mut has_sticks = self.sticks.is_some();
        let mut sticks = self.sticks.unwrap_or_default().map(u64::from);
        f.bool(&mut has_sticks);
        sticks.iter_mut().for_each(|c| f.u64(c));
        self.sticks = has_sticks.then(|| sticks.map(|c| c as u16));
        f.bool(&mut self.arm_locked);
        let m = &mut self.last_fdm;
        f.f64(&mut m.time_s);
        f.f64s(&mut m.gyro);
        f.f64s(&mut m.specific_force);
        f.f64s(&mut m.attitude_wxyz);
        f.f64s(&mut m.velocity);
        f.f64s(&mut m.position);
        f.u32(&mut self.respawn.step);
        f.quat(&mut self.respawn.from);
        f.vec(&mut self.respawn.turn);
        self.damage.visit(f, &self.config.params);
        let mut level = self.next_level as u64;
        f.u64(&mut level);
        self.next_level = Level::from_index(level).unwrap_or_default();
        self.damage.visit_wear(f);
        // En dernier : un ancien point de reprise vaut zéro ici, comme un vol sans météo.
        f.u64(&mut self.weather_steps);
        // De même : sans touche.
        for hits in &mut self.laser {
            let mut n = u64::from(*hits);
            f.u64(&mut n);
            *hits = n.min(MAX_LASER.into()) as u8;
        }
    }

    pub fn damage(&self) -> &Damage {
        &self.damage
    }

    /// Pourquoi cette demande serait ignorée maintenant.
    pub fn refusal(&self, c: &SimCommand) -> Option<DamageRefused> {
        let undescribed = self.config.params.damage.is_none();
        match c {
            SimCommand::Damage(_) | SimCommand::Repair | SimCommand::Mend if self.maybe_armed() => {
                Some(DamageRefused::Armed)
            }
            SimCommand::Damage(level) if *level != Level::Off && undescribed => {
                Some(DamageRefused::Undescribed)
            }
            SimCommand::Repair | SimCommand::Mend if !self.is_still() => {
                Some(DamageRefused::Moving)
            }
            _ => None,
        }
    }

    /// Dernières commandes reçues, de 0 à 1.
    pub fn motor_cmd(&self) -> [f64; 4] {
        self.inputs.motor_cmd
    }

    pub fn is_still(&self) -> bool {
        let s = &self.state;
        s.velocity.length() <= STILL_MPS && s.omega_body(&self.worn).length() <= STILL_RAD_S
    }

    /// Nouveau réglage, suivi à la prochaine réapparition.
    pub fn set_damage(&mut self, level: Level) -> Result<(), DamageRefused> {
        if let Some(why) = self.refusal(&SimCommand::Damage(level)) {
            return Err(why);
        }
        self.next_level = level;
        Ok(())
    }

    /// Remet le drone à neuf sur place.
    pub fn repair(&mut self) -> Result<(), DamageRefused> {
        if let Some(why) = self.refusal(&SimCommand::Repair) {
            return Err(why);
        }
        self.renew(self.damage.level());
        Ok(())
    }

    /// Réparation de terrain, sur place : hélices changées, batterie remise si elle n'est pas
    /// détruite. Bras, moteurs, châssis et éléments gardent leurs dégâts ; la charge ne change pas.
    pub fn mend(&mut self) -> Result<(), DamageRefused> {
        if let Some(why) = self.refusal(&SimCommand::Mend) {
            return Err(why);
        }
        // Batterie remise : le centre de gravité revient à sa place, le drone ne bouge pas.
        let rate = self.state.omega_body(&self.worn);
        let back = self.worn.rotors[0].pos_m;
        self.damage.mend(&self.config.params);
        self.dress();
        let back = DVec3::from_array(back) - DVec3::from_array(self.worn.rotors[0].pos_m);
        self.state.position += self.state.attitude * back;
        self.state.set_omega_body(&self.worn, rate);
        Ok(())
    }

    /// Panne imposée, pour un essai ou une leçon : la pale perd cette fraction, même en vol.
    /// Sans effet si les dégâts sont désactivés.
    pub fn wear_blade(&mut self, rotor: usize, blade: usize, missing: f64) {
        self.damage.set_blade(rotor, blade, missing);
        self.wear();
    }

    /// Panne imposée d'une autre pièce (moteur bloqué, bras rompu, batterie éjectée…), même en
    /// vol. Réglage réaliste seulement.
    pub fn wear_part(&mut self, part: Part, rotor: usize, level: f64) {
        let rate = self.state.omega_body(&self.worn);
        let shift = self
            .damage
            .set_part(&self.config.params, part, rotor, level);
        self.wear();
        if let Some(shift) = shift {
            self.eject(shift, rate);
        }
    }

    /// Batterie partie : même rotation, autour du nouveau centre de gravité.
    fn eject(&mut self, shift: DVec3, rate: DVec3) {
        let s = &mut self.state;
        s.position += s.attitude * shift;
        s.velocity += s.attitude * rate.cross(shift);
        s.set_omega_body(&self.worn, rate);
    }

    /// Touches laser d'une hélice, même en vol et même sans dégâts. Une hélice ou un nombre qui
    /// n'existe pas est ignoré.
    pub fn set_laser(&mut self, rotor: u8, hits: u8) {
        if let Some(to) = self.laser.get_mut(usize::from(rotor))
            && hits <= MAX_LASER
        {
            *to = hits;
            self.wear();
        }
    }

    pub fn laser(&self) -> &[u8; 4] {
        &self.laser
    }

    /// Seul endroit qui écrit `worn` : les chocs, puis le laser par-dessus.
    fn dress(&mut self) {
        self.damage.apply(&self.config.params, &mut self.worn);
        for (r, hits) in self.worn.rotors.iter_mut().zip(self.laser) {
            let p = &mut r.prop;
            for x in [&mut p.kf, &mut p.kq, &mut p.lambda, &mut p.kh, &mut p.km] {
                *x *= LASER[usize::from(hits)];
            }
        }
    }

    /// Drone dans son état actuel. Une pale qui part emporte son moment cinétique : le châssis
    /// garde sa rotation.
    fn wear(&mut self) {
        let rate = self.state.omega_body(&self.worn);
        let before = self.worn.rotors.each_ref().map(|r| r.j_kg_m2);
        self.dress();
        if before != self.worn.rotors.each_ref().map(|r| r.j_kg_m2) {
            self.state.set_omega_body(&self.worn, rate);
        }
    }

    fn renew(&mut self, level: Level) {
        // Batterie éjectée : le centre de gravité revient à sa place, le drone ne bouge pas.
        let rate = self.state.omega_body(&self.worn);
        let back = self.worn.rotors[0].pos_m;
        self.damage.renew(&self.config.params, level);
        self.dress();
        let back = DVec3::from_array(back) - DVec3::from_array(self.worn.rotors[0].pos_m);
        if back != DVec3::ZERO {
            self.state.position += self.state.attitude * back;
            self.state.set_omega_body(&self.worn, rate);
        }
    }

    /// Prudent : vrai dès qu'un moteur tourne ou que l'interrupteur est levé.
    pub fn maybe_armed(&self) -> bool {
        let switch = self.sticks.is_some_and(|c| c[ARM_CHANNEL] > ARMED_ABOVE_US);
        self.inputs.motor_cmd.iter().any(|c| *c > 0.0) || (switch && !self.arm_locked)
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused && self.phase != Phase::Paused {
            self.resume = self.phase;
            self.phase = Phase::Paused;
        } else if !paused && self.phase == Phase::Paused {
            self.phase = self.resume;
            self.motor_age = 0;
        }
    }

    /// Repose le drone au départ, neuf et batterie pleine. Met fin à une pause. Seul en vol, les
    /// mêmes rafales reviennent, demande du joueur ou retour après un choc : c'est un nouvel
    /// essai, à comparer au précédent et au fantôme.
    pub fn reset(&mut self) {
        if self.weather_time == WeatherTime::Own {
            self.weather_steps = 0;
        }
        self.reset_to(self.config.start);
    }

    /// Comme [`Self::reset`], à une autre place, pour cette fois seulement. L'épreuve continue :
    /// le temps de la météo aussi.
    pub fn reset_to(&mut self, start: Pose) {
        self.renew(self.next_level);
        self.place(State::on_ground(
            &self.config.params,
            start.ground,
            start.yaw,
        ));
    }

    /// Remet le drone à plat là où il est, même usure et même batterie. C'est une aide du jeu,
    /// pas une simulation. Faux si le drone est armé, bouge, ou n'a pas la place.
    pub fn upright(&mut self) -> bool {
        self.put_upright(false)
    }

    /// Le pilote va retourner son drone à la main : comme [`Sim::upright`], mais posé à côté, à
    /// un mètre au plus, s'il n'a pas la place là où il est. Hors de toute épreuve chronométrée :
    /// un déplacement y changerait le tour.
    pub fn turn_over(&mut self) -> bool {
        self.put_upright(true)
    }

    fn put_upright(&mut self, near: bool) -> bool {
        let Some(pose) = self.room(near) else {
            return false;
        };
        let mut state = State::on_ground(&self.worn, pose.ground, pose.yaw);
        state.battery = self.state.battery;
        self.place(state);
        true
    }

    /// Pourquoi le drone ne peut pas être retourné maintenant. `None` : [`Sim::turn_over`] si
    /// `near`, sinon [`Sim::upright`], réussira.
    pub fn upright_refusal(&self, near: bool) -> Option<DamageRefused> {
        if self.phase == Phase::Paused {
            Some(DamageRefused::Paused)
        } else if self.phase != Phase::Flying {
            Some(DamageRefused::Settling)
        } else if self.maybe_armed() {
            Some(DamageRefused::Armed)
        } else if !self.is_still() {
            Some(DamageRefused::Moving)
        } else if self.room(near).is_none() {
            Some(DamageRefused::NoRoom)
        } else {
            None
        }
    }

    /// Où poser le drone à plat sans rien toucher : sous lui d'abord ; sinon, si `near`, à côté,
    /// au plus près et à un mètre au plus, comme le pilote qui le ramasse. Jamais derrière un
    /// obstacle.
    fn room(&self, near: bool) -> Option<Pose> {
        if self.phase != Phase::Flying || self.maybe_armed() || !self.is_still() {
            return None;
        }
        let points = contact_points(&self.worn).map(DVec3::length);
        let radius = points.fold(0.0, f64::max);
        let (world, center) = (&self.config.world, self.state.position);
        let ahead = self.state.attitude * DVec3::X;
        let yaw = ahead.y.atan2(ahead.x);
        // Vu du centre du drone : ni à travers un mur, ni au-dessus d'une étagère.
        let spot = |aside: DVec3| {
            let from = center + aside;
            if aside != DVec3::ZERO && world.ray(center, from).is_some() {
                return None;
            }
            let down = world.ray(from, from - DVec3::Z * (radius + ROOM_M))?;
            let ground = from - DVec3::Z * down;
            // La sphère du drone, posée là : large, donc prudente.
            let sphere = ground + DVec3::Z * (radius + ROOM_M);
            world
                .is_clear(sphere, radius)
                .then_some(Pose { ground, yaw })
        };
        let around = NEAR_STEPS.iter().flat_map(|far| {
            (0..8).map(move |k| {
                let turn = yaw + std::f64::consts::FRAC_PI_4 * f64::from(k);
                DVec3::new(turn.cos(), turn.sin(), 0.0) * *far
            })
        });
        let around = around.filter(|_| near);
        std::iter::once(DVec3::ZERO).chain(around).find_map(spot)
    }

    /// Montre à Betaflight la rotation vers cet état, puis attend son estimation.
    fn place(&mut self, state: State) {
        let [w, x, y, z] = self.last_fdm.attitude_wxyz;
        let from = DQuat::from_xyzw(x, y, z, w);
        self.state = state;
        let delta = from.inverse() * self.state.attitude;
        // Le plus court des deux chemins.
        let delta = if delta.w < 0.0 { -delta } else { delta };
        self.respawn = Respawn {
            step: 0,
            from,
            turn: delta.to_scaled_axis(),
        };
        self.inputs.motor_cmd = [0.0; 4];
        self.arm_locked = true;
        // Avant sa première réponse, Betaflight n'a pas d'estimation à recaler.
        if self.phase != Phase::Starting {
            self.phase = Phase::Respawning;
        }
    }

    /// Betaflight vient d'être relancé : drone posé, attente de sa première réponse.
    pub fn flight_controller_restarted(&mut self) {
        self.phase = Phase::Starting;
        self.reset();
    }

    pub fn set_environment(
        &mut self,
        env: Environment,
        wind: DVec3,
    ) -> Result<(), EnvironmentRefused> {
        if self.maybe_armed() {
            return Err(EnvironmentRefused::Armed);
        }
        if !env.is_valid(wind) {
            return Err(EnvironmentRefused::Impossible);
        }
        self.impose_environment(env, wind);
        Ok(())
    }

    /// Sans contrôle de l'armement : au début d'un rejeu seulement.
    pub(crate) fn impose_environment(&mut self, env: Environment, wind: DVec3) {
        self.base = (env, wind);
        self.impose_weather(None);
    }

    /// Change de météo et remet son temps à zéro. `None` : retour au vent uniforme.
    pub fn set_weather(&mut self, w: Option<Arc<Weather>>) -> Result<(), EnvironmentRefused> {
        if self.maybe_armed() {
            return Err(EnvironmentRefused::Armed);
        }
        self.impose_weather(w);
        Ok(())
    }

    /// Sans contrôle de l'armement : au départ.
    pub(crate) fn impose_weather(&mut self, w: Option<Arc<Weather>>) {
        let (env, wind) = &self.base;
        self.inputs.env.clone_from(env);
        self.inputs.wind = [*wind; 5];
        // Un autre monde garde son air.
        if let Some((rho, sound_speed)) = w.as_ref().and_then(|w| w.air())
            && *env == Environment::default()
        {
            (self.inputs.env.rho, self.inputs.env.sound_speed) = (rho, sound_speed);
        }
        (self.weather, self.weather_steps) = (w, 0);
    }

    /// Vent de la météo à chaque hélice et sur le châssis, gardé pendant tout le pas.
    fn blow(&mut self) {
        // Position illisible : aucun vent à lire, et le noyau arrête ce pas.
        let Some(w) = self.weather.as_ref().filter(|_| self.state.is_finite()) else {
            return;
        };
        let (s, p) = (&self.state, &self.worn);
        let rotor = |i: usize| p.rotors[i].pos_m;
        let places = [rotor(0), rotor(1), rotor(2), rotor(3), p.body.cop_m];
        self.inputs.wind = places.map(|r| {
            let at = s.position + s.attitude * DVec3::from_array(r);
            w.wind(self.weather_steps, at)
        });
        if self.phase == Phase::Flying || self.weather_time == WeatherTime::Shared {
            self.weather_steps += 1;
        }
    }

    /// Au début d'une partie. Sans effet sur un vol d'avant ces règles.
    pub(crate) fn enter(&mut self, game: Option<&GameSetup>) {
        if game.is_some_and(GameSetup::has_rivals) && self.weather_time == WeatherTime::Own {
            self.weather_time = WeatherTime::Shared;
        }
        if let Some(feet) = game.and_then(GameSetup::person)
            && std::mem::take(&mut self.wants_person)
        {
            self.config.world = self.config.world.with_person(feet);
        }
    }

    /// Un pas de 1 ms.
    pub fn advance(&mut self, input: &TickInput) -> TickOutput {
        self.steps += 1;
        self.receive(input);
        let mut shocks = Shocks::default();
        let mut unstable = false;
        let turning = self.phase == Phase::Respawning && self.respawn.step <= TURN_STEPS;
        // Le drone ne vole pas, ses adversaires si.
        if self.weather_time == WeatherTime::Shared
            && self.weather.is_some()
            && (turning || self.phase == Phase::Frozen)
        {
            self.weather_steps += 1;
        }
        match self.phase {
            Phase::Paused | Phase::Frozen => {
                let probe = self.phase == Phase::Frozen && self.steps.is_multiple_of(PROBE_STEPS);
                self.time_ns += if probe { STEP_NS } else { 1 };
                self.last_fdm.time_s = self.time_s();
            }
            Phase::Respawning if turning => {
                self.time_ns += STEP_NS;
                self.last_fdm = self.turning_fdm();
            }
            _ => {
                self.time_ns += STEP_NS;
                let done = self.simulate();
                let frame = self.sensors.sample(&self.state, self.inputs.env.gravity);
                let fdm = to_fdm(&frame, self.time_ns);
                if let Some(done) = done
                    && fdm.is_finite()
                {
                    (shocks, self.last_fdm) = (done, fdm);
                } else {
                    unstable = true;
                    self.reset();
                    self.last_fdm = self.turning_fdm();
                }
            }
        }
        TickOutput {
            fdm: self.last_fdm,
            rc: self.channels(input),
            impact: shocks.strongest,
            impulse: shocks.impulse,
            damage: shocks.damage,
            unstable,
        }
    }

    /// Prend en compte ce qui arrive, et change de phase s'il le faut.
    fn receive(&mut self, input: &TickInput) {
        if self.phase == Phase::Paused {
            return;
        }
        self.sticks = input.rc;
        let switch_down = |c: [u16; 16]| c[ARM_CHANNEL] <= ARMED_ABOVE_US;
        if input.rc.is_some_and(switch_down) {
            self.arm_locked = false;
        }
        if self.phase == Phase::Respawning {
            // Un interrupteur levé trop tôt devra repasser en bas.
            self.arm_locked |= !input.rc.is_some_and(switch_down);
            self.respawn.step = self.respawn.step.saturating_add(1);
            let k = self.respawn.step;
            let level = input.estimated_tilt.is_some_and(|t| t < LEVEL_RAD);
            if (level && k > FRESH_AFTER_STEPS) || k > SETTLE_LIMIT_STEPS {
                self.phase = Phase::Flying;
                self.motor_age = 0;
            }
            return;
        }
        if let Some(cmd) = input.motors {
            self.inputs.motor_cmd = cmd.map(f64::from);
            self.motor_age = 0;
            self.phase = Phase::Flying;
        } else {
            self.motor_age = self.motor_age.saturating_add(1);
            if self.phase == Phase::Flying && self.motor_age > HOLD_STEPS {
                self.phase = Phase::Frozen;
            }
        }
    }

    /// `None` dès que l'état n'est plus fait de nombres finis.
    fn simulate(&mut self) -> Option<Shocks> {
        self.blow();
        let mut shocks = Shocks::default();
        let fragile = self.damage.is_on();
        let c = &self.config;
        for _ in 0..SUBSTEPS {
            let (s, i, dt) = (&mut self.state, &self.inputs, SUBSTEP_S);
            let report = if self.damage.level() == Level::Realistic {
                let (touches, faults) = (&mut self.touches, self.damage.faults_mut());
                step_faulty(s, &self.worn, i, &c.world, dt, touches, faults)
            } else if fragile {
                step_touching(s, &self.worn, i, &c.world, dt, &mut self.touches)
            } else {
                step(s, &self.worn, i, &c.world, dt)
            };
            if !self.state.is_finite() {
                return None;
            }
            if fragile {
                self.damage.absorb(&c.params, &self.touches);
            }
            shocks.impulse += report.impulse;
            self.sensors.accumulate(&self.worn, &self.state, SUBSTEP_S);
            if let Some(i) = report.impact
                && shocks.strongest.is_none_or(|s| i.impulse > s.impulse)
            {
                shocks.strongest = Some(i);
            }
        }
        if fragile {
            let done = self.damage.finish_step(&c.params, &self.state.omega);
            shocks.damage = done.changes;
            // L'obstacle qui arrête une pale freine le rotor et tire sur le drone.
            for (rotor, strike) in done.strikes.iter().enumerate() {
                brake_rotor(
                    &mut self.state,
                    &self.worn,
                    rotor,
                    strike.energy,
                    strike.point,
                );
            }
            if done.any() {
                let rate = self.state.omega_body(&self.worn);
                self.wear();
                if let Some(shift) = done.shift {
                    self.eject(shift, rate);
                }
            }
        }
        Some(shocks)
    }

    /// Capteurs d'un drone qui tourne sur place vers sa position de départ.
    fn turning_fdm(&mut self) -> Fdm {
        let r = self.respawn;
        let done = f64::from(r.step) / f64::from(TURN_STEPS);
        let attitude = r.from * DQuat::from_scaled_axis(r.turn * done);
        let mut shown = self.state;
        shown.attitude = attitude;
        shown.angular_momentum = DVec3::ZERO;
        let duration = f64::from(TURN_STEPS) * 1e-3;
        shown.specific_force = attitude.inverse() * DVec3::Z * self.inputs.env.gravity;
        shown.set_omega_body(&self.config.params, r.turn / duration);
        self.sensors.settle(&self.config.params, &shown);
        to_fdm(
            &self.sensors.sample(&shown, self.inputs.env.gravity),
            self.time_ns,
        )
    }

    /// Derniers manches reçus. `TickOutput::rc` n'en donne qu'un pas sur deux.
    pub(crate) fn sticks(&self) -> Option<[u16; 16]> {
        self.sticks
    }

    fn channels(&self, input: &TickInput) -> Option<[u16; 16]> {
        // Radio débranchée, même en pause : plus rien, Betaflight passe en sécurité. Mais une
        // réapparition désarme d'abord : sinon le drone reposé garderait ses moteurs en marche.
        if input.rc.is_none() {
            let send = self.phase == Phase::Respawning && self.steps.is_multiple_of(RC_EVERY);
            return send.then_some(DISARMED);
        }
        let mut c = self
            .sticks
            .filter(|_| self.steps.is_multiple_of(RC_EVERY))?;
        if self.arm_locked {
            c[ARM_CHANNEL] = 1000;
        }
        Some(c)
    }
}

fn to_fdm(f: &SensorFrame, time_ns: u64) -> Fdm {
    let q = f.attitude;
    Fdm {
        time_s: time_ns as f64 * 1e-9,
        gyro: f.gyro.to_array(),
        specific_force: f.specific_force.to_array(),
        attitude_wxyz: [q.w, q.x, q.y, q.z],
        velocity: f.velocity.to_array(),
        position: f.position.to_array(),
    }
}
