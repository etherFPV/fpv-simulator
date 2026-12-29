//! La session vue par l'appelant : préparation, vol, événements.
use crate::catalog::{self, DsCatalog, World as OtherWorld};
use crate::damage::{self, SMALL_ANGLE};
use crate::duel::{self, Match};
use crate::game::{Aim, Board, describe};
use crate::input::Input;
use crate::race::{Choice, Rivals, Wind};
use crate::types::*;
use crate::wind::Wind as MapWind;
use drone_bf_link::{EepromStore, Network, Priority, Saved, SitlPaths};
use drone_core::{Environment, World, contact_points};
use drone_course::{Course, map_hash};
use drone_params::DroneParams;
use drone_pilot::versus::MAX_RIVALS;
use drone_pilot::wind::house_is_closed;
use drone_power::BatteryAlert;
use drone_radio::{ArmBlock, Owner, OwnerRefusal, RadioStatus, ResumeBlock};
use drone_rules::DuelMode;
use drone_runtime::{
    Best, DamageRefused, EnvironmentRefused, Event, EventKind, GameEvent, GameSetup, Kind, Labels,
    Lesson, LessonEvent, LessonStep, Level, Note, Outcome, Part, Phase, Place, Play, Pose,
    ProfileSetup, Record, RecordNews, Saving, Session, SessionConfig, Shape, SimConfig, Start,
    Text, Verdict, body, check_air,
};
use dscol::Scene;
use glam::DVec3;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use weather::{Fall, Planet, Scenario, Setup, Weather};

