//! Un vol enregistré se rejoue bit à bit, même si le fichier est coupé.
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_runtime::*;
use glam::{DVec3, dvec3};
use std::path::PathBuf;
use std::sync::Arc;

const WORLD_ID: [u8; 32] = [7; 32];
const WORLD: World = World::flat(0.0);

fn config() -> SimConfig {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: WORLD,
        env: Environment::default(),
        wind: dvec3(1.0, 0.3, 0.0),
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.1 + 0.2,
        },
        seed: 9,
        damage: Level::Off,
    }
}

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}

/// Vol agité : enregistrement lancé en route, pause, réapparition, météo, radio perdue.
/// Rend le fichier et l'état final.
fn recorded(name: &str) -> (Vec<u8>, Checkpoint) {
    let path = Dir::new(name).0.join("vol.dsr");
    let mut sim = Sim::new(config());
    let (mut recorder, mut writer) = (None, None);
    let _ = std::fs::remove_file(&path);
    for k in 0..6_500u32 {
        let t = f64::from(k) * 1e-3;
        if k == 700 {
            let header = Header::new(sim.config(), WORLD_ID);
            let (r, w) = Recorder::create(&path, &header).unwrap();
            (recorder, writer) = (Some(r), Some(w));
        }
        let command = match k {
            2_000 => Some(SimCommand::Pause(true)),
            2_300 => Some(SimCommand::Pause(false)),
            3_000 => Some(SimCommand::Reset),
            3_900 => Some(SimCommand::ResetTo(Pose {
                ground: dvec3(1.0 / 3.0, -2.0, 0.0),
                yaw: 0.7,
            })),
            4_200 => Some(SimCommand::Laser { rotor: 1, hits: 2 }),
            5_600 => {
                let env = Environment {
                    gravity: 3.72,
                    rho: 1.0 / 3.0,
                    ..Environment::default()
                };
                Some(SimCommand::Environment(Box::new((
                    env,
                    dvec3(0.1, 0.0, 0.0),
                ))))
            }
            _ => None,
        };
        if let Some(c) = command {
            if let Some(r) = &mut recorder {
                r.command(&c);
            }
            sim.apply(c);
        }
        let armed = k < 5_000;
        let mut rc = [1500u16; 16];
        rc[0] = 1500 + (100.0 * (3.0 * t).sin()) as u16;
        rc[ARM_CHANNEL] = if armed && k > 500 { 2000 } else { 1000 };
        let c = 0.3 + 0.05 * (9.0 * t).sin() as f32;
        let input = TickInput {
            motors: (k % 7 != 0).then_some(if armed {
                [c, c * 1.01, c, c * 0.99]
            } else {
                [0.0; 4]
            }),
            rc: (!(1_500..1_600).contains(&k)).then_some(rc),
            estimated_tilt: (k % 50 == 0).then_some(0.01),
        };
        if let Some(r) = &mut recorder {
            r.tick(&mut sim, &input);
        }
        sim.advance(&input);
    }
    drop(recorder);
    writer.unwrap().finish().unwrap();
    (std::fs::read(&path).unwrap(), sim.checkpoint())
}

#[test]
fn replay_is_bit_exact() {
    let (bytes, end) = recorded("exact");
    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    let steps = replay.run_to_end().unwrap();
    assert_eq!(steps, 5_800);
    assert!(replay.sim().checkpoint() == end, "état final différent");
    assert_eq!(replay.sim().laser(), &[0, 2, 0, 0]);
}

#[test]
fn a_cut_file_plays_up_to_the_cut() {
    let (bytes, _) = recorded("coupe");
    let mut lengths = Vec::new();
    for cut in (0..bytes.len()).step_by(bytes.len() / 60) {
        // Sans en-tête complet, rien à jouer ; ensuite, jamais d'erreur.
        if let Ok(mut r) = Replay::new(&bytes[..cut], WORLD, WORLD_ID) {
            lengths.push(r.run_to_end().unwrap());
        }
    }
    assert!(lengths.is_sorted());
    assert!(*lengths.last().unwrap() >= 5_000);
}

