//! L'arbitre juge chaque pas du joueur, quel que soit le rythme des images ; et un duel refusé laisse
//! le joueur voler. Vrai Betaflight pour le joueur ; l'adversaire est ce même programme, qui récite.
use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_pilot::message::{Message, Pose, VERSION, now_ns};
use drone_pilot::referee::{Outcome, PLAYER, Referee, Refusal};
use drone_pilot::seat::Shape;
use drone_rules::{Cone, DuelEnd, DuelEvent, DuelMode};
use drone_runtime::{HISTORY, Level, RcView, Session, SessionConfig, SimConfig};
use glam::{DQuat, DVec3};
use std::fs::{self, File};
use std::io::Write;
use std::os::fd::FromRawFd;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};
use std::thread::sleep;
use std::time::{Duration, Instant};

const RULES: &str = include_str!("../../drone-headless/essais/duel-bando.toml");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
/// `x y z prêt` : ce que récite le faux adversaire.
const PLACE: &str = "FAUX_ADVERSAIRE";

/// Pas un essai : le faux adversaire. Immobile, il vise droit vers le bas, cent fois par seconde.
#[test]
#[ignore = "lancé par les autres"]
fn fake_rival() {
    let Ok(place) = std::env::var(PLACE) else {
        return;
    };
    let n: Vec<f64> = place.split(' ').map(|n| n.parse().unwrap()).collect();
    // SAFETY: ouvert par le shell qui lance ce programme, et à lui seul.
    let mut out = unsafe { File::from_raw_fd(3) };
    let _ = writeln!(out, "{}", Message::Hello(VERSION));
    loop {
        let pose = Message::Pose(Pose {
            at_ns: now_ns(),
            position: DVec3::new(n[0], n[1], n[2]),
            // L'axe du tir monte de 10 degrés dans le drone.
            attitude: DQuat::from_rotation_y(100f64.to_radians()),
        });
        let shape = Message::Shape(Shape {
            armed: true,
            ready: n[3] == 1.0,
            ..Shape::default()
        });
        if write!(out, "{pose}\n{shape}\n").is_err() {
            return;
        }
        sleep(Duration::from_millis(10));
    }
}

struct Match {
    session: Session,
    referee: Referee,
    throttle: Arc<AtomicU16>,
    arm: Arc<AtomicU16>,
    news: Vec<DuelEvent>,
}

impl Match {
    fn new(name: &str, ready: u8) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("cadence")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let drone = format!("{ROOT}/extensions/etherfpv.base/data/drones/5inch-6s");
        let physics = fs::read_to_string(format!("{drone}/physics.toml")).unwrap();
        let params = DroneParams::from_toml(&physics).unwrap();
        let camera = params.camera.pos_m.into();
        let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
        let start = mode.starts[PLAYER];
        let world = World::flat(start.ground.z);
        let (throttle, arm) = (
            Arc::new(AtomicU16::new(1000)),
            Arc::new(AtomicU16::new(1000)),
        );
        let hands = (throttle.clone(), arm.clone());
        let rc = move |_: &RcView| {
            let mut c = [1000; 16];
            c[..6].copy_from_slice(&[
                1500,
                1500,
                hands.0.load(Relaxed),
                1500,
                hands.1.load(Relaxed),
                2000,
            ]);
            Some(c)
        };
        let config = SessionConfig {
            sim: SimConfig {
                params,
                world: world.clone(),
                env: Environment::default(),
                wind: DVec3::ZERO,
                start: drone_runtime::Pose {
                    ground: start.ground,
                    yaw: start.yaw,
                },
                seed: 1,
                damage: Level::Realistic,
            },
            world_id: [1; 32],
            gates: vec![],
            betaflight: SitlPaths {
                elf: format!("{ROOT}/external/betaflight/obj/main/betaflight_SITL.elf").into(),
                settings: fs::read_to_string(format!("{drone}/betaflight.txt")).unwrap(),
                workdir: dir,
            },
        };
        let mut session = Session::start(config, Box::new(rc)).unwrap();
        // Ce que dit le cadre d'essai ne va pas à l'arbitre.
        let mut command = Command::new("sh");
        command
            .args(["-c", "exec \"$0\" \"$@\" 3>&1 >/dev/null"])
            .arg(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "fake_rival", "--nocapture"])
            .env(
                PLACE,
                format!(
                    "{} {} {} {ready}",
                    start.ground.x,
                    start.ground.y,
                    start.ground.z + 10.0
                ),
            );
        let cone = Cone::Normal;
        let referee = Referee::new(&mut session, mode, cone, 1, world, camera, command).unwrap();
        Self {
            session,
            referee,
            throttle,
            arm,
            news: vec![],
        }
    }

    fn step(&mut self) -> Result<Outcome, Refusal> {
        self.referee.step(&mut self.session, &mut self.news)
    }

    fn height(&mut self) -> f64 {
        self.session.snapshot().poses[HISTORY - 1].position.z
    }

    fn wait(&mut self, s: f64) {
        sleep(Duration::from_secs_f64(s));
    }
}

