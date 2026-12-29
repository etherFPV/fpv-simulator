//! Règles de jeu branchées sur la simulation, de la même façon en vol et au rejeu. Elles lisent
//! [`Sim`] sans jamais y écrire.
use crate::{Phase, Pose, Sim, SimCommand, TickOutput, environment};
use content_id::ContentId;
use drone_core::{Environment, PERSON_ID, contact_points};
use drone_course::Course;
use drone_params::DroneParams;
use drone_rules::{
    Body, ChaseSetup, Events, Game, GameError, GameEvent, GameView, Kind, Lesson, Mode, Pilot,
    Reasons, Request, Return, Spot, Tick, Zone,
};
use glam::DVec3;
use std::sync::Arc;
use weather::{Planet, Scenario};

/// Seule météo classée, comparée par son contenu : même vol que sans météo, vent compris.
const CALM: &str = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");

/// `params_blake3` des drones livrés avec le jeu, seuls classés. Un essai les compare au catalogue.
const DRONES: [&str; 4] = [
    "637dd8bc0267f9663bafddd2dfc41b923c75ec3a756565ffdd847352513f4cf8",
    "84cddb45825ad8ca35d422ad2f72505ee04355d50efa4f1b1da13009a9ac7021",
    "27ab4259d38dc6b3475008cccbb59e6cc15bc9f29d4469f5199731881f22f7bb",
    "ac55c0e520b07ea021eaf1decdfb024a547aeade6b612d5d3380dd323e56c43a",
];

const BASE: &str = "etherfpv.base";
/// Mondes livrés avec le jeu, classés chacun avec le drone qu'il impose.
const WORLDS: [&str; 3] = [
    include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml"),
    include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml"),
    include_str!("../../../../extensions/etherfpv.base/data/worlds/lune.toml"),
];

/// Ce qui se joue.
#[derive(Clone, Debug, PartialEq)]
pub enum Play {
    Mode(Arc<Mode>),
    Lesson(Arc<Lesson>),
}

impl Play {
    pub fn id(&self) -> &ContentId {
        match self {
            Self::Mode(m) => &m.id,
            Self::Lesson(l) => &l.id,
        }
    }

    pub fn rules_blake3(&self) -> String {
        match self {
            Self::Mode(m) => m.rules_blake3(),
            Self::Lesson(l) => l.rules_blake3(),
        }
    }

    pub fn lesson(&self) -> Option<&Arc<Lesson>> {
        match self {
            Self::Mode(_) => None,
            Self::Lesson(l) => Some(l),
        }
    }
}

/// Mode ou leçon, et ce qu'il doit savoir de la carte.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSetup {
    pub play: Play,
    pub course: Arc<Course>,
    /// Bords du décor. `None` : sol sans fin.
    pub zone: Option<Zone>,
    /// Poursuite : ses règles remplacent celles du mode.
    pub chase: Option<Arc<ChaseSetup>>,
}

impl GameSetup {
    /// `footprint` : voir `dscol::Scene::footprint`. Aucune carte ne dit sa taille, et l'ajouter
    /// changerait son empreinte ; mais son sol s'arrête là où finit son décor.
    pub fn new(play: Play, course: Arc<Course>, footprint: Option<[[f64; 2]; 2]>) -> Self {
        let zone = footprint.map(|[min, max]| Zone { min, max });
        Self {
            play,
            course,
            zone,
            chase: None,
        }
    }

    /// L'épreuve continue sans le joueur quand il est ramené au départ.
    pub(crate) fn has_rivals(&self) -> bool {
        matches!(&self.play, Play::Mode(m) if m.kind == Kind::Versus)
    }

    /// Pieds de la personne d'une leçon, sur la carte.
    pub(crate) fn person(&self) -> Option<DVec3> {
        let from_start = self.play.lesson()?.person_m?;
        Some(DVec3::from_array(self.course.start.position_m) + from_start)
    }
}

pub(crate) fn calm() -> Option<Scenario> {
    Scenario::from_toml(CALM).ok()
}

fn worlds(p: &DroneParams) -> Vec<Environment> {
    let of = |text: &&str| {
        let planet = Planet::from_toml(text).ok()?;
        let drone = ContentId::resolve(&planet.drone, BASE).ok()?;
        (drone.as_str() == p.identity.drone_id)
            .then(|| environment(Some(&planet), p).ok())
            .flatten()
    };
    let shipped = WORLDS.iter().filter_map(of);
    [Environment::default()]
        .into_iter()
        .chain(shipped)
        .collect()
}

/// Ce que les règles savent du drone.
pub fn body(p: &DroneParams) -> Body {
    Body {
        mass_kg: p.body.mass_kg,
        radius_m: contact_points(p).map(|r| r.length()).fold(0.0, f64::max),
    }
}

/// Ce que les règles voient après un pas.
pub(crate) fn tick<'a>(sim: &Sim, done: &TickOutput, pilot: &'a Pilot) -> Tick<'a> {
    let s = sim.state();
    let sticks = sim.sticks();
    Tick {
        flying: sim.phase() == Phase::Flying,
        position: s.position,
        velocity: s.velocity,
        attitude: s.attitude,
        sticks: sticks.map(|c| std::array::from_fn(|k| (f64::from(c[k]) - 1500.0) / 500.0)),
        impulse: done.impulse,
        person: done.impact.is_some_and(|i| i.object_id == PERSON_ID),
        fragile: sim.damage().is_on(),
        pilot,
    }
}