#[test]
fn damage_and_wrong_world_are_reported() {
    let (bytes, _) = recorded("abime");
    assert!(matches!(
        Replay::new(&bytes, WORLD, [8; 32]),
        Err(ReplayError::OtherWorld)
    ));
    assert!(matches!(
        Replay::new(b"autre chose", WORLD, WORLD_ID),
        Err(ReplayError::NotAReplay)
    ));
    // Un octet changé au milieu : la lecture s'arrête au bloc abîmé.
    let mut bad = bytes.clone();
    bad[bytes.len() / 2] ^= 1;
    let mut r = Replay::new(&bad, WORLD, WORLD_ID).unwrap();
    assert!(r.run_to_end().unwrap() < 5_800);
}

#[test]
fn a_different_physics_is_detected() {
    let (bytes, _) = recorded("physique");
    // Même journal, sol déplacé : l'état contrôlé chaque seconde ne correspond plus.
    let moved = World::flat(-0.5);
    let mut r = Replay::new(&bytes, moved, WORLD_ID).unwrap();
    assert!(matches!(r.run_to_end(), Err(ReplayError::Diverged { .. })));
}

/// Mur de 20 m de large et 8 m de haut, juste au vent du départ.
fn wall() -> dscol::Scene {
    let corner = |k: u32| {
        [
            -6.0 + 0.2 * (k & 1) as f32,
            20.0 * (k >> 1 & 1) as f32 - 10.0,
            8.0 * (k >> 2) as f32,
        ]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    dscol::Scene {
        materials: vec![dscol::Material {
            id: 2,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![dscol::Mesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads
                .into_iter()
                .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect(),
            triangle_materials: vec![0; 12],
        }],
        instances: vec![dscol::Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Default::default()
    }
}

/// Le journal ne contient pas le vent de la carte : le rejeu le refait depuis le décor.
#[test]
fn a_flight_behind_a_wall_is_replayed_from_its_scene() {
    let scene = wall();
    let text = include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml");
    let mut scenario = weather::Scenario::from_toml(text).unwrap();
    scenario.wind_from_deg = 270.0;
    let map = weather::WindMap::new(&scene, &scenario, 0.0, weather::CELL_M);
    let map = Arc::new(map.unwrap().expect("un mur"));
    let open = || {
        let setup = weather::Setup {
            scenario: scenario.clone(),
            seed: 3,
            shelter: 0.0,
            ground_z_m: 0.0,
        };
        Weather::new(setup).unwrap()
    };
    let fly = |name: &str, w: Weather| {
        let path = Dir::new(name).0.join("vol.dsr");
        let _ = std::fs::remove_file(&path);
        let mut sim = Sim::new(config());
        sim.set_weather(Some(Arc::new(w))).unwrap();
        sim.set_state(drone_core::State::new(
            sim.params(),
            DVec3::Z * 3.0,
            glam::DQuat::IDENTITY,
        ));
        let (mut r, writer) =
            Recorder::create(&path, &Header::new(sim.config(), WORLD_ID)).unwrap();
        for _ in 0..2_500 {
            let input = TickInput {
                motors: Some([0.3; 4]),
                rc: Some([1000; 16]),
                estimated_tilt: None,
            };
            r.tick(&mut sim, &input);
            sim.advance(&input);
        }
        drop(r);
        writer.finish().unwrap();
        (std::fs::read(&path).unwrap(), sim.checkpoint())
    };
    let (bytes, end) = fly("mur", open().with_map(map));
    let (without, other) = fly("sans-mur", open());
    assert!(end != other, "le mur ne change rien au vol");

    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID)
        .unwrap()
        .with_scene(&scene);
    assert_eq!(replay.run_to_end(), Ok(2_500));
    assert!(replay.sim().checkpoint() == end, "état final différent");
    let mut blind = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(blind.run_to_end(), Err(ReplayError::NoScene));
    // Un vol dans un vent ouvert ne prend pas le décor en compte, même s'il est donné.
    let mut replay = Replay::new(&without, WORLD, WORLD_ID)
        .unwrap()
        .with_scene(&scene);
    assert_eq!(replay.run_to_end(), Ok(2_500));
    assert!(replay.sim().checkpoint() == other);
}

/// Les dégâts ne sont pas écrits : le rejeu les recalcule. Les demandes, si.
#[test]
fn a_flight_with_damage_is_replayed() {
    let path = Dir::new("degats").0.join("vol.dsr");
    let _ = std::fs::remove_file(&path);
    let mut c = config();
    c.damage = Level::Simplified;
    let mut sim = Sim::new(c);
    let turn = glam::DQuat::from_rotation_x(1.4);
    sim.set_state(drone_core::State::new(sim.params(), DVec3::Z * 3.0, turn));
    let (mut r, w) = Recorder::create(&path, &Header::new(sim.config(), WORLD_ID)).unwrap();
    let mut worst = 1.0f64;
    for k in 0..4_500 {
        let command = match k {
            2_500 => Some(SimCommand::Repair),
            3_000 => Some(SimCommand::Damage(Level::Off)),
            3_500 => Some(SimCommand::Reset),
            _ => None,
        };
        if let Some(c) = command {
            r.command(&c);
            sim.apply(c);
        }
        let input = TickInput {
            motors: Some([0.0; 4]),
            rc: Some([1000; 16]),
            estimated_tilt: None,
        };
        r.tick(&mut sim, &input);
        sim.advance(&input);
        worst = (0..4).fold(worst, |w, i| w.min(sim.damage().thrust_left(i)));
    }
    assert!(worst < 0.95, "{worst}");
    assert!(!sim.damage().is_on());
    drop(r);
    w.finish().unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end(), Ok(4_500));
    assert!(replay.sim().checkpoint() == sim.checkpoint());

    let mut old = bytes;
    old[7] = 1;
    let e = Replay::new(&old, WORLD, WORLD_ID).err();
    assert_eq!(e, Some(ReplayError::OtherVersion));
}

/// Panne imposée en vol (moteur bloqué, puis batterie éjectée) : écrite au journal, rejouée.
#[test]
fn an_imposed_failure_is_replayed() {
    let path = Dir::new("panne").0.join("vol.dsr");
    let _ = std::fs::remove_file(&path);
    let mut c = config();
    c.damage = Level::Realistic;
    let mut sim = Sim::new(c);
    let mut s = drone_core::State::new(sim.params(), DVec3::Z * 30.0, glam::DQuat::IDENTITY);
    s.omega = [1063.0; 4];
    sim.set_state(s);
    let (mut r, w) = Recorder::create(&path, &Header::new(sim.config(), WORLD_ID)).unwrap();
    let mass = sim.worn().body.mass_kg;
    for k in 0..1_000 {
        let part = |part, rotor| SimCommand::WearPart {
            part,
            rotor,
            level: 1.0,
        };
        let command = match k {
            100 => Some(part(Part::Motor, 2)),
            400 => Some(part(Part::Strap, 0)),
            _ => None,
        };
        if let Some(c) = command {
            r.command(&c);
            sim.apply(c);
        }
        let input = TickInput {
            motors: Some([0.3; 4]),
            rc: Some([1000; 16]),
            estimated_tilt: None,
        };
        r.tick(&mut sim, &input);
        sim.advance(&input);
        if k == 300 {
            assert_eq!(sim.state().omega[2], 0.0);
            assert!(sim.state().omega[0] > 500.0);
        }
    }
    assert_eq!(sim.damage().part(Part::Motor, 2), 1.0);
    assert!(sim.worn().body.mass_kg < mass - 0.2);
    drop(r);
    w.finish().unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end(), Ok(1_000));
    assert!(replay.sim().checkpoint() == sim.checkpoint());
}

