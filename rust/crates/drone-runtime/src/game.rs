//! Règles de jeu branchées sur la simulation, de la même façon en vol et au rejeu. Elles lisent
//! [`Sim`] sans jamais y écrire.
use crate::{Phase, Sim, SimCommand, TickOutput};
use drone_core::{Environment, contact_points};
use drone_course::Course;
use drone_rules::{
    Body, Events, Game, GameError, GameView, Mode, Pilot, Reasons, Request, Tick, Zone,
};
use glam::DVec3;
use std::sync::Arc;

/// Seule météo classée : même vol que sans météo, vent compris.
const CALM: &str = "calme";

/// Mode choisi et ce qu'il doit savoir de la carte.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSetup {
    pub mode: Arc<Mode>,
    pub course: Arc<Course>,
    /// Bords du décor. `None` : sol sans fin.
    pub zone: Option<Zone>,
}

impl GameSetup {
    /// `footprint` : voir `dscol::Scene::footprint`. Aucune carte ne dit sa taille, et l'ajouter
    /// changerait son empreinte ; mais son sol s'arrête là où finit son décor.
    pub fn new(mode: Arc<Mode>, course: Arc<Course>, footprint: Option<[[f64; 2]; 2]>) -> Self {
        let zone = footprint.map(|[min, max]| Zone { min, max });
        Self { mode, course, zone }
    }
}

pub(crate) struct Referee {
    pub setup: Arc<GameSetup>,
    game: Game,
}

impl Referee {
    pub fn new(setup: Arc<GameSetup>, sim: &Sim, ns: u64) -> Result<Self, GameError> {
        let p = sim.params();
        let body = Body {
            mass_kg: p.body.mass_kg,
            radius_m: contact_points(p).map(|r| r.length()).fold(0.0, f64::max),
        };
        let mut game = Game::new(
            setup.mode.clone(),
            setup.course.clone(),
            setup.zone,
            body,
            ns,
        )?;
        game.conditions(reasons(sim));
        Ok(Self { setup, game })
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
            self.respawned(sim, out);
            return None;
        }
        let flying = sim.phase() == Phase::Flying;
        if flying {
            self.game.lost(late_ns);
        } else if sim.phase() == Phase::Frozen {
            self.game.frozen();
        }
        let tick = Tick {
            flying,
            position: sim.state().position,
            velocity: sim.state().velocity,
            impulse: done.impulse,
            pilot,
        };
        self.game.step(&tick, out)
    }

    fn respawned(&mut self, sim: &Sim, out: &mut Events) {
        self.game.respawned(out);
        // Les dégâts demandés prennent effet ici.
        self.game.conditions(reasons(sim));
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

/// Suit une demande et prévient les règles.
pub(crate) fn apply(sim: &mut Sim, referee: Option<&mut Referee>, c: SimCommand, out: &mut Events) {
    let respawn = matches!(c, SimCommand::Reset | SimCommand::Restarted);
    let changes = matches!(c, SimCommand::Environment(_) | SimCommand::Weather(_));
    let accepted = changes && !sim.maybe_armed();
    sim.apply(c);
    match referee {
        Some(r) if respawn => r.respawned(sim, out),
        Some(r) if accepted => r.game.conditions(reasons(sim)),
        _ => {}
    }
}

/// Ce qui empêche de classer un temps, d'après les conditions du vol.
fn reasons(sim: &Sim) -> Reasons {
    let (env, wind) = sim.environment();
    let mut all = Reasons::default();
    if sim.damage().is_on() {
        all |= Reasons::DAMAGE;
    }
    if sim.weather().is_some_and(|w| w.setup().scenario.id != CALM) {
        all |= Reasons::WEATHER;
    }
    if *env != Environment::default() || wind != DVec3::ZERO {
        all |= Reasons::WORLD;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::GameInput;
    use crate::sim::{Checkpoint, Pose, SimConfig};
    use crate::{ARM_CHANNEL, Header, Recorder, Replay, TickInput};
    use drone_core::World;
    use drone_course::{Direction, Gate, GateKind, Pass, Start};
    use drone_rules::{Device, Flight, GameEvent};
    use weather::{Scenario, Setup, Weather};

    const RACE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");

    /// Un cadre couché à 3 m du sol : un tour monte à travers, puis redescend.
    fn setup() -> GameSetup {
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
            mode: Arc::new(Mode::from_toml(RACE, "etherfpv.base").unwrap()),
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
        }
    }

    type Told = Vec<(u64, GameEvent)>;

    /// Comme la boucle de vol : 22 s de montées et descentes, avec tout ce que les règles lisent.
    /// `record` : pas où commence le journal.
    fn fly(name: &str, with_game: bool, record: u32) -> (Told, Checkpoint, Vec<u8>) {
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
        let referee = Referee::new(Arc::new(setup()), &sim, 0).unwrap();
        let mut referee = with_game.then_some(referee);
        let mut told = vec![];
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
                11_000 => Some(SimCommand::Reset),
                11_500 => Some(SimCommand::Weather(Some(breeze.clone()))),
                _ => None,
            };
            if let Some(c) = command {
                if let Some(r) = &mut recorder {
                    r.command(&c);
                }
                apply(&mut sim, referee.as_mut(), c, &mut events);
            }
            let armed = !(11_000..12_000).contains(&k);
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
            }
            let step = sim.steps();
            told.extend(events.into_iter().map(|e| (step, e)));
        }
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

    #[test]
    fn each_condition_has_its_reason() {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let sim = |damage, gravity| {
            Sim::new(SimConfig {
                params: drone_params::DroneParams::from_toml(text).unwrap(),
                world: World::flat(0.0),
                env: Environment {
                    gravity,
                    ..Environment::default()
                },
                wind: DVec3::ZERO,
                start: Pose {
                    ground: DVec3::ZERO,
                    yaw: 0.0,
                },
                seed: 1,
                damage,
            })
        };
        let earth = Environment::default().gravity;
        let calm = include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml");
        let calm = Weather::new(Setup {
            scenario: Scenario::from_toml(calm).unwrap(),
            seed: 5,
            shelter: 0.0,
            ground_z_m: 0.0,
        });
        let mut quiet = sim(crate::Level::Off, earth);
        assert_eq!(reasons(&quiet), Reasons::default());
        quiet.set_weather(Some(Arc::new(calm.unwrap()))).unwrap();
        assert_eq!(reasons(&quiet), Reasons::default());
        let hurt = sim(crate::Level::Simplified, earth);
        assert_eq!(reasons(&hurt), Reasons::DAMAGE);
        assert_eq!(reasons(&sim(crate::Level::Off, 3.7)), Reasons::WORLD);
    }
}