/// Le joueur attend au départ ; l'adversaire l'a toujours dans son viseur.
#[test]
#[ignore = "Betaflight"]
fn the_rhythm_of_the_images_changes_nothing() {
    let mut all = vec![];
    for (name, image_us) in [("2ms", 2_000), ("60hz", 16_667), ("20hz", 50_000)] {
        let mut m = Match::new(name, 1);
        let begin = Instant::now();
        let mut first_s = None;
        let end = loop {
            sleep(Duration::from_micros(image_us));
            let outcome = m.step().unwrap();
            if !m.news.is_empty() {
                first_s = first_s.or(Some(m.session.snapshot().time_s));
            }
            match outcome {
                Outcome::Ended(end) => break Some(end),
                _ if begin.elapsed() > Duration::from_secs(40) => break None,
                Outcome::Running => {}
            }
        };
        let over_s = m.session.snapshot().time_s;
        // Fini : l'adversaire s'arrête et le joueur retrouve ses hélices, sans rien demander.
        let rival = format!("/proc/{}", m.referee.rival_pid().unwrap());
        m.wait(1.0);
        assert!(!Path::new(&rival).exists(), "l'adversaire tourne encore");
        let hit = |e: &DuelEvent| {
            matches!(
                e,
                DuelEvent::Hit {
                    seat: PLAYER,
                    rotor: Some(_)
                }
            )
        };
        assert!(m.news.iter().any(hit), "aucune hélice touchée");
        assert_eq!(m.session.snapshot().laser, [0; 4], "hélices encore bridées");
        let left_ms = m.referee.view().left_ns / 1_000_000;
        // De la première touche à la dernière, en temps de vol.
        let lasted_s = over_s - first_s.unwrap_or(0.0);
        println!(
            "{name} : {end:?}, reste {left_ms} ms, {lasted_s:.3} s, {:?}",
            m.news
        );
        all.push((end, left_ms, lasted_s, m.news.clone()));
    }
    for (end, left_ms, lasted_s, news) in &all {
        assert_eq!(*end, Some(DuelEnd::Won(1)));
        assert_eq!(*news, all[0].3);
        // Une jauge, puis quatre recharges et quatre jauges ; un retard de l'adversaire en coûte peu.
        let played_ms = 180_000 - left_ms;
        assert!((7_500..7_600).contains(&played_ms), "{played_ms} ms");
        // Lu à une image près, au début et à la fin.
        assert!((lasted_s - 7.2).abs() < 0.12, "{lasted_s} s");
    }
}

/// L'adversaire ne se dit jamais prêt : après une minute, le duel est refusé, et le joueur continue.
#[test]
#[ignore = "Betaflight"]
fn after_a_refusal_the_player_still_flies() {
    let mut m = Match::new("refus", 0);
    let begin = Instant::now();
    let refusal = loop {
        sleep(Duration::from_millis(16));
        match m.step() {
            Ok(outcome) => assert_eq!(outcome, Outcome::Running),
            Err(refusal) => break refusal,
        }
        assert!(begin.elapsed() < Duration::from_secs(70), "jamais refusé");
    };
    assert_eq!(refusal, Refusal::NotReady(1));
    let ground = m.height();
    m.arm.store(2000, Relaxed);
    m.wait(1.0);
    assert!(m.session.snapshot().fc.armed, "ne s'arme pas");
    m.throttle.store(1500, Relaxed);
    m.wait(0.7);
    let high = m.height();
    assert!(high > ground + 1.0, "ne monte pas : {high}");
    m.throttle.store(1000, Relaxed);
    // Encore en l'air : au sol, il rebondirait.
    m.wait(2.0);
    let falling = m.session.snapshot().poses[HISTORY - 1].velocity.z;
    assert!(falling < -5.0, "ne redescend pas : {falling} m/s");
    assert!(m.session.is_running() && m.news.is_empty(), "{:?}", m.news);
}