pub enum Failure {
    Argument(&'static str),
    State(&'static str),
    Failed(String),
    /// Course refusée, avec son code `DS_ERROR_RACE_*`.
    Race(i32, String),
    /// Autre refus que le jeu traduit d'après son code.
    Known(i32, String),
}

impl Failure {
    pub fn explain(self) -> (i32, String) {
        match self {
            Self::Argument(t) => (DS_ERROR_ARGUMENT, t.into()),
            Self::State(t) => (DS_ERROR_STATE, t.into()),
            Self::Failed(t) => (DS_ERROR_FAILED, t),
            Self::Race(code, t) | Self::Known(code, t) => (code, t),
        }
    }
}

struct Map {
    world: World,
    id: [u8; 32],
    course: Option<Course>,
    /// Rectangle du décor vu de dessus ; `None` : sol sans fin.
    footprint: Option<[[f64; 2]; 2]>,
    /// Plus bas, le drone est sorti de la carte et tomberait sans fin.
    bottom_z: f64,
    /// Gardé pour le vent autour des obstacles. `None` : sol plat.
    scene: Option<Arc<Scene>>,
    /// Le départ est dans une maison fermée.
    closed: bool,
}

impl Map {
    /// Altitude du départ.
    fn ground_z(&self) -> f64 {
        let course = self.course.as_ref();
        course.map_or(0.0, |c| c.start.position_m[2])
    }
}

/// Sous tout le décor, creux et caves compris [Supposé].
const BELOW_M: f64 = 1.0;
const RETURNED: &str = "Sorti de la carte : revenu au départ. \
                        Baisser puis relever l'interrupteur pour armer";

fn bottom_z(scene: &Scene) -> f64 {
    let all = scene.instances.iter().flat_map(|i| {
        let mesh = &scene.meshes[i.mesh as usize];
        mesh.vertices.iter().map(|v| i.place(v.map(f64::from))[2])
    });
    // Que des câbles : aucune limite connue, donc aucun retour.
    all.reduce(f64::min)
        .map_or(f64::NEG_INFINITY, |z| z - BELOW_M)
}

/// Une session de jeu, avec un seul drone dans cette version.
pub struct DsSession {
    /// Avant `input` : le vol s'arrête avant la radio.
    flight: Option<Session>,
    input: Input,
    vehicle: Option<DroneParams>,
    /// Réglages Betaflight livrés avec le drone, s'il vient d'un catalogue.
    settings: Option<String>,
    /// Identifiant du catalogue, s'il en vient.
    drone_id: String,
    profile: Option<(PathBuf, String)>,
    /// Style et ambiance, notés avec un record.
    view: [Option<String>; 2],
    /// Nom donné à la carte qui a cette empreinte.
    map_name: Option<([u8; 32], String)>,
    env: Environment,
    wind: DVec3,
    /// Monde du catalogue ; `None` : la Terre, ou le milieu de `set_environment`.
    planet: Option<Planet>,
    /// Remplacer les réglages gardés pour ce monde par son préréglage.
    new_settings: bool,
    weather: MapWind,
    /// Météo prête en vol, à faire souffler dès que le drone est au sol ; et si c'est demandé.
    next_weather: Option<(Arc<Weather>, bool)>,
    /// Identifiant du catalogue, si elle en vient : un adversaire l'y relit.
    pub weather_id: Option<String>,
    damage: Level,
    map: Map,
    map_loaded: bool,
    /// Betaflight vole sans isolement : à redire une fois en vol, où le message reste affiché.
    open_network: Option<String>,
    /// Retour au départ demandé, pas encore vu.
    returning: bool,
    play: Option<Play>,
    /// Plus grand rayon permis par ce mode, sur une carte faite pour un drone.
    limit_m: Option<f64>,
    /// À dire à l'élève après son dernier essai.
    advice: Option<Text>,
    board: Board,
    opponents: Vec<Choice>,
    race: Option<Rivals>,
    /// Règles choisies à la place d'un mode, puis la partie lancée.
    duel: Option<Arc<DuelMode>>,
    bench: bool,
    fight: Option<Match>,
    events_lost: u64,
    loading: Option<(u32, JoinHandle<Result<Map, String>>)>,
    requests: u32,
    events: VecDeque<DsEvent>,
    error: String,
}

/// Suit `f` et garde l'explication d'un échec.
pub fn attempt(s: &mut DsSession, f: impl FnOnce(&mut DsSession) -> Result<(), Failure>) -> i32 {
    let (code, text) = match catch_unwind(AssertUnwindSafe(|| f(s))) {
        Ok(Ok(())) => return DS_OK,
        Ok(Err(failure)) => failure.explain(),
        Err(_) => (
            DS_ERROR_INTERNAL,
            "Erreur interne du simulateur : relancez le vol".into(),
        ),
    };
    s.error = text;
    code
}

impl DsSession {
    pub fn new(calibrations: Option<PathBuf>) -> Self {
        Self {
            flight: None,
            input: Input::new(calibrations),
            vehicle: None,
            settings: None,
            drone_id: String::new(),
            profile: None,
            view: [None, None],
            map_name: None,
            env: Environment::default(),
            wind: DVec3::ZERO,
            planet: None,
            new_settings: false,
            weather: MapWind::default(),
            next_weather: None,
            weather_id: None,
            damage: Level::Off,
            map: Map {
                world: World::flat(0.0),
                id: map_hash(&[], &[]),
                course: None,
                footprint: None,
                bottom_z: f64::NEG_INFINITY,
                scene: None,
                closed: false,
            },
            map_loaded: false,
            open_network: None,
            returning: false,
            play: None,
            limit_m: None,
            advice: None,
            board: Board::default(),
            opponents: vec![],
            race: None,
            duel: None,
            bench: false,
            fight: None,
            events_lost: 0,
            loading: None,
            requests: 0,
            events: VecDeque::new(),
            error: String::new(),
        }
    }

    pub fn error(&self) -> &str {
        &self.error
    }

    fn preparing(&self) -> Result<(), Failure> {
        if self.flight.is_some() {
            return Err(Failure::State("Le vol a déjà commencé"));
        }
        if self.loading.is_some() {
            return Err(Failure::State("Le décor se charge encore"));
        }
        Ok(())
    }

    fn flight(&mut self) -> Result<&mut Session, Failure> {
        self.flight
            .as_mut()
            .ok_or(Failure::State("Le vol n'a pas commencé"))
    }

    pub fn set_vehicle(&mut self, toml: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        let text = str::from_utf8(toml).map_err(|e| Failure::Failed(e.to_string()))?;
        let params = DroneParams::from_toml(text).map_err(|e| Failure::Failed(e.to_string()))?;
        if self.planet.is_some() {
            return Err(Failure::State("Le monde choisi impose son drone"));
        }
        fits(&params, &self.env)?;
        self.vehicle = Some(params);
        self.opponents.clear();
        self.settings = None;
        self.drone_id.clear();
        Ok(())
    }

    pub fn choose_vehicle(&mut self, catalog: &DsCatalog, id: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        if self.planet.is_some() {
            let id = catalog::resolve(id)?;
            return check_same(&self.drone_id, id.as_str());
        }
        let drone = catalog.drone(id)?;
        fits(&drone.params, &self.env)?;
        self.opponents.clear();
        self.vehicle = Some(drone.params);
        self.settings = Some(drone.settings);
        self.drone_id = catalog::resolve(id)?.to_string();
        Ok(())
    }

    pub fn load_world(&mut self, catalog: &DsCatalog, id: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        let world = catalog.world(id)?;
        if let Some(asked) = self.weather.asked() {
            check_wind(&world.planet, &asked.scenario)?;
        }
        if let Some(play) = &self.play {
            check_play(&world.planet, play)?;
        }
        self.vehicle = Some(world.drone.params);
        self.settings = Some(world.drone.settings);
        self.drone_id = world.drone_id.to_string();
        self.env = world.env;
        self.wind = DVec3::ZERO;
        self.planet = Some(world.planet);
        self.new_settings = false;
        Ok(())
    }

    /// Le prochain départ reprend le préréglage du monde choisi.
    pub fn reset_world_settings(&mut self) -> Result<(), Failure> {
        self.preparing()?;
        if self.planet.is_none() {
            return Err(Failure::State("Sur Terre, aucun préréglage de monde"));
        }
        self.new_settings = true;
        Ok(())
    }

    /// Retour sur Terre, même depuis l'air de `set_environment`. Sans effet si on y est déjà.
    pub fn leave_world(&mut self) -> Result<(), Failure> {
        self.preparing()?;
        if self.planet.take().is_some() || self.env != Environment::default() {
            self.vehicle = None;
            self.settings = None;
            self.drone_id.clear();
            self.env = Environment::default();
            self.wind = DVec3::ZERO;
        }
        Ok(())
    }

    pub fn world(&self) -> Result<DsWorld, Failure> {
        let p = self.planet.as_ref();
        let p = p.ok_or(Failure::State("Aucun autre monde choisi : la Terre"))?;
        Ok(DsWorld {
            gravity: p.gravity_mps2,
            rho: p.rho_kg_m3,
            sound_speed: p.sound_speed_mps,
            wind_max_mps: p.wind_max_mps,
            start_height_m: p.start_height_m,
            drone: text(&self.drone_id),
            sky: text(&p.sky),
            about_fr: text(&p.about.fr),
            about_en: text(&p.about.en),
        })
    }

    pub fn load_map(
        &mut self,
        dscol: &[u8],
        course: &[u8],
        expected: Option<&[u8; 32]>,
    ) -> Result<u32, Failure> {
        self.preparing()?;
        let expected = expected.copied();
        let (dscol, course) = (dscol.to_vec(), course.to_vec());
        let thread = std::thread::Builder::new()
            .name("decor".into())
            .spawn(move || load(&dscol, &course, expected))
            .map_err(|e| Failure::Failed(e.to_string()))?;
        self.requests += 1;
        self.opponents.clear();
        (self.play, self.duel) = (None, None);
        self.loading = Some((self.requests, thread));
        Ok(self.requests)
    }

    pub fn load_mode(&mut self, catalog: &DsCatalog, id: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        if !self.map_loaded {
            return Err(Failure::State("Choisir le décor avant le mode"));
        }
        if let Some(mode) = catalog.duel(id)? {
            if catalog.map_hash(mode.map.as_str().as_bytes())? != self.map.id {
                let why = format!("Ce duel se vole sur {}", mode.map);
                return Err(Failure::Failed(why));
            }
            catalog::known_to_rivals(mode.id.as_str().as_bytes())?;
            (self.play, self.duel) = (None, Some(Arc::new(mode)));
            self.advice = None;
            self.opponents.clear();
            return Ok(());
        }
        let play = catalog.play(id)?;
        let course = self.map.course.as_ref();
        let (passes, finish) = course.map_or((0, 0), |c| (c.passes.len(), c.finish));
        match &play {
            Play::Mode(m) => {
                let accepted = m.accepts(passes);
                accepted.map_err(|e| Failure::Failed(e.to_string()))?;
            }
            // Ses distances partent du départ de sa carte.
            Play::Lesson(l) if catalog.map_hash(l.map.as_str().as_bytes())? != self.map.id => {
                let why = format!("Cette leçon se vole sur {}", l.map);
                return Err(Failure::Known(DS_ERROR_LESSON, why));
            }
            Play::Lesson(_) => {}
        }
        if let Some(planet) = &self.planet {
            check_play(planet, &play)?;
        }
        self.limit_m = match &play {
            Play::Mode(m) if m.kind != Kind::Free => catalog.race_limit_of(&self.map.id),
            _ => None,
        };
        self.board = Board::new(passes, finish);
        (self.play, self.duel) = (Some(play), None);
        self.advice = None;
        self.opponents.clear();
        Ok(())
    }

    pub fn add_opponent(&mut self, catalog: &DsCatalog, choice: Choice) -> Result<(), Failure> {
        self.preparing()?;
        let dueling = self.duel.is_some();
        if self.versus().is_none() && !dueling {
            let why = "Choisir un mode contre l'ordinateur avant les adversaires";
            return Err(Failure::State(why));
        }
        if dueling && !self.opponents.is_empty() {
            return Err(Failure::Argument("Un seul adversaire en duel"));
        }
        if self.opponents.len() == MAX_RIVALS {
            return Err(Failure::Argument("Trois adversaires au plus"));
        }
        duel::cone(choice.cone)?;
        let drone = self.vehicle.as_ref().filter(|_| !self.drone_id.is_empty());
        let drone = drone.ok_or(Failure::State("Choisir un drone du catalogue d'abord"))?;
        catalog::known_to_rivals(self.drone_id.as_bytes())?;
        choice.check(catalog, (!dueling).then_some(drone), &self.map.id)?;
        self.opponents.push(choice);
        Ok(())
    }

    /// Passages d'un tour et tours à finir, dans une course contre l'ordinateur.
    fn versus(&self) -> Option<(u32, u32)> {
        let Some(Play::Mode(m)) = &self.play else {
            return None;
        };
        let passes = self.map.course.as_ref()?.passes.len() as u32;
        (m.kind == Kind::Versus).then_some((passes, m.laps))
    }

    pub fn race(&mut self, delay_s: f64) -> Result<DsRace, Failure> {
        check_delay(delay_s)?;
        let race = self.race.as_ref();
        Ok(race
            .ok_or(Failure::State("Aucune course contre l'ordinateur"))?
            .view(delay_s))
    }

    pub fn duel(&mut self, delay_s: f64) -> Result<DsDuel, Failure> {
        check_delay(delay_s)?;
        let me = self.flight()?.sample(delay_s);
        let fight = self.fight.as_mut().ok_or(Failure::State("Aucun duel"))?;
        Ok(fight.view(&me, delay_s))
    }

    fn dueling(&self) -> bool {
        self.fight.as_ref().is_some_and(Match::is_running)
    }

    /// Demandé par le joueur. En duel, l'arbitre décide.
    pub fn restart(&mut self) -> Result<(), Failure> {
        match &mut self.fight {
            Some(fight) if fight.is_running() => fight.ask(),
            _ => self.reset(),
        }
    }

    /// Relancer repose le drone : en duel, ce serait repartir sans attente ni réapparition comptée.
    pub fn relaunch(&mut self) -> Result<(), Failure> {
        if self.dueling() {
            let why = "Betaflight ne se relance pas pendant un duel : quitte la partie";
            return Err(Failure::State(why));
        }
        self.order(Session::relaunch)
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), Failure> {
        self.order(|f| f.set_paused(paused))?;
        if let Some(race) = &mut self.race {
            race.set_paused(paused);
        }
        Ok(())
    }

    pub fn open_profile(&mut self, root: PathBuf, id: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        let id = String::from_utf8_lossy(id);
        content_id::check_part(&id)
            .map_err(|e| Failure::Failed(format!("Profil « {id} » refusé : {e}")))?;
        self.profile = Some((root, id.into_owned()));
        Ok(())
    }

    pub fn note_map(&mut self, id: &[u8]) -> Result<(), Failure> {
        self.preparing()?;
        let name = crate::catalog::resolve(id)?.to_string();
        self.map_name = Some((self.map.id, name));
        Ok(())
    }

    pub fn note_view(&mut self, names: [&[u8]; 2]) -> Result<(), Failure> {
        self.preparing()?;
        let mut view = [None, None];
        for (out, name) in view.iter_mut().zip(names) {
            let name = String::from_utf8_lossy(name);
            content_id::check_part(&name)
                .map_err(|e| Failure::Failed(format!("Aspect « {name} » refusé : {e}")))?;
            *out = Some(name.into_owned());
        }
        self.view = view;
        Ok(())
    }

    /// Où garder les records de ce vol, et ce qui se note avec eux.
    fn profile_setup(&self) -> Option<ProfileSetup> {
        self.profile.clone().map(|(root, id)| ProfileSetup {
            root,
            id,
            labels: Labels {
                mode: self
                    .play
                    .as_ref()
                    .map_or(String::new(), |p| p.id().to_string()),
                // Le nom d'une carte remplacée depuis ne sert plus.
                map: match &self.map_name {
                    Some((id, name)) if *id == self.map.id => name.clone(),
                    _ => String::new(),
                },
                drone: self.drone_id.clone(),
                style: self.view[0].clone(),
                look: self.view[1].clone(),
                ..Labels::default()
            },
        })
    }

    pub fn game_command(&mut self, command: u32) -> Result<(), Failure> {
        if command != DS_COMMAND_RESTART {
            return Err(Failure::Argument("Commande de jeu inconnue"));
        }
        self.flight()?;
        if self.play.is_none() && self.fight.is_none() {
            return Err(NO_MODE);
        }
        self.restart()
    }

    pub fn game(&mut self, delay_s: f64) -> Result<DsGameState, Failure> {
        check_delay(delay_s)?;
        let shown = matches!(&self.play, Some(Play::Mode(m)) if m.ghost);
        let lesson = self.play.as_ref().and_then(Play::lesson);
        let lesson_steps = lesson.map_or(0, |l| l.steps.len() as u32);
        let f = self.flight()?;
        let pose = f.sample(delay_s);
        let now = pose.game_ns;
        let v = f.snapshot().game.ok_or(NO_MODE)?;
        let ghost = if shown { f.ghost(&pose) } else { None };
        let records = f.records().unwrap_or_default();
        let ns = |r: &Option<Arc<Record>>| r.as_ref().map_or(0, |r| r.ns);
        let (at, q) = ghost.unwrap_or_default();
        let b = &self.board;
        Ok(DsGameState {
            kind: match v.kind {
                Kind::Free => DS_MODE_FREE,
                Kind::Race => DS_MODE_RACE,
                Kind::Lesson => DS_MODE_LESSON,
                Kind::Versus => DS_MODE_VERSUS,
            },
            ready: v.ready.into(),
            lap_running: v.lap_start_ns.is_some().into(),
            laps: v.laps,
            // Juste après la ligne, la pose montrée peut encore être avant.
            lap_ns: v.lap_start_ns.map_or(0, |start| now.saturating_sub(start)),
            last_lap_ns: b.last_ns,
            best_lap_ns: b.best_ns,
            best_three_ns: b.best_three_ns,
            delta_ns: b.delta_ns.unwrap_or(0),
            has_delta: b.delta_ns.is_some().into(),
            next_gate: v.next.map_or(u32::MAX, |n| n.0),
            next_forward: v.next.is_some_and(|n| n.1).into(),
            unranked: v.unranked.0,
            crashes: v.crashes,
            worst_pass: b.worst.unwrap_or(u32::MAX),
            place: match v.place {
                Place::Inside => DS_PLACE_INSIDE,
                Place::NearEdge => DS_PLACE_NEAR_EDGE,
                Place::Outside => DS_PLACE_OUTSIDE,
            },
            assisted: v.assisted.into(),
            flight_s: v.flight_ns as f64 * 1e-9,
            max_speed_mps: v.max_speed_mps,
            record_lap_ns: ns(&records.lap),
            record_three_ns: ns(&records.three_laps),
            ghost_position_m: at.to_array(),
            ghost_attitude_wxyz: [q.w, q.x, q.y, q.z],
            has_ghost: ghost.is_some().into(),
            saved: match records.saving {
                Saving::Nothing => DS_SAVED_NOTHING,
                Saving::Pending => DS_SAVED_PENDING,
                Saving::Written => DS_SAVED_WRITTEN,
                Saving::Failed => DS_SAVED_FAILED,
            },
            lesson_step: v.lesson.and_then(|l| l.step).unwrap_or(u32::MAX),
            lesson_steps,
            wrong_flight: v.lesson.is_some_and(|l| l.wrong_flight).into(),
            lesson_refused: v.lesson.map_or(0, |l| l.refused.0),
            lesson_land: v.lesson.is_some_and(|l| l.land_first).into(),
            reserved: 0,
        })
    }

    /// Textes venus de la leçon : le jeu n'en écrit aucun.
    pub fn game_text(&mut self, what: u32) -> Result<DsText, Failure> {
        if !matches!(what, DS_TEXT_STEP | DS_TEXT_ADVICE) {
            return Err(Failure::Argument("Texte de jeu inconnu"));
        }
        let (_, step) = self.lesson_step()?;
        Ok(if what == DS_TEXT_STEP {
            both(&step.text)
        } else {
            self.advice.as_ref().map_or(both(&Text::default()), both)
        })
    }

    /// Étape en cours, ou la première.
    fn lesson_step(&mut self) -> Result<(&Lesson, &LessonStep), Failure> {
        let view = self.flight()?.snapshot().game.and_then(|v| v.lesson);
        let lesson = self.play.as_ref().and_then(Play::lesson);
        let lesson = lesson.ok_or(Failure::State("Ce n'est pas une leçon"))?;
        let step = view.and_then(|v| v.step).unwrap_or(0);
        Ok((lesson, &lesson.steps[step as usize]))
    }

    pub fn lesson_zone(&mut self) -> Result<DsLessonZone, Failure> {
        let (lesson, step) = self.lesson_step()?;
        let aim = step.aim(&lesson.zones);
        let course = self.map.course.as_ref();
        let start = course.map_or(DVec3::ZERO, |c| c.start.position_m.into());
        Ok(zone_on_map(aim, start))
    }

    pub fn lesson_person(&mut self) -> Result<DsLessonZone, Failure> {
        let (lesson, _) = self.lesson_step()?;
        // Un point : demi-côtés nuls.
        let aim = lesson.person_m.map(|p| {
            (
                p,
                Shape::Box {
                    half_m: DVec3::ZERO,
                },
            )
        });
        let course = self.map.course.as_ref();
        let start = course.map_or(DVec3::ZERO, |c| c.start.position_m.into());
        Ok(zone_on_map(aim, start))
    }

    pub fn set_environment(&mut self, e: &DsEnvironment) -> Result<(), Failure> {
        if self.planet.is_some() {
            return Err(Failure::State("Le monde choisi impose son air"));
        }
        let wind = DVec3::from_array(e.wind_mps);
        let env = Environment {
            gravity: e.gravity,
            rho: e.rho,
            sound_speed: e.sound_speed,
            battery_r_factor: e.battery_r_factor,
            thin_air_factor: e.thin_air_factor,
            mach_curve: None,
        };
        if !env.is_valid(wind) {
            return Err(Failure::Argument("Milieu impossible"));
        }
        self.no_race()?;
        // Avant le départ, `start` vérifie : le drone peut encore changer.
        if let (Some(_), Some(params)) = (&self.flight, &self.vehicle) {
            fits(params, &env)?;
            self.disarmed()?;
            // Le vol d'abord : une demande perdue ne change rien ici non plus.
            let air = env.clone();
            self.order(|f| f.set_environment(air, wind))?;
        }
        self.env = env;
        self.wind = wind;
        self.weather.ask(None, None)?;
        self.next_weather = None;
        self.weather_id = None;
        self.board.clear();
        Ok(())
    }

    /// La simulation refuserait un autre air ou une autre météo, sans que la session le sache.
    fn disarmed(&mut self) -> Result<(), Failure> {
        if self
            .flight
            .as_mut()
            .is_some_and(|f| f.snapshot().maybe_armed)
        {
            return Err(Failure::Failed(EnvironmentRefused::Armed.to_string()));
        }
        Ok(())
    }

    pub fn start(
        &mut self,
        elf: PathBuf,
        settings: Option<PathBuf>,
        workdir: PathBuf,
        seed: u64,
    ) -> Result<(), Failure> {
        self.preparing()?;
        let params = self
            .vehicle
            .clone()
            .ok_or(Failure::State("Aucun drone choisi"))?;
        if self.bench && (self.play.is_some() || self.duel.is_some() || !self.opponents.is_empty())
        {
            return Err(Failure::State("L'établi se fait seul, sans mode de jeu"));
        }
        // `set_environment` a pu changer l'air après le choix du drone.
        fits(&params, &self.env)?;
        if self.damage != Level::Off && params.damage.is_none() {
            return Err(Failure::Failed(DamageRefused::Undescribed.to_string()));
        }
        let mut workdir = workdir;
        if let Some(planet) = &self.planet {
            if settings.is_some() {
                return Err(Failure::Argument("Le monde choisi impose ses réglages"));
            }
            workdir.push(&planet.id);
        }
        if let Some(l) = self.play.as_ref().and_then(Play::lesson)
            && self.drone_id != l.drone.as_str()
        {
            let why = format!("Cette leçon se vole avec {}", l.drone);
            return Err(Failure::Known(DS_ERROR_LESSON, why));
        }
        if self.play.is_some() && self.limit_m.is_some_and(|m| body(&params).radius_m > m) {
            let why = "Drone trop grand pour courir sur cette carte : choisir le vol libre, ou un petit drone";
            return Err(Failure::Failed(why.into()));
        }
        let settings = match settings {
            Some(path) => std::fs::read_to_string(&path)
                .map_err(|e| Failure::Failed(format!("{} : {e}", path.display())))?,
            None => self.settings.clone().ok_or(Failure::Argument(
                "Réglages manquants : ce drone ne vient pas d'un catalogue",
            ))?,
        };
        let course = self.map.course.as_ref();
        let ground = match (&self.duel, course) {
            (Some(mode), _) => Pose {
                ground: mode.starts[0].ground,
                yaw: mode.starts[0].yaw,
            },
            (None, Some(c)) => Pose {
                ground: DVec3::from_array(c.start.position_m),
                yaw: c.start.azimuth_deg.to_radians(),
            },
            (None, None) => Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
        };
        let above = self.planet.as_ref().filter(|_| !self.bench);
        let height = above.map_or(0.0, |p| p.start_height_m);
        let start = Pose {
            ground: ground.ground + DVec3::Z * height,
            ..ground
        };
        let versus = self.versus();
        if (versus.is_some() || self.duel.is_some()) && self.opponents.is_empty() {
            return Err(Failure::State("Aucun adversaire choisi"));
        }
        let weather = self.weather.wait();
        if self.duel.is_some() && (weather.is_some() || !self.on_calm_earth()) {
            let why = "Duel impossible : il se joue sur Terre, sans météo";
            return Err(Failure::State(why));
        }
        let wind = match versus {
            Some(_) => self.rivals_weather(weather.as_deref())?,
            None => None,
        };
        if let Some(why) = weather.as_deref().and_then(simplified) {
            self.events.push_back(event(0, DS_EVENT_WEATHER, 0, why));
        }
        if let Some(planet) = &self.planet {
            let store = EepromStore::new(&workdir);
            let kept = store.follow_preset(&settings, self.new_settings);
            if kept.map_err(|e| Failure::Failed(e.to_string()))? {
                let why = format!(
                    "{} : les réglages gardés ne suivent pas le préréglage du jeu. « Reprendre le \
                     préréglage » les remplace ; les anciens restent parmi les versions",
                    planet.label
                );
                let news = event(0, DS_EVENT_WORLD, DS_WORLD_SETTINGS_KEPT, &why);
                self.events.push_back(news);
            }
        }
        // Un échec ne gêne pas le vol : les menus diront seulement moins de choses.
        let _ = EepromStore::new(&workdir).note_first_hardware(&params.physics_hash());
        let program = elf.clone();
        let camera = params.camera.clone();
        let config = SessionConfig {
            sim: SimConfig {
                params,
                world: self.map.world.clone(),
                env: self.env.clone(),
                wind: self.wind,
                start,
                seed,
                damage: self.damage,
            },
            world_id: self.map.id,
            gates: course.map(|c| c.gates.clone()).unwrap_or_default(),
            betaflight: SitlPaths {
                elf,
                settings,
                workdir,
            },
        };
        let game = self.play.clone().map(|play| {
            let course = course.cloned().unwrap_or_else(|| no_course(start));
            GameSetup::new(play, Arc::new(course), self.map.footprint)
        });
        // Une partie contre l'ordinateur ne garde aucun record.
        let alone = versus.is_none() && self.duel.is_none();
        let profile = self.profile_setup().filter(|_| alone);
        let start = Start {
            weather: weather.clone(),
            game,
            configurator: self.bench,
            bench: self.bench,
        };
        let forced = isolated(std::env::var_os("DRONE_RESEAU").as_deref())?;
        let network = match Network::own() {
            Ok(own) => own,
            Err(e) if alone && !forced => {
                let why =
                    format!("Betaflight est ouvert à tout le réseau local pendant ce vol : {e}");
                self.events.push_back(open_network(&why));
                self.open_network = Some(why);
                Network::Shared
            }
            // Contre un adversaire, jamais de vol ouvert au réseau.
            Err(e) => return Err(Failure::Known(DS_ERROR_NETWORK, e.to_string())),
        };
        let input = self.input.reader();
        let flight = Session::start_on(network, config, start, profile, input);
        let mut flight = flight.map_err(|e| Failure::Failed(e.to_string()))?;
        if let Some(size) = versus {
            let mut race = Rivals::launch(
                &self.opponents,
                &self.drone_id,
                size,
                &program,
                wind.as_ref(),
            )?;
            race.weather = weather;
            self.race = Some(race);
        }
        if let (Some(mode), Some(choice)) = (&self.duel, self.opponents.first()) {
            let (mode, world) = (mode.clone(), self.map.world.clone());
            let drone = (&*self.drone_id, camera);
            let fight = Match::launch(
                &mut flight,
                mode,
                choice,
                world,
                drone,
                self.damage,
                &program,
            );
            self.fight = Some(fight?);
        }
        self.flight = Some(flight);
        Ok(())
    }

    /// Les adversaires ont déjà la leur, qui doit rester celle du joueur.
    fn no_race(&self) -> Result<(), Failure> {
        if self.race.is_some() || self.dueling() {
            let why = "La météo ne change pas pendant une partie contre l'ordinateur";
            return Err(Failure::State(why));
        }
        Ok(())
    }

    fn on_calm_earth(&self) -> bool {
        self.env == Environment::default() && self.wind == DVec3::ZERO
    }

    /// Les chocs sont les mêmes pour les deux places, et le stand seul répare.
    fn no_duel(&self) -> Result<(), Failure> {
        if self.dueling() {
            return Err(Failure::State("Les dégâts ne changent pas pendant un duel"));
        }
        Ok(())
    }

    /// La météo des adversaires, ou pourquoi ils ne peuvent pas voler comme le joueur. `felt` :
    /// celle du vol, où les murs de la carte ont pu remplacer l'abri choisi.
    fn rivals_weather(&self, felt: Option<&Weather>) -> Result<Option<Wind>, Failure> {
        let known = match (self.weather.asked(), &self.weather_id) {
            (None, _) => Some(None),
            (Some(setup), Some(id)) => Some(Some(Wind {
                id: id.clone(),
                seed: setup.seed,
                shelter: setup.shelter,
            })),
            _ => None,
        };
        let wind = known.filter(|_| self.on_calm_earth()).ok_or_else(|| {
            let why = "Course impossible : les adversaires ne volent que sur Terre, avec une météo du jeu";
            Failure::Race(DS_ERROR_RACE_WEATHER, why.into())
        })?;
        if let Some(wind) = &wind {
            catalog::known_to_rivals(wind.id.as_bytes())
                .map_err(|e| Failure::Race(DS_ERROR_RACE_WEATHER, e.explain().1))?;
        }
        if let Some(weather) = felt {
            for one in &self.opponents {
                one.check_wind(weather.setup())?;
            }
        }
        Ok(wind)
    }

    /// Météo refusée : la précédente reste.
    pub fn set_weather(
        &mut self,
        scenario: Option<Scenario>,
        seed: Option<u64>,
        shelter: f64,
    ) -> Result<(), Failure> {
        if let (Some(planet), Some(scenario)) = (&self.planet, &scenario) {
            check_wind(planet, scenario)?;
        }
        self.no_race()?;
        self.disarmed()?;
        let ground_z_m = self.map.ground_z();
        let setup = scenario.map(|scenario| Setup {
            seed: seed.unwrap_or(scenario.seed),
            scenario,
            shelter,
            ground_z_m,
        });
        self.weather.ask(setup, self.map.scene.as_ref())?;
        self.next_weather = None;
        if self.flight.is_some() && !self.weather.is_pending() {
            let weather = self.weather.shown().cloned();
            self.order(|f| f.set_weather(weather))?;
        }
        self.weather_id = None;
        self.board.clear();
        Ok(())
    }

    pub fn weather(&mut self) -> Result<DsWeather, Failure> {
        const NONE: Failure = Failure::State("Aucune météo choisie");
        let weather = match &mut self.flight {
            Some(f) => {
                let now = f.sample(0.0);
                f.weather(&now).cloned().ok_or(NONE)?
            }
            None => self.weather.shown().cloned().ok_or(NONE)?,
        };
        let pending = self.weather.is_pending() || self.next_weather.is_some();
        // Même règle que le vol : un autre monde garde son air.
        let air = weather.air().filter(|_| self.env == Environment::default());
        let (rho, sound_speed) = air.unwrap_or((self.env.rho, self.env.sound_speed));
        let Setup {
            scenario: s,
            seed,
            shelter,
            ..
        } = weather.setup();
        // Ni pluie ni neige d'eau sur un autre monde.
        let falls = s
            .precipitation
            .filter(|_| self.env == Environment::default());
        Ok(DsWeather {
            seed: *seed,
            wind_mps: s.wind_mps * (1.0 - shelter),
            wind_from_deg: s.wind_from_deg,
            gust_mps: s.gust_mps * (1.0 - shelter),
            rho,
            sound_speed,
            sun_elevation_deg: s.sun.map_or(0.0, |sun| sun.elevation_deg),
            sun_azimuth_deg: s.sun.map_or(0.0, |sun| sun.azimuth_deg),
            visibility_m: s.visibility_m,
            cloud_cover: s.cloud_cover.unwrap_or(0.0),
            turbulence: s.turbulence,
            shelter: *shelter,
            precipitation_mm_h: falls.map_or(0.0, |p| p.rate_mm_h),
            has_sun: s.sun.is_some().into(),
            has_cloud_cover: s.cloud_cover.is_some().into(),
            obstacles: match weather.has_map() {
                _ if pending => DS_OBSTACLES_PENDING,
                true => DS_OBSTACLES_FELT,
                false => DS_OBSTACLES_IGNORED,
            },
            precipitation: match falls.map(|p| p.kind) {
                None => DS_PRECIPITATION_NONE,
                Some(Fall::Rain) => DS_PRECIPITATION_RAIN,
                Some(Fall::Snow) => DS_PRECIPITATION_SNOW,
            },
            closed: self.map.closed.into(),
            reserved: 0,
        })
    }

    pub fn wind(&mut self, points: &[[f64; 3]], delay_s: f64) -> Result<Vec<[f64; 3]>, Failure> {
        if points.iter().flatten().any(|x| !x.is_finite()) {
            return Err(Failure::Argument(
                "Point illisible : nombres finis attendus",
            ));
        }
        check_delay(delay_s)?;
        let uniform = self.wind;
        let f = self.flight()?;
        let pose = f.sample(delay_s);
        let weather = f.weather(&pose);
        let wind = |p: &[f64; 3]| {
            weather.map_or(uniform, |w| w.wind(pose.weather.1, DVec3::from_array(*p)))
        };
        Ok(points.iter().map(|p| wind(p).to_array()).collect())
    }

    pub fn set_bench(&mut self, on: bool) -> Result<(), Failure> {
        self.preparing()?;
        self.bench = on;
        Ok(())
    }

    pub fn bench(&mut self) -> Result<DsBench, Failure> {
        if !self.bench {
            return Err(Failure::State("Le drone n'est pas sur l'établi"));
        }
        let v = self.flight()?.snapshot();
        Ok(DsBench {
            asked: v.asked,
            app: match v.app {
                None => DS_APP_UNKNOWN,
                Some(false) => DS_APP_FREE,
                Some(true) => DS_APP_CONNECTED,
            },
        })
    }

    pub fn set_damage(&mut self, level: u32) -> Result<(), Failure> {
        let level = damage_level(level)?;
        self.no_duel()?;
        if self.flight.is_some() {
            if level != Level::Off && self.vehicle.as_ref().is_none_or(|v| v.damage.is_none()) {
                return Err(Failure::Failed(DamageRefused::Undescribed.to_string()));
            }
            if self.flight()?.snapshot().maybe_armed {
                return Err(Failure::Failed(DamageRefused::Armed.to_string()));
            }
            self.order(|f| f.set_damage(level))?;
        }
        self.damage = level;
        self.board.clear();
        Ok(())
    }

    pub fn repair(&mut self) -> Result<(), Failure> {
        self.no_duel()?;
        self.at_rest()?;
        self.order(|f| f.repair())
    }

    /// Hors du vol libre, un drone abîmé se remplace au départ : pas de réparation en course,
    /// en leçon ni en duel.
    pub fn mend(&mut self) -> Result<(), Failure> {
        self.no_duel()?;
        self.at_rest()?;
        self.free_flight("Réparer sur place : en vol libre seulement")?;
        self.order(|f| f.mend())
    }

    /// Le pilote va retourner son drone : en vol libre seulement, où rien n'est chronométré.
    pub fn upright(&mut self) -> Result<(), Failure> {
        // Un duel remet ses drones à l'endroit selon ses propres règles.
        self.no_duel()?;
        if self.flight()?.snapshot().fc.armed {
            let why = "Désarme pour te remettre à l'endroit";
            return Err(Failure::Failed(why.into()));
        }
        self.at_rest()?;
        self.free_flight("Retourner le drone : en vol libre seulement")?;
        let now = self.flight()?.snapshot();
        if now.tilt <= SMALL_ANGLE {
            return Err(Failure::Failed("Le drone est déjà à l'endroit".into()));
        }
        self.order(|f| f.upright())
    }

    /// Vol libre : ni chronomètre, ni leçon, ni adversaire.
    fn free_flight(&mut self, why: &'static str) -> Result<(), Failure> {
        let game = self.flight()?.snapshot().game;
        let free =
            game.is_none_or(|g| g.kind == Kind::Free && g.lesson.is_none() && g.chase.is_none());
        if free {
            Ok(())
        } else {
            Err(Failure::State(why))
        }
    }

    /// Désarmé et immobile : le pilote peut s'approcher du drone.
    fn at_rest(&mut self) -> Result<(), Failure> {
        let now = self.flight()?.snapshot();
        let refused = if now.phase == Phase::Paused {
            DamageRefused::Paused
        } else if now.phase != Phase::Flying {
            DamageRefused::Settling
        } else if now.maybe_armed {
            DamageRefused::Armed
        } else if !now.still {
            DamageRefused::Moving
        } else {
            return Ok(());
        };
        Err(Failure::Failed(refused.to_string()))
    }

    pub fn damage(&mut self) -> Result<DsDamage, Failure> {
        let described = self.vehicle.as_ref().and_then(|v| v.damage.as_ref());
        let blade_count = described.map_or(0, |d| d.blade_count);
        // En duel, `upright` est refusé : ne pas annoncer un geste impossible.
        let dueling = self.dueling();
        let v = self.flight()?.snapshot();
        Ok(DsDamage {
            level: match v.damage_level {
                Level::Off => DS_DAMAGE_OFF,
                Level::Simplified => DS_DAMAGE_SIMPLIFIED,
                Level::Realistic => DS_DAMAGE_REALISTIC,
            },
            blade_count,
            blade_missing: v.blades,
            motor: v.motors,
            arm: v.arms,
            frame: v.frame,
            cells: v.cells,
            strap: v.strap,
            verdict: match v.verdict {
                Verdict::Fit => DS_VERDICT_FIT,
                Verdict::Field => DS_VERDICT_FIELD,
                Verdict::Grounded => DS_VERDICT_GROUNDED,
            },
            overturned: if dueling {
                0
            } else {
                damage::lying(v.tilt, v.still, v.fc.armed)
            },
        })
    }

    pub fn vehicle(&self) -> Result<DsVehicle, Failure> {
        let p = self
            .vehicle
            .as_ref()
            .ok_or(Failure::State("Aucun drone choisi"))?;
        let reach = contact_points(p).map(|r| r.length()).fold(0.0, f64::max);
        let kf: f64 = p.rotors.iter().map(|r| r.prop.kf).sum();
        let (gravity, air) = match &self.planet {
            Some(w) if w.rho_kg_m3 > 0.0 => (w.gravity_mps2, w.rho_kg_m3 / p.rho_ref),
            // Sans air, aucun stationnaire : celui de la Terre sert encore d'échelle.
            _ => (Environment::default().gravity, 1.0),
        };
        Ok(DsVehicle {
            camera_pos_m: p.camera.pos_m,
            camera_tilt_rad: match &self.duel {
                Some(mode) => mode.camera_deg.to_radians(),
                None => p.camera.tilt_rad,
            },
            camera_fov_rad: p.camera.fov_h_rad,
            diameter_m: 2.0 * reach,
            hover_rad_s: (p.body.mass_kg * gravity / (kf * air)).sqrt(),
            can_be_damaged: p.damage.is_some().into(),
            cells: p.battery.cells,
            mass_kg: p.body.mass_kg,
        })
    }

    /// Demande suivie au pas suivant.
    pub fn order(&mut self, f: impl FnOnce(&mut Session) -> bool) -> Result<(), Failure> {
        if f(self.flight()?) {
            Ok(())
        } else {
            Err(Failure::Failed("Trop de demandes en attente".into()))
        }
    }

    /// Repose le drone, désarmé : l'armement doit être redemandé, radio ou manette.
    pub fn reset(&mut self) -> Result<(), Failure> {
        self.order(Session::reset)?;
        self.disarm_radio();
        Ok(())
    }

    /// L'interrupteur devra être baissé, puis relevé.
    fn disarm_radio(&self) {
        if let Some(r) = &*self.input.radio() {
            r.thread.force_disarm(true);
            r.thread.force_disarm(false);
        }
    }

    pub fn start_recording(&mut self, path: &Path) -> Result<(), Failure> {
        match self.flight()?.start_recording(path) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Failure::Failed("Trop de demandes en attente".into())),
            Err(e) => Err(Failure::Failed(format!("{} : {e}", path.display()))),
        }
    }