/// Tombé de 3 m sur la tranche, hélices abîmées, puis réparé sur le terrain : rejoué.
#[test]
fn a_field_repair_is_replayed() {
    let path = Dir::new("terrain").0.join("vol.dsr");
    let _ = std::fs::remove_file(&path);
    let mut c = config();
    c.damage = Level::Realistic;
    let mut sim = Sim::new(c);
    let turn = glam::DQuat::from_rotation_x(1.4);
    let mut s = drone_core::State::new(sim.params(), DVec3::Z * 3.0, turn);
    s.omega = [1000.0; 4];
    sim.set_state(s);
    let (mut r, w) = Recorder::create(&path, &Header::new(sim.config(), WORLD_ID)).unwrap();
    let (mut worn, mut turned) = (false, false);
    for k in 0..4_000 {
        // Le pilote retourne son drone, puis le répare.
        if k == 2_500 {
            r.command(&SimCommand::TurnOver);
            sim.apply(SimCommand::TurnOver);
            turned = sim.phase() == drone_runtime::Phase::Respawning;
        }
        if k == 3_000 {
            worn = (0..4).any(|rotor| sim.damage().blades(rotor) != [0.0; 3]);
            r.command(&SimCommand::Mend);
            sim.apply(SimCommand::Mend);
        }
        let input = TickInput {
            motors: Some([0.0; 4]),
            rc: Some([1000; 16]),
            estimated_tilt: None,
        };
        r.tick(&mut sim, &input);
        sim.advance(&input);
    }
    assert!(
        worn && turned,
        "l'essai doit abîmer une hélice et retourner le drone"
    );
    assert!((0..4).all(|rotor| sim.damage().blades(rotor) == [0.0; 3]));
    drop(r);
    w.finish().unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end(), Ok(4_000));
    assert!(replay.sim().checkpoint() == sim.checkpoint());
}