pub(crate) struct Referee {
    pub setup: Arc<GameSetup>,
    game: Game,
    calm: Option<Scenario>,
    /// Le drone est livré avec le jeu.
    shipped: bool,
    /// La Terre, et les mondes livrés qui imposent ce drone.
    worlds: Vec<Environment>,
}

impl Referee {
    pub fn new(setup: Arc<GameSetup>, sim: &Sim, ns: u64) -> Result<Self, GameError> {
        let p = sim.params();
        let (course, zone, body) = (setup.course.clone(), setup.zone, body(p));
        let game = match (&setup.chase, &setup.play) {
            (Some(chase), _) => Game::chase(chase.clone(), course, zone, body, ns)?,
            (None, Play::Mode(m)) => Game::new(m.clone(), course, zone, body, ns)?,
            (None, Play::Lesson(l)) => Game::teach(l.clone(), course, zone, body, ns)?,
        };
        let mut referee = Self {
            setup,
            game,
            calm: calm(),
            shipped: DRONES.contains(&&*p.physics_hash()),
            worlds: worlds(p),
        };
        referee.judge(sim);
        Ok(referee)
    }

    /// Après [`Sim::advance`]. `late_ns` : retard abandonné juste avant ce pas.
    pub fn step(
        &mut self,
        sim: &Sim,
        done: &TickOutput,
        pilot: &Pilot,
        late_ns: u64,
        out: &mut Events,
    ) -> Option<Request> {
        if done.unstable {
            self.respawned(sim, Return::Unstable, out);
            return None;
        }
        let flying = sim.phase() == Phase::Flying;
        if flying {
            self.game.lost(late_ns);
        } else if sim.phase() == Phase::Frozen {
            self.game.frozen();
        }
        let request = self.game.step(&tick(sim, done, pilot), out);
        self.taught(out);
        request
    }

    fn taught(&mut self, out: &mut Events) {
        out.extend(self.game.lesson_event().map(GameEvent::Lesson));
    }

    fn respawned(&mut self, sim: &Sim, why: Return, out: &mut Events) {
        let mut respawn = Events::new();
        self.game.respawned(why, &mut respawn);
        // La fin de l'essai interrompu, puis le retour au départ.
        self.taught(out);
        out.extend(respawn);
        // Les dégâts demandés prennent effet ici.
        self.judge(sim);
    }

    /// Ce qui empêche de classer un temps, d'après les conditions du vol.
    fn judge(&mut self, sim: &Sim) {
        let (env, wind) = sim.environment();
        let mut all = Reasons::default();
        if sim.damage().is_on() {
            all |= Reasons::DAMAGE;
        }
        let scenario = sim.weather().map(|w| &w.setup().scenario);
        if wind != DVec3::ZERO || scenario.is_some_and(|s| Some(s) != self.calm.as_ref()) {
            all |= Reasons::WEATHER;
        }
        if !self.worlds.contains(env) {
            all |= Reasons::WORLD;
        }
        if !self.shipped {
            all |= Reasons::PHYSICS;
        }
        self.game.conditions(all);
    }

    /// Où reprendre une poursuite si le joueur le demande maintenant.
    pub fn again(&self) -> Option<Spot> {
        self.game.again()
    }

    pub fn ns(&self) -> u64 {
        self.game.ns()
    }

    pub fn is_fresh(&self) -> bool {
        self.game.is_fresh()
    }

    pub fn view(&self) -> GameView {
        self.game.view()
    }
}

/// Demande qui pose le drone à cette place de reprise.
pub(crate) fn reset_to(spot: Spot) -> SimCommand {
    SimCommand::ResetTo(Pose {
        ground: spot.ground,
        yaw: spot.yaw,
    })
}