    pub fn sample(&mut self, delay_s: f64) -> Result<DsSeatState, Failure> {
        check_delay(delay_s)?;
        let f = self.flight()?;
        let pose = f.sample(delay_s);
        let [sim_priority, fc_priority] = f.priorities().map(|p| match p {
            Priority::Normal => DS_PRIORITY_NORMAL,
            Priority::Nice => DS_PRIORITY_NICE,
            Priority::Realtime => DS_PRIORITY_REALTIME,
        });
        let running = f.is_running();
        let v = f.snapshot();
        let q = pose.attitude;
        Ok(DsSeatState {
            step: pose.step,
            time_s: v.time_s,
            phase: phase(v.phase),
            has_report: (v.fc.seq > 0).into(),
            position_m: pose.position.to_array(),
            attitude_wxyz: [q.w, q.x, q.y, q.z],
            velocity_mps: pose.velocity.to_array(),
            rotor_rad_s: pose.omega,
            battery_v: v.battery_v,
            current_a: v.current_a,
            used_mah: v.used_mah,
            battery_alert: alert(v.alert),
            armed: v.fc.armed.into(),
            angle_mode: v.fc.angle_mode.into(),
            arming_blocks: v.fc.blocks.0,
            has_channels: v.channels.is_some().into(),
            sim_priority,
            fc_priority,
            channels: v.channels.unwrap_or_default(),
            running: running.into(),
            weather_time_s: pose.weather.1 as f64 * 1e-3,
        })
    }