fn gusty(seed: u64) -> Arc<Weather> {
    Arc::new(
        Weather::new(weather::Setup {
            scenario: weather::Scenario::from_toml(GUSTY).unwrap(),
            seed,
            shelter: 0.0,
            ground_z_m: 0.0,
        })
        .unwrap(),
    )
}

const GUSTY: &str = r#"
schema = 1
id = "rafales"
seed = 1
mode = "fixed"
turbulence_height_m = 3.0
sun = { elevation_deg = 35.0, azimuth_deg = 150.0 }
[[step]]
t_s = 0.0
wind_mps = 7.0
wind_from_deg = 240.0
gust_mps = 13.0
gust_interval_s = 20.0
gust_length_m = 40.0
turbulence = 1.0
roughness_m = 0.03
visibility_m = 20000.0
cloud_cover = 0.2
"#;

/// Journal commencé en vol, sous une météo déjà là ; puis une autre, un retour au départ, puis
/// plus aucune.
#[test]
fn a_windy_flight_replays_bit_for_bit() {
    let path = Dir::new("vent").0.join("vol.dsr");
    let _ = std::fs::remove_file(&path);
    let mut sim = Sim::new(config());
    // Au-delà de 2^53 : la graine passe par du texte.
    sim.set_weather(Some(gusty(u64::MAX - 1))).unwrap();
    let mut recorder = None;
    for k in 0..6_000 {
        if k == 700 {
            assert!(sim.maybe_armed());
            let header = Header::new(sim.config(), WORLD_ID);
            recorder = Some(Recorder::create(&path, &header).unwrap());
        }
        let command = match k {
            2_000 => Some(SimCommand::Weather(None)), // refusée : drone armé
            3_500 => Some(SimCommand::Weather(Some(gusty(3)))),
            4_200 => Some(SimCommand::Reset),
            5_000 => Some(SimCommand::Weather(None)),
            _ => None,
        };
        let flying = (500..3_000).contains(&k);
        let mut rc = [1000; 16];
        rc[ARM_CHANNEL] = if flying { 2000 } else { 1000 };
        let input = TickInput {
            motors: Some([if flying { 0.35 } else { 0.0 }; 4]),
            rc: Some(rc),
            estimated_tilt: None,
        };
        if let Some((r, _)) = &mut recorder {
            command.iter().for_each(|c| r.command(c));
            command.into_iter().for_each(|c| sim.apply(c));
            r.tick(&mut sim, &input);
        }
        sim.advance(&input);
        assert_eq!(sim.weather().is_some(), k < 5_000, "pas {k}");
    }
    let (r, w) = recorder.unwrap();
    drop(r);
    w.finish().unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut replay = Replay::new(&bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end(), Ok(5_300));
    assert!(replay.sim().checkpoint() == sim.checkpoint());
}