/// Suit une demande et prévient les règles.
pub(crate) fn apply(sim: &mut Sim, referee: Option<&mut Referee>, c: SimCommand, out: &mut Events) {
    let respawn = match c {
        SimCommand::Restarted => Some(Return::Betaflight),
        SimCommand::Reset if sim.is_frozen() => Some(Return::Betaflight),
        SimCommand::Reset => Some(Return::Asked),
        _ => None,
    };
    let resumed = matches!(c, SimCommand::ResetTo(_));
    if c == SimCommand::Upright {
        let Some(r) = referee else {
            return sim.apply(c);
        };
        // En vol libre, comme le pilote qui ramasse son drone : à côté s'il le faut, et jamais de
        // retour au départ sans demande. Dans une épreuve, un déplacement changerait le tour.
        let free = r.game.is_free_flight();
        let done = if free { sim.turn_over() } else { sim.upright() };
        if done {
            r.game.uprighted(sim.state().position, out);
        } else if free {
            out.push(GameEvent::NoRoom { home: false });
        } else {
            sim.reset();
            r.respawned(sim, Return::Asked, out);
            // Après le retour, qui efface les messages d'avant.
            out.push(GameEvent::NoRoom { home: true });
        }
        return;
    }
    if c == SimCommand::TurnOver {
        // Refusé : rien ne bouge, et `Session` l'a dit. Jamais de retour au départ ici.
        if sim.turn_over()
            && let Some(r) = referee
        {
            r.game.uprighted(sim.state().position, out);
        }
        return;
    }
    let changes = matches!(c, SimCommand::Environment(_) | SimCommand::Weather(_));
    let accepted = changes && !sim.maybe_armed();
    sim.apply(c);
    let Some(r) = referee else { return };
    if let Some(why) = respawn {
        r.respawned(sim, why, out);
    } else if resumed {
        r.game.resumed(out);
        r.judge(sim);
    } else if accepted {
        r.judge(sim);
        r.taught(out);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::journal::GameInput;
    use crate::sim::{Checkpoint, Pose, SimConfig};
    use crate::{ARM_CHANNEL, Header, Recorder, Replay, TickInput};
    use drone_core::World;
    use drone_course::{Direction, Gate, GateKind, Pass, Start};
    use drone_rules::{Device, Flight, GameEvent, Lesson, LessonEvent, Outcome};
    use glam::DQuat;
    use weather::{Setup, Weather};

    const RACE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");

    /// Un cadre couché à 3 m du sol : un tour monte à travers, puis redescend.
    pub fn setup() -> GameSetup {
        let gate = Gate {
            id: "a".into(),
            kind: GateKind::Gate,
            center_m: [0.0, 0.0, 3.0],
            azimuth_deg: 0.0,
            tilt_deg: 90.0,
            width_m: 10.0,
            height_m: 10.0,
            side: None,
        };
        let pass = |direction| Pass {
            gate: "a".into(),
            direction,
        };
        GameSetup {
            play: Play::Mode(Arc::new(Mode::from_toml(RACE, "etherfpv.base").unwrap())),
            course: Arc::new(Course {
                schema: 1,
                start: Start {
                    position_m: [0.0; 3],
                    azimuth_deg: 0.0,
                },
                gates: vec![gate],
                passes: vec![pass(Direction::Forward), pass(Direction::Backward)],
                finish: 0,
                default_laps: 1,
            }),
            zone: Some(Zone {
                min: [-80.1; 2],
                max: [80.3; 2],
            }),
            chase: None,
        }
    }

    type Told = Vec<(u64, GameEvent)>;

    /// Comme la boucle de vol : 22 s de montées et descentes, avec tout ce que les règles lisent.
    /// `record` : pas où commence le journal.
    fn fly(name: &str, with_game: bool, record: u32) -> (Told, Checkpoint, Vec<u8>) {
        let game = with_game.then(setup);
        fly_with(name, game, &[11_000], &[], Some(11_500), record)
    }

    /// `resets` : retours au départ, suivis d'une seconde désarmé ; ceux de `crashes` par une relance de
    /// Betaflight. `wind` : pas où la brise arrive.
    fn fly_with(
        name: &str,
        game: Option<GameSetup>,
        resets: &[u32],
        crashes: &[u32],
        wind: Option<u32>,
        record: u32,
    ) -> (Told, Checkpoint, Vec<u8>) {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let config = SimConfig {
            params: drone_params::DroneParams::from_toml(text).unwrap(),
            world: World::flat(0.0),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 3,
            damage: crate::Level::Off,
        };
        let path = std::env::temp_dir().join(format!("{name}-{}.dsvol", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut journal = None;
        let mut sim = Sim::new(config);
        sim.enter(game.as_ref());
        let referee = |g| Referee::new(Arc::new(g), &sim, 0).unwrap();
        let mut referee = game.map(referee);
        let (mut told, mut times) = (vec![], vec![]);
        let breeze = include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml");
        let breeze = Weather::new(Setup {
            scenario: Scenario::from_toml(breeze).unwrap(),
            seed: 5,
            shelter: 1.0,
            ground_z_m: 0.0,
        });
        let breeze = Arc::new(breeze.unwrap());
        for k in 0..22_000u32 {
            if k == record {
                let header = Header::new(sim.config(), [0; 32]);
                journal = Some(Recorder::create(&path, &header).unwrap());
            }
            let mut recorder = journal.as_mut().map(|(r, _)| r);
            let mut events = Events::new();
            let command = match k {
                4_000 => Some(SimCommand::Pause(true)),
                4_700 => Some(SimCommand::Pause(false)),
                _ if crashes.contains(&k) => Some(SimCommand::Restarted),
                _ if resets.contains(&k) => Some(SimCommand::Reset),
                _ if wind == Some(k) => Some(SimCommand::Weather(Some(breeze.clone()))),
                _ => None,
            };
            if let Some(c) = command {
                if let Some(r) = &mut recorder {
                    r.command(&c);
                }
                apply(&mut sim, referee.as_mut(), c, &mut events);
            }
            let armed = !resets.iter().any(|r| (*r..r + 1_000).contains(&k));
            // Suit une hauteur qui monte et descend de 2 m autour du cadre.
            let t = f64::from(k) * 1e-3;
            let s = sim.state();
            let push = 3.0 + 2.0 * (2.0 * t).sin() - s.position.z;
            let throttle = (0.2 + 0.1 * push - 0.05 * s.velocity.z).clamp(0.02, 0.9);
            let mut rc = [1500; 16];
            rc[ARM_CHANNEL] = if armed { 2000 } else { 1000 };
            let input = TickInput {
                motors: Some([if armed { throttle as f32 } else { 0.0 }; 4]),
                rc: Some(rc),
                estimated_tilt: Some(0.0),
            };
            let pilot = Pilot {
                armed,
                assisted: k == 6_000,
                switch_up: armed,
                device: Device::Radio,
                blocks: 0,
            };
            let late_ns = if k == 9_000 { 21_000_000 } else { 0 };
            if let Some(r) = &mut recorder {
                let game = referee.as_ref().map(|referee| GameInput {
                    referee,
                    pilot,
                    late_ns,
                });
                r.tick_in_game(&mut sim, &input, game);
                r.wait_for_disk();
            }
            let step = sim.steps();
            told.extend(events.drain(..).map(|e| (step, e)));
            let done = sim.advance(&input);
            if let Some(r) = &mut referee {
                r.step(&sim, &done, &pilot, late_ns, &mut events);
                times.push(r.ns());
            }
            let step = sim.steps();
            told.extend(events.into_iter().map(|e| (step, e)));
        }
        // L'affichage calcule entre deux temps : un recul déborderait.
        assert!(times.is_sorted(), "le temps de jeu a reculé");
        let (recorder, writer) = journal.unwrap();
        drop(recorder);
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        (told, sim.checkpoint(), bytes)
    }

    fn replay(bytes: &[u8]) -> Told {
        let mut replay = Replay::new(bytes, World::flat(0.0), [0; 32]).unwrap();
        assert!(replay.run_to_end().unwrap() > 1_000);
        replay.poll_game()
    }

    /// Sol, et une étagère à `shelf` mètres au-dessus.
    pub fn under(shelf: f32) -> World {
        use dscol::{Instance, Material, Mesh, Scene};
        let plane = |z: f32| Mesh {
            vertices: vec![
                [-9.0, -9.0, z],
                [9.0, -9.0, z],
                [9.0, 9.0, z],
                [-9.0, 9.0, z],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            triangle_materials: vec![0; 2],
        };
        let place = |mesh: u32| Instance {
            mesh,
            object_id: mesh.into(),
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        };
        let scene = Scene {
            materials: vec![Material {
                id: 1,
                restitution: 0.3,
                friction: 0.5,
            }],
            meshes: vec![plane(0.0), plane(shelf)],
            instances: vec![place(0), place(1)],
            ..Scene::default()
        };
        World::from_scene(&scene).unwrap()
    }

    /// Petit drone sur le dos, désarmé, à 1 m du départ ; suivi comme dans la boucle de vol.
    fn overturned(name: &str, world: World) -> (Told, Sim) {
        overturned_in(name, world, setup())
    }

    fn overturned_in(name: &str, world: World, setup: GameSetup) -> (Told, Sim) {
        let text = include_str!(
            "../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"
        );
        let mut sim = Sim::new(SimConfig {
            params: DroneParams::from_toml(text).unwrap(),
            world: world.clone(),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 3,
            damage: crate::Level::Off,
        });
        let input = TickInput {
            motors: Some([0.0; 4]),
            rc: Some([1000; 16]),
            estimated_tilt: Some(0.0),
        };
        sim.advance(&input);
        let mut state = *sim.state();
        state.position = DVec3::new(1.0, 0.0, 0.03);
        state.attitude = DQuat::from_rotation_z(0.7) * DQuat::from_rotation_x(3.1);
        state.battery.soc = 0.5;
        sim.set_state(state);

        let mut referee = Referee::new(Arc::new(setup), &sim, 0).unwrap();
        let path = std::env::temp_dir().join(format!("{name}-{}.dsvol", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let header = Header::new(sim.config(), [0; 32]);
        let (mut recorder, writer) = Recorder::create(&path, &header).unwrap();
        let (mut told, pilot) = (vec![], Pilot::default());
        for _ in 0..5_000 {
            let game = GameInput {
                referee: &referee,
                pilot,
                late_ns: 0,
            };
            recorder.tick_in_game(&mut sim, &input, Some(game));
            recorder.wait_for_disk();
            let done = sim.advance(&input);
            let mut events = Events::new();
            let request = referee.step(&sim, &done, &pilot, 0, &mut events);
            if let Some(r) = request {
                assert_eq!(r, Request::Upright);
                recorder.command(&SimCommand::Upright);
                apply(
                    &mut sim,
                    Some(&mut referee),
                    SimCommand::Upright,
                    &mut events,
                );
            }
            let step = sim.steps();
            told.extend(events.into_iter().map(|e| (step, e)));
        }
        drop(recorder);
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let mut replay = Replay::new(&bytes, world, [0; 32]).unwrap();
        replay.run_to_end().unwrap();
        assert_eq!(replay.poll_game(), told);
        assert!(replay.sim().checkpoint() == sim.checkpoint());
        (told, sim)
    }

    #[test]
    fn an_overturned_small_drone_is_put_upright_where_it_lies() {
        let (told, mut sim) = overturned("dos", under(1.0));
        let events: Vec<_> = told.iter().map(|t| t.1).collect();
        assert_eq!(events, [GameEvent::Upright { added_ns: 0 }]);
        let s = sim.state();
        assert_eq!(sim.phase(), Phase::Flying);
        assert!((s.attitude * DVec3::Z).z > 0.99, "{}", s.attitude);
        assert!(s.position.distance(DVec3::X) < 0.1, "{}", s.position);
        let ahead = s.attitude * DVec3::X;
        assert!((ahead.y.atan2(ahead.x) - 0.7).abs() < 0.2, "{ahead}");
        assert!(s.battery.soc < 0.51, "la batterie est redevenue pleine");
        // Moteurs au ralenti, encore immobile : le jeu n'y touche pas.
        let mut input = TickInput {
            motors: Some([0.05; 4]),
            rc: Some([1000; 16]),
            estimated_tilt: Some(0.0),
        };
        sim.advance(&input);
        assert!(sim.is_still() && !sim.upright());
        input.motors = Some([0.0; 4]);
        sim.advance(&input);
        assert!(sim.is_still() && sim.upright());
    }

    #[test]
    fn under_a_low_shelf_it_goes_home_and_the_pilot_knows_why() {
        let (told, sim) = overturned("etagere", under(0.07));
        let events: Vec<_> = told.iter().map(|t| t.1).collect();
        assert_eq!(
            events,
            [GameEvent::Respawn, GameEvent::NoRoom { home: true }]
        );
        assert!(sim.state().position.length() < 0.1);
    }

    /// En vol libre, jamais de retour au départ sans demande : le pilote apprend qu'il n'y a pas
    /// la place, une seule fois, et le drone reste où il est tombé.
    #[test]
    fn in_free_flight_under_a_low_shelf_it_stays_and_the_pilot_knows_why() {
        let free = include_str!("../../../../extensions/etherfpv.base/data/modes/vol-libre.toml");
        let mut game = setup();
        game.play = Play::Mode(Arc::new(Mode::from_toml(free, "etherfpv.base").unwrap()));
        let (told, sim) = overturned_in("etagere-libre", under(0.07), game);
        let events: Vec<_> = told.iter().map(|t| t.1).collect();
        assert_eq!(events, [GameEvent::NoRoom { home: false }]);
        let s = sim.state();
        assert!(s.position.distance(DVec3::X) < 0.1, "{}", s.position);
        assert!((s.attitude * DVec3::Z).z < 0.0, "{}", s.attitude);
    }

    #[test]
    fn the_replay_gives_the_same_laps_to_the_nanosecond() {
        let (told, _, bytes) = fly("jeu-entier", true, 0);
        let laps: Vec<_> = told
            .iter()
            .filter_map(|(_, e)| match e {
                GameEvent::Lap { lap, .. } => Some(*lap),
                _ => None,
            })
            .collect();
        // Le vol contient bien ce que le journal doit garder.
        assert!(
            laps.iter().any(|l| l.flight == Flight::Assisted),
            "{laps:?}"
        );
        assert!(laps.iter().any(|l| l.unranked == Reasons::SLOWED));
        assert!(laps.iter().any(|l| l.unranked == Reasons::WEATHER));
        assert!(laps.iter().any(|l| l.unranked == Reasons::default()));
        assert_eq!(replay(&bytes), told);
    }

    /// Course contre l'ordinateur : tombé au 2e tour puis ramené au départ, le joueur retrouve le
    /// vent de son adversaire au même instant. Seul en vol, les rafales repartent de zéro.
    #[test]
    fn a_racer_sent_back_keeps_the_wind_of_its_rivals() {
        let versus =
            include_str!("../../../../extensions/etherfpv.base/data/modes/course-ordinateur.toml");
        let versus = Mode::from_toml(versus, "etherfpv.base").unwrap();
        let mut race = setup();
        race.play = Play::Mode(Arc::new(versus));
        assert!(race.has_rivals() && !setup().has_rivals());
        for (name, game, shared) in [("vent-course", race, true), ("vent-seul", setup(), false)] {
            let fly = |name: &str, resets: &[u32]| {
                let game = Some(game.clone());
                fly_with(name, game, resets, &[], Some(500), 0)
            };
            // L'adversaire a la même boucle, sans chute. Au pas 0, un départ désarmé, que la météo exige.
            let rival = fly(&format!("{name}-adversaire"), &[0]);
            let (told, end, bytes) = fly(name, &[0, 11_000]);
            let laps = told
                .iter()
                .filter(|(k, e)| *k < 11_000 && matches!(e, GameEvent::Lap { .. }));
            assert!(laps.count() >= 1, "{told:?}");
            assert!(
                told.iter()
                    .any(|(k, e)| *k >= 11_000 && *e == GameEvent::Respawn)
            );
            let time = |bytes: &[u8]| {
                let mut replay = Replay::new(bytes, World::flat(0.0), [0; 32]).unwrap();
                replay.run_to_end().unwrap();
                (replay.sim().weather_steps(), replay.sim().checkpoint())
            };
            let (mine, replayed) = time(&bytes);
            assert!(replayed == end, "rejeu");
            assert_eq!(mine == time(&rival.2).0, shared, "{name} : {mine}");
            assert!(mine > 5_000 && (shared || mine < 11_000), "{mine}");
        }
    }

    #[test]
    fn a_journal_begun_in_flight_speaks_after_the_next_respawn() {
        let (told, _, bytes) = fly("jeu-en-route", true, 7_500);
        let respawn = told.iter().position(|(_, e)| *e == GameEvent::Respawn);
        let after = &told[respawn.unwrap()..];
        assert!(after.len() > 5);
        assert_eq!(replay(&bytes), after);
    }

    #[test]
    fn the_rules_do_not_touch_the_flight() {
        let (told, with, _) = fly("jeu-avec", true, 0);
        let (none, without, bytes) = fly("jeu-sans", false, 0);
        assert!(!told.is_empty() && none.is_empty());
        assert!(with == without, "état final différent");
        assert_eq!(replay(&bytes), []);
    }

    /// Betaflight muet, puis calcul impossible : la boucle et le rejeu préviennent les règles.
    #[test]
    fn a_freeze_and_an_impossible_state_reach_the_rules() {
        let mut sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let mut r = Referee::new(Arc::new(setup()), &sim, 0).unwrap();
        let pilot = Pilot {
            armed: true,
            device: Device::Radio,
            ..Pilot::default()
        };
        let mut told = Events::new();
        let mut go = |sim: &mut Sim, z: f64, motors: bool, r: &mut Referee| {
            let mut s = *sim.state();
            s.position = DVec3::Z * z;
            sim.set_state(s);
            let input = TickInput {
                motors: motors.then_some([0.0; 4]),
                rc: Some([1000; 16]),
                estimated_tilt: None,
            };
            let done = sim.advance(&input);
            r.step(sim, &done, &pilot, 0, &mut told);
            std::mem::take(&mut told)
        };
        go(&mut sim, 2.9, true, &mut r);
        go(&mut sim, 3.1, true, &mut r);
        assert!(r.view().lap_start_ns.is_some());
        assert_eq!(r.view().unranked, Reasons::default());
        for _ in 0..40 {
            go(&mut sim, 5.0, false, &mut r);
        }
        assert_eq!(sim.phase(), Phase::Frozen);
        assert_eq!(r.view().unranked, Reasons::FROZEN);
        go(&mut sim, 5.0, true, &mut r);
        let events = go(&mut sim, f64::NAN, true, &mut r);
        assert_eq!(events.as_slice(), [GameEvent::Respawn]);
        assert_eq!(r.view().lap_start_ns, None);
    }

    /// Monter à 1,8 m en 0,5 s. Tous les essais partent du sol : le premier conseil arrive au
    /// cinquième, et le second avant.
    pub fn lesson_setup() -> GameSetup {
        let text = r#"
schema = 1
id = "essai"
kind = "lesson"
ranked = false
text = { fr = "a", en = "b" }
[setup]
world = "etherfpv.base/terre"
map = "terrain"
drone = "drone"
weather = "calme"
flight_mode = "acro"
time_limit_s = 0.5
[[step]]
text = { fr = "a", en = "b" }
success = [{ measure = "height_m", min = 1.0 }]
[[step]]
text = { fr = "a", en = "b" }
success = [{ measure = "height_m", min = 1.8 }]
[[advice]]
when = { measure = "height_m", max = 0.5 }
count = 5
last = 5
text = { fr = "souvent", en = "often" }
[[advice]]
when = { measure = "height_m", max = 1.5 }
text = { fr = "bas", en = "low" }
[repeat]
needed = 1
last = 1
"#;
        let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap();
        GameSetup {
            play: Play::Lesson(Arc::new(lesson)),
            ..setup()
        }
    }

    const TRIES: [u32; 10] = [
        2_000, 4_000, 6_000, 8_000, 10_000, 12_000, 14_000, 16_000, 18_000, 20_000,
    ];

    fn ends(told: &Told) -> Vec<(Outcome, Option<u32>, u8, u8)> {
        let end = |(_, e): &(u64, GameEvent)| match e {
            GameEvent::Lesson(LessonEvent::TryEnd {
                outcome,
                advice,
                seen,
                of,
            }) => Some((*outcome, *advice, *seen, *of)),
            _ => None,
        };
        told.iter().filter_map(end).collect()
    }

    #[test]
    fn the_replay_teaches_the_same_lesson_at_the_same_step() {
        let (told, _, bytes) = fly_with("lecon", Some(lesson_setup()), &TRIES, &[], None, 0);
        let all = ends(&told);
        println!("{all:?}");
        assert!(all.iter().any(|e| e.0 == Outcome::Success), "{all:?}");
        assert!(all.iter().any(|e| e.1 == Some(0)), "{all:?}");
        assert!(all.iter().any(|e| e.1 == Some(1)), "{all:?}");
        assert_eq!(replay(&bytes), told);
    }

    /// Journal commencé après quelques essais, en vol ou juste au retour au départ : le rejeu tait
    /// les conseils qui comptaient sur eux, et n'en dit jamais un autre.
    #[test]
    fn a_journal_begun_after_some_tries_never_gives_another_advice() {
        for record in [3_700, 4_000, 5_500] {
            let name = format!("lecon-{record}");
            // Une panne ne compte dans aucun conseil : elle ne rapproche pas du premier conseil sûr.
            let crash = [7_300, 9_300, 11_300]; // en plein essai
            let setup = Some(lesson_setup());
            let (told, _, bytes) = fly_with(&name, setup, &TRIES, &crash, None, record);
            let again = replay(&bytes);
            assert!(
                again.iter().all(|e| told.contains(e)),
                "{record} : {again:?}"
            );
            let (before, after) = (ends(&told), ends(&again));
            assert!(!after.is_empty() && after.len() + 4 <= before.len());
            assert!(before.ends_with(&after));
            let failures = before.iter().filter(|e| e.0 == Outcome::Betaflight);
            assert_eq!(failures.count(), 3, "{before:?}");
        }
    }

    /// Une leçon lit les vrais manches à chaque pas, même ceux où rien ne part vers Betaflight,
    /// et l'attitude du drone.
    #[test]
    fn a_lesson_sees_sticks_and_attitude_at_every_step() {
        let text = r#"
schema = 1
id = "essai"
kind = "lesson"
ranked = false
text = { fr = "a", en = "b" }
[setup]
world = "etherfpv.base/terre"
map = "terrain"
drone = "drone"
weather = "calme"
flight_mode = "any"
time_limit_s = 60.0
[[step]]
text = { fr = "a", en = "b" }
success = [
    { measure = "axis_moved", target = "roll", min = 0.499, max = 0.501, for_s = 0.01 },
    { measure = "axis_moved", target = "yaw", min = -0.801, max = -0.799, for_s = 0.01 },
    { measure = "tilt_deg", min = 28, max = 29, for_s = 0.01 },
]
[repeat]
needed = 1
last = 1
"#;
        let mut sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let mut r = Referee::new(Arc::new(setup()), &sim, 0).unwrap();
        let lesson = Arc::new(Lesson::from_toml(text, "etherfpv.base").unwrap());
        let body = Body {
            mass_kg: 0.5,
            radius_m: 0.2,
        };
        r.game = Game::teach(lesson, r.setup.course.clone(), None, body, 0).unwrap();
        let pilot = Pilot {
            armed: true,
            ..Pilot::default()
        };
        let mut rc = [1500; 16];
        (rc[0], rc[3]) = (1750, 1100);
        let mut told = vec![];
        for _ in 0..150 {
            let mut s = *sim.state();
            s.position = DVec3::Z * 5.0;
            s.attitude = glam::DQuat::from_rotation_x(0.5);
            s.velocity = DVec3::ZERO;
            sim.set_state(s);
            let input = TickInput {
                motors: Some([0.0; 4]),
                rc: Some(rc),
                estimated_tilt: None,
            };
            let done = sim.advance(&input);
            let mut events = Events::new();
            r.step(&sim, &done, &pilot, 0, &mut events);
            told.extend(events.into_iter().map(|e| (0, e)));
        }
        let ends: Vec<_> = ends(&told).iter().map(|e| e.0).collect();
        assert_eq!(ends, [Outcome::Success]);
    }

    /// Vol, chute, reprise à une autre place, second vol : le journal redonne toute la partie.
    #[test]
    fn a_chase_with_a_restart_is_replayed() {
        let (_, course) = crate::chase::tests::round();
        let chase = Arc::new(crate::chase::tests::setup(&World::flat(0.0)));
        let setup = GameSetup {
            course: Arc::new(course),
            chase: Some(chase),
            ..setup()
        };
        let mut sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let mut referee = Referee::new(Arc::new(setup), &sim, 0).unwrap();
        let path = std::env::temp_dir().join(format!("poursuite-{}.dsvol", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let header = Header::new(sim.config(), [0; 32]);
        let (mut recorder, writer) = Recorder::create(&path, &header).unwrap();
        let (mut told, mut resumed) = (vec![], None);
        for k in 0..16_000u32 {
            // Il monte, tombe de haut, puis coupe tout ; après la reprise, il remonte.
            let since = resumed.map_or(k, |at| k - at);
            let armed = match resumed {
                None => since < 2_500,
                Some(_) => since > 1_000,
            };
            let climbs = resumed.is_some() || since < 700;
            let push = if armed && climbs { 0.35 } else { 0.0 };
            let mut rc = [1500; 16];
            rc[ARM_CHANNEL] = if armed { 2000 } else { 1000 };
            let input = TickInput {
                motors: Some([push; 4]),
                rc: Some(rc),
                estimated_tilt: Some(0.0),
            };
            let pilot = Pilot {
                armed,
                switch_up: armed,
                ..Pilot::default()
            };
            let game = GameInput {
                referee: &referee,
                pilot,
                late_ns: 0,
            };
            recorder.tick_in_game(&mut sim, &input, Some(game));
            recorder.wait_for_disk();
            let done = sim.advance(&input);
            let mut events = Events::new();
            let request = referee.step(&sim, &done, &pilot, 0, &mut events);
            if let Some(Request::Again(spot)) = request {
                assert!(resumed.replace(k).is_none());
                let c = reset_to(spot);
                recorder.command(&c);
                apply(&mut sim, Some(&mut referee), c, &mut events);
            }
            let step = sim.steps();
            told.extend(events.into_iter().map(|e| (step, e)));
        }
        drop(recorder);
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let view = referee.view();
        let chase = view.chase.unwrap();
        assert!(resumed.is_some() && chase.again == 0 && chase.go_ns.is_some());
        let count = |e: GameEvent| told.iter().filter(|(_, t)| *t == e).count();
        assert_eq!(
            (count(GameEvent::Takeoff), count(GameEvent::Respawn)),
            (2, 1)
        );

        let mut replay = Replay::new(&bytes, World::flat(0.0), [0; 32]).unwrap();
        assert_eq!(replay.run_to_end(), Ok(16_000));
        assert_eq!(replay.poll_game(), told);
        assert_eq!(replay.game_view(), Some(view));
        assert!(replay.sim().checkpoint() == sim.checkpoint());
    }

    /// Un drone posé touche le sol assez souvent pour que les règles le croient posé : jamais
    /// décollé, même armé.
    #[test]
    fn a_resting_drone_never_takes_off() {
        let mut sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        let mut r = Referee::new(Arc::new(setup()), &sim, 0).unwrap();
        let pilot = Pilot {
            armed: true,
            switch_up: true,
            device: Device::Radio,
            ..Pilot::default()
        };
        let (mut free, mut longest) = (0, 0);
        for k in 0..5_000 {
            let input = TickInput {
                motors: Some([0.0; 4]),
                rc: Some([1000; 16]),
                estimated_tilt: None,
            };
            let done = sim.advance(&input);
            free = if done.impulse > 0.0 { 0 } else { free + 1 };
            // La première seconde, le drone se tasse sur ses pieds.
            if k > 1_000 {
                longest = longest.max(free);
            }
            let mut events = Events::new();
            r.step(&sim, &done, &pilot, 0, &mut events);
            assert!(!events.contains(&GameEvent::Takeoff), "pas {k}");
        }
        // `CONTACT_STEPS` des leçons.
        assert!(longest < 20, "{longest} pas sans contact au repos");
    }

    pub fn drone() -> String {
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml")
            .into()
    }

    pub fn still_sim(drone: &str, env: Environment, wind: DVec3) -> Sim {
        Sim::new(SimConfig {
            params: drone_params::DroneParams::from_toml(drone).unwrap(),
            world: World::flat(0.0),
            env,
            wind,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 1,
            damage: crate::Level::Off,
        })
    }

    /// Raisons affichées au départ.
    fn at_start(sim: &Sim) -> Reasons {
        let r = Referee::new(Arc::new(setup()), sim, 0).unwrap();
        let mut all = r.view().unranked;
        // Pas encore de radio dans cet essai.
        assert!(all.contains(Reasons::DEVICE));
        all.0 &= !Reasons::DEVICE.0;
        all
    }

    /// Le vent seul n'est pas un autre monde.
    #[test]
    fn a_plain_wind_is_named_as_weather() {
        let sim = still_sim(&drone(), Environment::default(), DVec3::X);
        assert_eq!(at_start(&sim), Reasons::WEATHER);
    }

    /// Une extension peut appeler « calme » n'importe quelle météo.
    #[test]
    fn calm_is_judged_on_its_content() {
        let calm = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");
        let false_calm = calm.replace("wind_mps = 0.0", "wind_mps = 9.0");
        let false_calm = false_calm.replace("gust_mps = 0.0", "gust_mps = 9.0");
        for (text, expected) in [(calm, Reasons::default()), (&false_calm, Reasons::WEATHER)] {
            let w = Weather::new(Setup {
                scenario: Scenario::from_toml(text).unwrap(),
                seed: 5,
                shelter: 0.0,
                ground_z_m: 0.0,
            });
            let mut sim = still_sim(&drone(), Environment::default(), DVec3::ZERO);
            sim.set_weather(Some(Arc::new(w.unwrap()))).unwrap();
            assert_eq!(at_start(&sim), expected);
        }
    }

    /// Tous les drones livrés sont classés, et une fiche retouchée ne l'est pas.
    #[test]
    fn only_shipped_drones_are_ranked() {
        let base = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../extensions/etherfpv.base"
        );
        let base = crate::catalog::ContentCatalog::open(base.as_ref()).unwrap();
        let shipped = base.entries().iter().filter(|e| e.kind == "drone");
        let mut count = 0;
        for e in shipped {
            let params = base.drone(&e.id).unwrap().params;
            let sim = |p: &drone_params::DroneParams| {
                still_sim(&p.to_toml(), Environment::default(), DVec3::ZERO)
            };
            assert_eq!(at_start(&sim(&params)), Reasons::default(), "{}", e.id);
            let mut mine = params;
            mine.body.mass_kg *= 0.9;
            assert_eq!(at_start(&sim(&mine)), Reasons::PHYSICS, "{}", e.id);
            count += 1;
        }
        assert_eq!(count, 4);
    }

    /// Chaque monde livré classe son drone, et lui seul ; retouché, plus rien n'y est classé.
    #[test]
    fn a_shipped_world_is_ranked_with_its_own_drone() {
        const DRONES: [&str; 2] = [
            include_str!("../../../../extensions/etherfpv.base/data/drones/mars-5kg/physics.toml"),
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"),
        ];
        const OTHER: &str = include_str!(
            "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
        );
        for (text, own, other) in [
            (WORLDS[0], DRONES[0], DRONES[1]),
            (WORLDS[1], DRONES[1], OTHER),
            (WORLDS[2], DRONES[1], OTHER),
        ] {
            let planet = Planet::from_toml(text).unwrap();
            let reasons = |drone: &str, gravity: f64| {
                let p = DroneParams::from_toml(drone).unwrap();
                let mut env = environment(Some(&planet), &p).unwrap();
                env.gravity += gravity;
                at_start(&still_sim(drone, env, DVec3::ZERO))
            };
            assert_eq!(reasons(own, 0.0), Reasons::default(), "{}", planet.id);
            assert_eq!(reasons(own, 0.01), Reasons::WORLD, "{}", planet.id);
            assert_eq!(reasons(other, 0.0), Reasons::WORLD, "{}", planet.id);
        }
    }

    #[test]
    fn each_condition_has_its_reason() {
        let mars = Environment {
            gravity: 3.7,
            ..Environment::default()
        };
        let sim = still_sim(&drone(), mars, DVec3::ZERO);
        assert_eq!(at_start(&sim), Reasons::WORLD);
        let mut hurt = still_sim(&drone(), Environment::default(), DVec3::ZERO);
        assert_eq!(at_start(&hurt), Reasons::default());
        // Suivi à la réapparition : les règles l'apprennent là.
        let mut r = Referee::new(Arc::new(setup()), &hurt, 0).unwrap();
        let mut told = Events::new();
        for c in [
            SimCommand::Damage(crate::Level::Simplified),
            SimCommand::Reset,
        ] {
            apply(&mut hurt, Some(&mut r), c, &mut told);
        }
        assert!(r.view().unranked.contains(Reasons::DAMAGE));
    }
}