    pub fn events(&mut self, max: usize) -> impl Iterator<Item = DsEvent> + '_ {
        if let Some((id, thread)) = self.loading.take_if(|(_, t)| t.is_finished()) {
            let loaded = thread
                .join()
                .unwrap_or_else(|_| Err("Erreur interne pendant le chargement du décor".into()));
            let (kind, text) = match loaded {
                Ok(map) => {
                    self.map = map;
                    self.map_loaded = true;
                    let ground = self.map.ground_z();
                    match self.weather.moved(ground, self.map.scene.as_ref()) {
                        Ok(()) => (DS_EVENT_REQUEST_DONE, String::new()),
                        Err(e) => (DS_EVENT_REQUEST_FAILED, e.explain().1),
                    }
                }
                Err(e) => (DS_EVENT_REQUEST_FAILED, e),
            };
            self.events.push_back(event(0, kind, id.into(), &text));
        }
        let radio = self
            .input
            .news()
            .map(|(what, t)| event(0, DS_EVENT_RADIO, what, &t));
        self.events.extend(radio);
        self.change_wind();
        // Lu avant les événements, et annoncé après : `DS_GAME_RESPAWN` efface le message affiché.
        let returned = self.bring_back();
        let (mut send_back, mut respawned) = (false, false);
        if let Some(f) = &mut self.flight {
            let board = &mut self.board;
            let records = f.records().unwrap_or_default();
            let record = records.flown.zip(records.lap);
            let record = record.map(|((at_ns, flight, device), r)| {
                let style = (flight, device);
                (Aim { at_ns, style }, r)
            });
            let now = f.snapshot().game;
            let now = now.and_then(|v| v.lap_start_ns.zip(v.lap_flown));
            board.known(now.map(|(at_ns, style)| Aim { at_ns, style }), record);
            let new = f.poll_events();
            let lost = std::mem::replace(&mut self.events_lost, f.stats().events_lost);
            let lost = lost != self.events_lost;
            for e in &new {
                if let EventKind::Game(g) = &e.kind {
                    board.see(g);
                }
                // Un conseil perdu se tait, il ne laisse pas celui d'avant.
                if lost {
                    self.advice = None;
                }
                if let EventKind::Game(GameEvent::Lesson(l)) = &e.kind {
                    let lesson = self.play.as_ref().and_then(Play::lesson);
                    self.advice = match (l, lesson) {
                        (
                            LessonEvent::TryEnd {
                                outcome, advice, ..
                            },
                            Some(lesson),
                        ) => lesson.explain(*outcome, *advice),
                        (LessonEvent::Person, Some(lesson)) => {
                            lesson.explain(Outcome::Person, None)
                        }
                        _ => None,
                    };
                }
                // Lesquels manquent, et où, ne se sait pas.
                if lost {
                    board.lost();
                }
                if let (EventKind::WeatherRefused, Some((_, sent))) =
                    (&e.kind, &mut self.next_weather)
                {
                    // Armé entre-temps : on redemandera au sol.
                    *sent = false;
                    continue;
                }
                self.events.push_back(convert(e, board));
                if e.kind == EventKind::Phase(Phase::Flying)
                    && let Some(why) = self.open_network.take()
                {
                    self.events.push_back(open_network(&why));
                }
                if e.kind == EventKind::Phase(Phase::Flying) && self.env.rho == 0.0 {
                    let news = event(e.step, DS_EVENT_WORLD, DS_WORLD_NO_AIR, NO_AIR);
                    self.events.push_back(news);
                }
            }
            if lost {
                board.lost();
            }
            if let Some(race) = &mut self.race {
                let mut news = vec![];
                send_back = race.follow(f, &new, &mut news);
                self.events.extend(news);
            }
            if let Some(fight) = &mut self.fight {
                let mut news = vec![];
                respawned = fight.follow(f, &mut news);
                self.events.extend(news);
            }
            self.events
                .extend(f.poll_records().into_iter().map(announce));
        }
        if respawned {
            self.disarm_radio();
        }
        // File pleine : redemandé à l'appel suivant ; la course attend.
        if send_back
            && self.reset().is_ok()
            && let Some(race) = &mut self.race
        {
            race.sent_back();
        }
        if returned {
            let respawning = phase(Phase::Respawning).into();
            let mut news = event(0, DS_EVENT_PHASE, respawning, RETURNED);
            news.data[0] = DS_RETURN_FELL.into();
            self.events.push_back(news);
        }
        let n = max.min(self.events.len());
        self.events.drain(..n)
    }

    /// En vol, le vent calculé autour des obstacles souffle dès que le drone est désarmé.
    fn change_wind(&mut self) {
        let ready = self.weather.poll();
        let Some(f) = &mut self.flight else {
            return;
        };
        if let Some(w) = ready {
            self.next_weather = Some((w, false));
        }
        let Some((w, sent)) = &mut self.next_weather else {
            return;
        };
        let now = f.sample(0.0);
        if f.weather(&now).is_some_and(|felt| Arc::ptr_eq(felt, w)) {
            let news = event(0, DS_EVENT_WEATHER, 0, simplified(w).unwrap_or(""));
            self.next_weather = None;
            self.board.clear();
            self.events.push_back(news);
        } else if !*sent && !f.snapshot().maybe_armed {
            *sent = f.set_weather(Some(w.clone()));
        }
    }

    /// Tombé hors de la carte : retour au départ, par une demande que le journal garde. Vrai quand
    /// le drone vient d'y revenir.
    fn bring_back(&mut self) -> bool {
        let Some(f) = &mut self.flight else {
            return false;
        };
        let v = f.snapshot();
        let flying = v.phase == Phase::Flying;
        let lost = v.poses[v.poses.len() - 1].position.z < self.map.bottom_z;
        if lost && flying && !self.returning {
            // File pleine : redemandé à l'appel suivant.
            self.returning = self.reset().is_ok();
        }
        !lost && std::mem::take(&mut self.returning)
    }

    pub fn stats(&mut self) -> Result<DsStats, Failure> {
        let s = self.flight()?.stats();
        Ok(DsStats {
            steps: s.steps,
            replies: s.replies,
            worst_second_replies: s.worst_second_replies,
            late_steps: s.late_steps,
            slowdowns: s.slowdowns,
            wake_p50_us: s.wake_p50_us,
            wake_p99_us: s.wake_p99_us,
            wake_max_us: s.wake_max_us,
            compute_p50_us: s.compute_p50_us,
            compute_p99_us: s.compute_p99_us,
            max_gap_steps: s.max_gap_steps,
            long_gaps: s.long_gaps,
            events_lost: s.events_lost,
        })
    }

    pub fn choose_device(&mut self, key: Option<String>) -> Result<(), Failure> {
        if self.input.choose(key) {
            Ok(())
        } else {
            Err(Failure::State("La radio est déjà cherchée"))
        }
    }

    pub fn set_input_source(&mut self, source: u32) -> Result<(), Failure> {
        if source > DS_INPUT_TEST_RADIO {
            return Err(Failure::Argument("Source de voies inconnue"));
        }
        let set = self.input.set_source(source);
        set.map_err(|e| Failure::Failed(e.to_string()))
    }

    pub fn set_channels(&mut self, channels: Option<&[u16; 16]>) -> Result<(), Failure> {
        if channels.is_some_and(|c| c.iter().any(|x| !(800..=2200).contains(x))) {
            return Err(Failure::Argument("Voies de 800 à 2200 µs attendues"));
        }
        self.input.set_caller(channels.copied());
        Ok(())
    }

    pub fn set_input_owner(&mut self, owner: u32) -> Result<(), Failure> {
        let owner = match owner {
            DS_OWNER_MENU => Owner::Menu,
            DS_OWNER_DRONE => Owner::Drone,
            _ => return Err(Failure::Argument("Destinataire inconnu")),
        };
        match &*self.input.radio() {
            Some(r) => r.thread.request_owner(owner),
            None => return Err(Failure::State("Aucune radio ni manette branchée")),
        }
        Ok(())
    }

    pub fn radio_state(&self) -> DsRadioState {
        match &*self.input.radio() {
            Some(r) => DsRadioState {
                stick_mode: r.stick_mode.into(),
                ..radio_view(&r.thread.status(), r.gamepad, &r.name)
            },
            None => radio_view(&RadioStatus::default(), false, ""),
        }
    }
}

fn radio_view(status: &RadioStatus, gamepad: bool, name: &str) -> DsRadioState {
    DsRadioState {
        connected: status.connected.into(),
        access_denied: status.access_denied.into(),
        grabbed: status.grabbed.into(),
        gamepad: gamepad.into(),
        owner: match status.owner {
            Owner::Menu => DS_OWNER_MENU,
            Owner::Drone => DS_OWNER_DRONE,
        },
        owner_pending: status.owner_pending.into(),
        owner_refusal: match status.owner_refusal {
            None => DS_REFUSAL_NONE,
            Some(OwnerRefusal::NoDevice) => DS_REFUSAL_NO_DEVICE,
            Some(OwnerRefusal::ArmSwitchNotLow) => DS_REFUSAL_ARM_SWITCH,
            Some(OwnerRefusal::ThrottleNotAligned { .. }) => DS_REFUSAL_THROTTLE,
        },
        arm_block: match status.arm_block {
            None => DS_ARM_FREE,
            Some(ArmBlock::Forced) => DS_ARM_FORCED_OFF,
            Some(ArmBlock::SwitchMustGoLow) => DS_ARM_SWITCH_LOW_FIRST,
            Some(ArmBlock::ThrottleNotLow) => DS_ARM_THROTTLE_NOT_LOW,
        },
        has_channels: status.channels.is_some().into(),
        channels: status.channels.unwrap_or_default(),
        throttle_us: status.throttle_us.into(),
        held_throttle_us: status.held_throttle_us.into(),
        name: text(name),
        raw_axes: std::array::from_fn(|i| status.raw.axis(i as u16)),
        resume_block: match status.resume_block {
            None => DS_RESUME_NONE,
            Some(ResumeBlock::NoDevice) => DS_RESUME_NO_DEVICE,
            Some(ResumeBlock::Throttle) => DS_RESUME_THROTTLE,
            Some(ResumeBlock::ArmSwitch) => DS_RESUME_ARM_SWITCH,
            Some(ResumeBlock::Sticks) => DS_RESUME_STICKS,
        },
        resume_disarms: status.resume_disarms.into(),
        pause_presses: status.pause_presses,
        respawn_presses: status.respawn_presses,
        stick_mode: 0,
    }
}

impl Drop for DsSession {
    fn drop(&mut self) {
        // La bibliothèque peut être déchargée ensuite : aucun thread ne doit rester.
        if let Some(race) = self.race.take() {
            race.close();
        }
        self.fight = None;
        if let Some((_, t)) = self.loading.take() {
            let _ = t.join();
        }
    }
}

const NO_MODE: Failure = Failure::State("Aucun mode de jeu choisi");

const NO_AIR: &str = "Pas d'air : aucune hélice ne peut pousser";

fn fits(drone: &DroneParams, env: &Environment) -> Result<(), Failure> {
    check_air(drone, env).map_err(|e| Failure::Known(DS_ERROR_AIR, e.to_string()))
}

fn check_wind(planet: &Planet, scenario: &Scenario) -> Result<(), Failure> {
    let checked = planet.check_wind(scenario);
    checked.map_err(|e| Failure::Known(DS_ERROR_WIND, e.to_string()))
}

/// Les adversaires volent toujours dans l'air de la Terre, et les leçons sont écrites pour elle.
fn check_play(planet: &Planet, play: &Play) -> Result<(), Failure> {
    let why = match play {
        Play::Lesson(_) => {
            let why = "Les leçons se volent sur Terre".into();
            return Err(Failure::Known(DS_ERROR_LESSON, why));
        }
        Play::Mode(m) if m.kind == Kind::Versus => "Les adversaires ne volent que sur Terre".into(),
        Play::Mode(m) if m.kind == Kind::Race && planet.rho_kg_m3 == 0.0 => {
            format!("{NO_AIR}. Choisir le vol libre")
        }
        Play::Mode(_) => return Ok(()),
    };
    Err(Failure::Failed(why))
}

/// Refuse un autre drone que celui de ce monde.
pub fn check_drone(world: &OtherWorld, id: &[u8]) -> Result<(), Failure> {
    check_same(world.drone_id.as_str(), catalog::resolve(id)?.as_str())
}

fn check_same(imposed: &str, asked: &str) -> Result<(), Failure> {
    if imposed == asked {
        return Ok(());
    }
    let why = format!("Le monde choisi impose son drone : {imposed}");
    Err(Failure::Failed(why))
}

/// Carte sans parcours, en vol libre : seul le départ compte.
fn no_course(start: Pose) -> Course {
    Course {
        schema: 1,
        start: drone_course::Start {
            position_m: start.ground.to_array(),
            azimuth_deg: start.yaw.to_degrees(),
        },
        gates: vec![],
        passes: vec![],
        finish: 0,
        default_laps: 0,
    }
}

fn check_delay(delay_s: f64) -> Result<(), Failure> {
    if (0.0..=1.0).contains(&delay_s) {
        Ok(())
    } else {
        Err(Failure::Argument("Retard entre 0 et 1 s attendu"))
    }
}

fn open_network(why: &str) -> DsEvent {
    event(0, DS_EVENT_NETWORK, DS_NETWORK_OPEN, why)
}

/// `DRONE_RESEAU=isole` : refuser le vol plutôt que d'ouvrir les ports. Une valeur mal écrite est
/// refusée : les ports pourraient s'ouvrir, et personne ne saurait que la demande est perdue.
pub fn isolated(asked: Option<&OsStr>) -> Result<bool, Failure> {
    match asked.map(OsStr::as_encoded_bytes) {
        None | Some(b"") => Ok(false),
        Some(b"isole") => Ok(true),
        Some(_) => Err(Failure::Argument(
            "DRONE_RESEAU mal écrit : « isole », ou rien",
        )),
    }
}

pub fn read_weather(toml: &[u8]) -> Result<Scenario, Failure> {
    let text = str::from_utf8(toml).map_err(|e| Failure::Failed(e.to_string()))?;
    Scenario::from_toml(text).map_err(|e| Failure::Failed(e.to_string()))
}

pub fn damage_level(level: u32) -> Result<Level, Failure> {
    Ok(match level {
        DS_DAMAGE_OFF => Level::Off,
        DS_DAMAGE_SIMPLIFIED => Level::Simplified,
        DS_DAMAGE_REALISTIC => Level::Realistic,
        _ => return Err(Failure::Argument("Réglage des dégâts inconnu")),
    })
}

/// Le dernier record battu arrive par l'état du jeu ; ici, pour l'annoncer.
fn announce(news: RecordNews) -> DsEvent {
    match news {
        RecordNews::Note(note, why) => {
            let mut out = event(0, DS_EVENT_RECORD, DS_RECORD_NOTE.into(), &why);
            out.data[0] = f64::from(match note {
                Note::File => DS_NOTE_FILE,
                Note::Unsaved => DS_NOTE_UNSAVED,
                Note::SlowDisk => DS_NOTE_SLOW_DISK,
                Note::Slowed => DS_NOTE_SLOWED,
                Note::NoGhost => DS_NOTE_NO_GHOST,
                Note::Device => DS_NOTE_DEVICE,
            });
            out
        }
        RecordNews::Beaten { what, ns, ranked } => {
            let what = match what {
                Best::Lap => DS_RECORD_LAP,
                Best::ThreeLaps => DS_RECORD_THREE_LAPS,
            };
            let mut out = event(0, DS_EVENT_RECORD, what.into(), "");
            out.data[0] = ns as f64 * 1e-9;
            out.data[1] = f64::from(u8::from(ranked));
            out
        }
        RecordNews::Try(t) => {
            let p = crate::records::count(&t);
            let mut out = event(0, DS_EVENT_RECORD, DS_RECORD_TRY.into(), "");
            out.data[..4].copy_from_slice(&[p.successes, p.tries, p.total, p.done].map(f64::from));
            out
        }
    }
}

pub fn build(setup: Setup) -> Result<Arc<Weather>, Failure> {
    let weather = Weather::new(setup).map_err(|e| Failure::Failed(e.to_string()))?;
    Ok(Arc::new(weather))
}

/// Vrai si ce départ est dans une maison fermée. Le calcul du vent, long sur une grande carte, n'a
/// lieu que sous un toit, à 20 m au plus [Supposé].
fn starts_indoors(scene: &Scene, world: &World, start: DVec3) -> bool {
    // Au-dessus du drone posé, sous les plafonds.
    let at = start + DVec3::Z;
    if world.ray(at, at + DVec3::Z * 20.0).is_none() {
        return false;
    }
    let calm = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");
    let Ok(scenario) = Scenario::from_toml(calm) else {
        return false;
    };
    let setup = Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: start.z,
    };
    house_is_closed(setup, scene, at)
}

fn load(dscol: &[u8], course: &[u8], expected: Option<[u8; 32]>) -> Result<Map, String> {
    let id = map_hash(dscol, course);
    if expected.is_some_and(|e| e != id) {
        return Err("Carte refusée : le décor n'est pas celui du paquet".into());
    }
    let (world, footprint, bottom_z, scene) = if dscol.is_empty() {
        (World::flat(0.0), None, f64::NEG_INFINITY, None)
    } else {
        let scene = Scene::from_bytes(dscol).map_err(|e| e.to_string())?;
        let world = World::from_scene(&scene).map_err(|e| e.to_string())?;
        let (footprint, bottom_z) = (scene.footprint(), bottom_z(&scene));
        (world, footprint, bottom_z, Some(Arc::new(scene)))
    };
    let parsed = if course.is_empty() {
        None
    } else {
        let text = str::from_utf8(course).map_err(|e| e.to_string())?;
        Some(Course::from_json(text).map_err(|e| e.to_string())?)
    };
    let start = parsed.as_ref().map(|c: &Course| c.start.position_m);
    let closed = scene
        .as_ref()
        .zip(start)
        .is_some_and(|(scene, start)| starts_indoors(scene, &world, start.into()));
    Ok(Map {
        world,
        id,
        course: parsed,
        footprint,
        bottom_z,
        scene,
        closed,
    })
}

fn phase(p: Phase) -> u32 {
    match p {
        Phase::Starting => DS_PHASE_STARTING,
        Phase::Flying => DS_PHASE_FLYING,
        Phase::Paused => DS_PHASE_PAUSED,
        Phase::Frozen => DS_PHASE_FROZEN,
        Phase::Respawning => DS_PHASE_RESPAWNING,
    }
}

fn alert(a: BatteryAlert) -> u32 {
    match a {
        BatteryAlert::None => DS_BATTERY_OK,
        BatteryAlert::Low => DS_BATTERY_LOW,
        BatteryAlert::Land => DS_BATTERY_LAND,
        BatteryAlert::Empty => DS_BATTERY_EMPTY,
    }
}

/// Texte terminé par un zéro, coupé entre deux caractères s'il est trop long.
pub fn text<const N: usize>(t: &str) -> [u8; N] {
    let n = t.floor_char_boundary(N - 1);
    let mut out = [0; N];
    out[..n].copy_from_slice(&t.as_bytes()[..n]);
    out
}

/// Entiers : une leçon n'accepte pas de texte plus long.
pub fn both(t: &Text) -> DsText {
    DsText {
        fr: text(&t.fr),
        en: text(&t.en),
    }
}

pub fn event(step: u64, kind: u32, object: u64, message: &str) -> DsEvent {
    DsEvent {
        step,
        kind,
        seat: 0,
        object,
        data: [0.0; 8],
        text: text(message),
    }
}

/// Ce que le vent d'une carte trop grande ignore. Rien pour une autre.
fn simplified(weather: &Weather) -> Option<&'static str> {
    let why = "Vent simplifié : carte trop grande, le haut des arbres ne le freine pas";
    weather.is_simplified().then_some(why)
}

fn convert(e: &Event, board: &Board) -> DsEvent {
    let make = |kind, object: u64, message: &str| event(e.step, kind, object, message);
    match &e.kind {
        EventKind::Phase(p) => make(DS_EVENT_PHASE, phase(*p).into(), ""),
        EventKind::Unstable(p) => {
            let why = "Calcul du vol impossible (valeur infinie) : drone remis au départ";
            let mut out = make(DS_EVENT_PHASE, phase(*p).into(), why);
            out.data[0] = DS_RETURN_UNSTABLE.into();
            out
        }
        EventKind::Impact(i) => {
            let (p, n) = (i.point, i.normal);
            DsEvent {
                data: [p.x, p.y, p.z, n.x, n.y, n.z, i.speed, i.impulse],
                ..make(DS_EVENT_IMPACT, i.object_id, "")
            }
        }
        EventKind::Damage(c) => {
            let names = [
                "arrière droite",
                "avant droite",
                "arrière gauche",
                "avant gauche",
            ];
            let rotor = names[c.rotor];
            let broken = c.after >= 1.0;
            let percent = 100.0 * c.after;
            let (part, message) = match c.part {
                Part::Blade if broken => (DS_PART_BLADE, format!("Hélice {rotor} : pale perdue")),
                Part::Blade => (
                    DS_PART_BLADE,
                    format!("Hélice {rotor} abîmée : {percent:.0} % d'une pale en moins"),
                ),
                Part::Motor if broken => (DS_PART_MOTOR, format!("Moteur {rotor} bloqué")),
                Part::Motor => (DS_PART_MOTOR, format!("Moteur {rotor} : arbre faussé")),
                Part::Arm if broken => (DS_PART_ARM, format!("Bras {rotor} rompu")),
                Part::Arm => (DS_PART_ARM, format!("Bras {rotor} fendu")),
                Part::Frame if broken => (DS_PART_FRAME, "Châssis cassé : moteurs coupés".into()),
                Part::Frame => (DS_PART_FRAME, format!("Châssis abîmé à {percent:.0} %")),
                Part::Cells if broken => (DS_PART_CELLS, "Batterie détruite".into()),
                Part::Cells => (DS_PART_CELLS, "Batterie abîmée : elle faiblit".into()),
                Part::Strap if broken => (DS_PART_STRAP, "Batterie éjectée".into()),
                Part::Strap => (DS_PART_STRAP, "Sangle de batterie abîmée".into()),
            };
            let object = part
                + if part < DS_PART_FRAME {
                    c.rotor as u64
                } else {
                    0
                };
            let (p, blade) = (c.point, c.blade as f64);
            DsEvent {
                data: [c.before, c.after, c.energy, p.x, p.y, p.z, c.speed, blade],
                ..make(DS_EVENT_DAMAGE, object, &message)
            }
        }
        EventKind::Refused(why) => make(DS_EVENT_REFUSED, 0, &why.to_string()),
        EventKind::WeatherRefused => {
            make(DS_EVENT_REFUSED, 0, &EnvironmentRefused::Armed.to_string())
        }
        EventKind::Battery(a) => make(DS_EVENT_BATTERY, alert(*a).into(), ""),
        EventKind::Gate { index, crossing } => {
            let mut out = make(DS_EVENT_GATE, *index as u64, "");
            out.data[0] = crossing.t;
            out.data[1] = f64::from(u8::from(crossing.forward));
            out
        }
        EventKind::Game(g) => {
            let (object, data, text) = describe(g, board);
            DsEvent {
                data,
                ..make(DS_EVENT_GAME, object, text)
            }
        }
        EventKind::FlightControllerSaved(kept) => {
            let what = match kept {
                Saved::Unchanged => DS_SAVED_UNCHANGED,
                Saved::Kept => DS_SAVED_KEPT,
                Saved::Restored => DS_SAVED_RESTORED,
            };
            make(DS_EVENT_FC_SAVED, what, "")
        }
        EventKind::FlightControllerCrashed(t) => make(DS_EVENT_FC_CRASHED, 0, t),
        EventKind::FlightControllerSilent(t) => make(DS_EVENT_FC_SILENT, 0, t),
        EventKind::ConfiguratorShut(t) => make(DS_EVENT_NETWORK, DS_NETWORK_NO_CONFIGURATOR, t),
        EventKind::Settings(p) => {
            let all: Vec<String> = p.iter().map(ToString::to_string).collect();
            make(DS_EVENT_SETTINGS, 0, &all.join("\n"))
        }
        EventKind::RecordingStopped(t) => make(DS_EVENT_RECORDING_STOPPED, 0, t),
        EventKind::Failed(t) => make(DS_EVENT_FAILED, 0, t),
    }
}

/// La leçon compte depuis le départ ; le jeu dessine dans le repère de la carte.
fn zone_on_map(aim: Option<(DVec3, Shape)>, start: DVec3) -> DsLessonZone {
    let (center, half, shape) = match aim {
        None => (DVec3::ZERO, DVec3::ZERO, DS_SHAPE_NONE),
        Some((at, Shape::Sphere { radius_m })) => {
            (start + at, DVec3::splat(radius_m), DS_SHAPE_SPHERE)
        }
        Some((at, Shape::Box { half_m })) => (start + at, half_m, DS_SHAPE_BOX),
    };
    DsLessonZone {
        center_m: center.into(),
        half_m: half.into(),
        shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn a_misspelled_isolation_never_flies_in_the_open() {
        let read = |text: &[u8]| isolated(Some(OsStr::from_bytes(text)));
        assert!(matches!(isolated(None), Ok(false)));
        assert!(matches!(read(b""), Ok(false)));
        assert!(matches!(read(b"isole"), Ok(true)));
        for bad in ["isolé", "Isole", " isole", "isole ", "1", "non"].map(str::as_bytes) {
            assert!(read(bad).is_err(), "{bad:?}");
        }
        assert!(read(b"isole\xff").is_err(), "texte non UTF-8");
    }

    #[test]
    fn a_panic_becomes_an_error_code_and_the_session_survives() {
        let mut s = DsSession::new(None);
        assert_eq!(attempt(&mut s, |_| panic!("essai")), DS_ERROR_INTERNAL);
        assert!(s.error().contains("Erreur interne"));
        assert_eq!(attempt(&mut s, |_| Ok(())), DS_OK);
    }

    #[test]
    fn the_shown_view_is_noted_with_the_records() {
        let mut s = DsSession::new(None);
        s.open_profile("profils".into(), b"essai").ok().unwrap();
        let noted = |s: &DsSession| {
            let labels = s.profile_setup().unwrap().labels;
            [labels.style, labels.look]
        };
        assert_eq!(noted(&s), [None, None]);
        s.note_view([b"manga", b"evening"]).ok().unwrap();
        assert_eq!(noted(&s), [Some("manga".into()), Some("evening".into())]);
        // Refusé : la note d'avant reste entière.
        assert!(s.note_view([b"realistic", b"un soir"]).is_err());
        assert_eq!(noted(&s), [Some("manga".into()), Some("evening".into())]);
    }

    /// Un nom gardé pour une autre carte ferait croire à un ancien record de celle-ci.
    #[test]
    fn the_map_name_goes_with_its_map() {
        let mut s = DsSession::new(None);
        s.open_profile("profils".into(), b"essai").ok().unwrap();
        let noted = |s: &DsSession| s.profile_setup().unwrap().labels.map;
        assert_eq!(noted(&s), "");
        assert!(s.note_map(b"un nom").is_err());
        s.note_map(b"bando").ok().unwrap();
        assert_eq!(noted(&s), "etherfpv.base/bando");
        s.map.id = [1; 32];
        assert_eq!(noted(&s), "");
    }

    /// Le jeu affiche tout texte reçu : la cause passe par un événement qui existe déjà.
    #[test]
    fn an_impossible_state_is_explained_to_the_game() {
        let e = Event {
            step: 7,
            kind: EventKind::Unstable(Phase::Respawning),
        };
        let e = convert(&e, &Board::default());
        assert_eq!((e.kind, e.object), (DS_EVENT_PHASE, 4));
        assert_eq!(e.data[0], f64::from(DS_RETURN_UNSTABLE));
        assert!(e.text.starts_with("Calcul du vol impossible".as_bytes()));
    }

    /// Un sol en pente avec un creux au milieu : le fond du creux est encore dans la carte.
    #[test]
    fn the_bottom_is_below_the_deepest_hole() {
        let vertices = [
            [0.0, 0.0, 2.0],
            [10.0, 0.0, 3.0],
            [10.0, 10.0, 4.0],
            [0.0, 10.0, 5.0],
            [5.0, 5.0, -8.0],
        ]
        // Écrits couchés : la rotation de l'instance les redresse.
        .map(|[x, y, z]| [y, z, x]);
        let triangles: Vec<_> = (0..4).map(|k| [k, (k + 1) % 4, 4]).collect();
        let scene = Scene {
            materials: vec![dscol::Material {
                id: 0,
                restitution: 0.3,
                friction: 0.5,
            }],
            meshes: vec![dscol::Mesh {
                vertices: vertices.to_vec(),
                triangle_materials: vec![0; triangles.len()],
                triangles,
            }],
            instances: vec![dscol::Instance {
                mesh: 0,
                object_id: 1,
                position: [100.0, 0.0, 1.0],
                rotation_wxyz: [0.5; 4],
                scale: 1.0,
            }],
            capsules: vec![],
        };
        let map = load(&scene.to_bytes(), b"", None).unwrap();
        assert_eq!(map.bottom_z, -8.0 + 1.0 - BELOW_M);
        // Sans décor, le sol n'a pas de bord.
        let flat = load(b"", b"", None).unwrap();
        assert_eq!(flat.bottom_z, f64::NEG_INFINITY);
    }

    /// Les interrupteurs Pause et Réapparition de la radio arrivent jusqu'au jeu.
    #[test]
    fn the_radio_switches_reach_the_game() {
        let status = RadioStatus {
            pause_presses: 3,
            respawn_presses: 5,
            ..Default::default()
        };
        let seen = radio_view(&status, false, "");
        assert_eq!((seen.pause_presses, seen.respawn_presses), (3, 5));
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        assert_eq!(&text::<8>("ééééé"), "ééé\0\0".as_bytes());
    }

    /// Chaque choix remplace aussi les réglages : ceux du premier drone ne passent pas au second.
    #[test]
    fn each_choice_brings_its_own_settings() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None, None) else {
            panic!("catalogue de base refusé")
        };
        let mut s = DsSession::new(None);
        let mut seen = vec![];
        for name in ["5inch-6s", "whoop-65-1s"] {
            assert!(s.choose_vehicle(&catalog, name.as_bytes()).is_ok());
            let file = base.join("data/drones").join(name).join("betaflight.txt");
            let expected = std::fs::read_to_string(file).unwrap();
            assert!(s.settings.as_ref() == Some(&expected), "réglages de {name}");
            seen.push(expected);
        }
        assert_ne!(seen[0], seen[1]);
    }

    /// Leçon 4 : des boîtes. Celle de la leçon 2, une bulle, est vue par `essai.c`.
    #[test]
    fn a_zone_is_drawn_from_the_start_of_the_map() {
        let text = include_str!("../../../../extensions/etherfpv.base/data/lessons/lecon-4.toml");
        let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap();
        let zones = lesson.steps.iter().map(|s| {
            let z = zone_on_map(s.aim(&lesson.zones), DVec3::new(10.0, 20.0, 3.0));
            (z.shape, z.center_m, z.half_m)
        });
        let boxes: Vec<_> = zones.filter(|z| z.0 == DS_SHAPE_BOX).collect();
        let half = [[15.0, 42.0, 50.0], [15.0, 17.0, 50.0]];
        assert_eq!(
            boxes,
            [
                (DS_SHAPE_BOX, [10.0, 112.0, 3.0], half[0]),
                (DS_SHAPE_BOX, [10.0, 137.0, 3.0], half[1]),
            ]
        );
    }

    /// Une maison fermée se sait, qu'il y ait du vent ou non ; une ruine et le plein air n'en sont pas.
    #[test]
    fn only_a_start_in_a_closed_house_is_told() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None, None) else {
            panic!("catalogue de base refusé")
        };
        for (name, closed) in [("maison", 1), ("piece", 1), ("anneau-10", 0), ("bando", 0)] {
            let package = catalog.package(name.as_bytes()).ok().unwrap();
            let course = package.course.to_json().unwrap();
            let mut s = DsSession::new(None);
            assert!(
                s.set_weather(catalog.weather(b"calme").ok(), None, 0.0)
                    .is_ok()
            );
            assert_eq!(s.weather().ok().unwrap().closed, 0, "sans carte");
            let started = s.load_map(&package.scene.to_bytes(), course.as_bytes(), None);
            assert!(started.is_ok());
            while s.loading.is_some() {
                assert!(s.events(8).all(|e| e.kind != DS_EVENT_REQUEST_FAILED));
            }
            for sky in ["calme", "venteux"] {
                assert!(
                    s.set_weather(catalog.weather(sky.as_bytes()).ok(), None, 1.0)
                        .is_ok()
                );
                s.weather.wait();
                assert_eq!(s.weather().ok().unwrap().closed, closed, "{name}, {sky}");
            }
        }
    }

    /// Le joueur et ses adversaires sentent le même vent, derrière les mêmes murs.
    #[test]
    fn rivals_feel_the_wind_around_the_same_walls() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None, None) else {
            panic!("catalogue de base refusé")
        };
        let theirs = drone_runtime::catalog::ContentCatalog::open(&base).unwrap();
        let find = |id: &str| content_id::ContentId::resolve(id, "etherfpv.base").unwrap();
        let map = theirs.map(&find("bando")).unwrap();
        let mut s = DsSession::new(None);
        let version = map.origin.version.as_ref().unwrap();
        let folder = base.join(format!("data/maps/bando/{version}.dsmap"));
        let course = std::fs::read(folder.join("course.json")).unwrap();
        assert!(s.load_map(&map.scene.to_bytes(), &course, None).is_ok());
        while s.loading.is_some() {
            assert!(s.events(8).all(|e| e.kind != DS_EVENT_REQUEST_FAILED));
        }
        // L'abri choisi ne compte plus derrière des murs, pour personne.
        let windy = catalog.weather(b"venteux").ok();
        assert!(s.set_weather(windy, Some(7), 0.5).is_ok());
        s.weather_id = Some("etherfpv.base/venteux".into());
        let mine = s.weather.wait().unwrap();
        let sent = s.rivals_weather(Some(&mine)).ok().unwrap().unwrap();
        let wind = (sent.seed, sent.shelter);
        let rival = drone_pilot::wind::wind(&theirs, &find(&sent.id), wind, &map).unwrap();
        let open = Weather::new(mine.setup().clone()).unwrap();
        let start = DVec3::from_array(map.course.start.position_m);
        let mut behind = 0.0f64;
        for k in 0..2000u32 {
            let [x, y, z] = [k % 20, k / 20 % 10, k / 200].map(f64::from);
            let at = start + DVec3::new(4.0 * x - 40.0, 6.0 * y - 30.0, 1.0 + z);
            let step = 37 * u64::from(k);
            assert_eq!(rival.wind(step, at), mine.wind(step, at), "en {at}");
            behind = behind.max(mine.wind(step, at).distance(open.wind(step, at)));
        }
        assert!(behind > 3.0, "aucun mur sur le chemin : {behind} m/s");
        // Une météo jamais volée arrête la course, au lieu de lancer un adversaire qui tomberait.
        s.opponents.push(Choice {
            program: "p".into(),
            extension: "e".into(),
            map: "m".into(),
            workdir: "w".into(),
            seed: 1,
            level: DS_LEVEL_GOOD,
            cone: 0,
        });
        assert!(s.rivals_weather(Some(&mine)).is_ok());
        let mut storm = mine.setup().clone();
        storm.scenario.gust_mps = 13.5;
        storm.shelter = 0.0;
        let storm = Weather::new(storm).unwrap();
        assert!(s.rivals_weather(Some(&storm)).is_err());
    }

    /// Les murs abritent déjà : l'abri demandé ne compte plus. Sans rien de haut, il compte.
    #[test]
    fn the_wind_of_a_map_replaces_the_asked_shelter() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None, None) else {
            panic!("catalogue de base refusé")
        };
        let load = |s: &mut DsSession, decor: &[u8]| {
            assert!(s.load_map(decor, b"", None).is_ok());
            while s.loading.is_some() {
                let failed = s.events(8).any(|e| e.kind == DS_EVENT_REQUEST_FAILED);
                assert!(!failed);
            }
        };
        let seen = |s: &mut DsSession| {
            let w = s.weather().ok().unwrap();
            (w.obstacles, w.shelter, w.wind_mps)
        };
        let mut s = DsSession::new(None);
        let windy = || catalog.weather(b"venteux").ok();
        assert!(s.set_weather(windy(), None, 1.0).is_ok());
        assert_eq!(seen(&mut s), (DS_OBSTACLES_IGNORED, 1.0, 0.0));
        // Météo choisie avant la carte, puis carte changée.
        let bando = catalog.package(b"bando").ok().unwrap().scene.to_bytes();
        load(&mut s, &bando);
        assert_eq!(seen(&mut s), (DS_OBSTACLES_PENDING, 1.0, 0.0));
        assert!(s.weather.wait().is_some());
        assert_eq!(seen(&mut s), (DS_OBSTACLES_FELT, 0.0, 6.0));
        load(&mut s, b"");
        assert_eq!(seen(&mut s), (DS_OBSTACLES_IGNORED, 1.0, 0.0));
        // Refusée : l'ancienne reste. Remplacée pendant son calcul : la dernière gagne.
        load(&mut s, &bando);
        assert!(s.set_weather(windy(), Some(1), 0.0).is_ok());
        assert!(s.set_weather(windy(), Some(2), 0.0).is_ok());
        assert!(s.set_weather(windy(), Some(3), 2.0).is_err());
        s.weather.wait();
        assert_eq!(s.weather().ok().unwrap().seed, 2);
        assert!(
            s.set_weather(catalog.weather(b"calme").ok(), None, 0.0)
                .is_ok()
        );
        assert_eq!(seen(&mut s).0, DS_OBSTACLES_IGNORED);
        // Prête, mais pas encore soufflée : un autre choix l'oublie.
        let ready = s.weather.shown().cloned().unwrap();
        s.next_weather = Some((ready, false));
        assert_eq!(seen(&mut s).0, DS_OBSTACLES_PENDING);
        assert!(s.set_weather(windy(), None, 0.0).is_ok());
        assert!(s.next_weather.is_none());
    }

    /// Forêt trop grande pour son vent entier : le joueur le lit au départ. Une petite ne dit rien.
    #[test]
    fn a_simplified_wind_is_told_at_the_start() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None, None) else {
            panic!("catalogue de base refusé")
        };
        let materials = [16, 21].map(|id| dscol::Material {
            id,
            restitution: 0.3,
            friction: 0.5,
        });
        let piece = |low: f32, high: f32, rank: u32| {
            let ring = |z: f32| [[0.0, 0.0, z], [0.5, 0.0, z], [0.0, 0.5, z]];
            let sides = [[0, 1], [1, 2], [2, 0]];
            dscol::Mesh {
                vertices: [low, high].into_iter().flat_map(ring).collect(),
                triangles: sides
                    .into_iter()
                    .flat_map(|[a, b]| [[a, b, b + 3], [a, b + 3, a + 3]])
                    .collect(),
                triangle_materials: vec![rank; 6],
            }
        };
        // Deux arbres : un tronc de 3 m, et sa suite jusqu'à 30 m.
        for (apart_m, told) in [(200.0, true), (20.0, false)] {
            let instances = (0..4u32).map(|n| dscol::Instance {
                mesh: n % 2,
                object_id: n.into(),
                position: [apart_m * f64::from(n / 2), apart_m * f64::from(n / 2), 0.0],
                rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: 1.0,
            });
            let scene = Scene {
                materials: materials.to_vec(),
                meshes: vec![piece(0.0, 3.0, 0), piece(3.0, 30.0, 1)],
                instances: instances.collect(),
                capsules: vec![],
            };
            let mut s = DsSession::new(None);
            s.vehicle = catalog.drone(b"5inch-6s").ok().map(|d| d.params);
            s.settings = Some(String::new());
            assert!(s.load_map(&scene.to_bytes(), b"", None).is_ok());
            while s.loading.is_some() {
                let failed = s.events(8).any(|e| e.kind == DS_EVENT_REQUEST_FAILED);
                assert!(!failed);
            }
            let windy = catalog.weather(b"venteux").ok();
            assert!(s.set_weather(windy, None, 0.0).is_ok());
            // Betaflight absent : le vol échoue après ce message.
            let work = std::env::temp_dir().join(format!("vent-{}", std::process::id()));
            assert!(s.start("absent".into(), None, work.clone(), 1).is_ok());
            assert_eq!(s.weather().ok().unwrap().obstacles, DS_OBSTACLES_FELT);
            let said = s
                .events(64)
                .any(|e| e.kind == DS_EVENT_WEATHER && e.text[0] != 0);
            drop(s);
            let _ = std::fs::remove_dir_all(work);
            assert_eq!(said, told, "arbres à {apart_m} m");
        }
    }
}
