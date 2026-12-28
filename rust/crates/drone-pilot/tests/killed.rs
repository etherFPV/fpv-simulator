//! Un adversaire tué, ou privé du jeu, ne change rien au vol du joueur et ne laisse rien derrière lui.
use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_pilot::hover::hover;
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::track::Track;
use drone_runtime::{
    Device, EventKind, Level, Phase, Pose, Session, SessionConfig, SimConfig, Snapshot,
};
use glam::DVec3;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const HEIGHT_M: f64 = 5.0;

fn repo() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.canonicalize().unwrap()
}

/// Dossier neuf.
fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("pilote")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Un programme tourne-t-il encore dans ce dossier ? Seul Betaflight s'y place.
fn alive_in(dir: &Path) -> bool {
    let all = fs::read_dir("/proc").unwrap().flatten();
    all.filter_map(|p| fs::read_link(p.path().join("cwd")).ok())
        .any(|cwd| cwd == dir)
}

fn wait(limit_s: u64, what: &str, mut ok: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(limit_s);
    while !ok() {
        assert!(Instant::now() < limit, "{what} : rien après {limit_s} s");
        sleep(Duration::from_millis(5));
    }
}

/// Lance un adversaire et attend son départ.
fn opponent(dir: &Path) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_drone-pilot"))
        .args(["anneau-10", "--niveau", "bon", "--dossier"])
        .arg(dir)
        .current_dir(repo())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    out.read_line(&mut line).unwrap();
    assert_eq!(line, "VOL\n");
    assert!(alive_in(dir));
    child
}

fn player(dir: PathBuf) -> (Session, Orders) {
    let drone = repo().join("extensions/etherfpv.base/data/drones/5inch-6s");
    let text = |name| fs::read_to_string(drone.join(name)).unwrap();
    let params = DroneParams::from_toml(&text("physics.toml")).unwrap();
    let orders = Orders::default();
    let throttle = hover(&params).unwrap().throttle;
    let pilot = orders.pilot(throttle, Track::default(), Device::Other);
    let config = SessionConfig {
        sim: SimConfig {
            params,
            world: World::flat(0.0),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 1,
            damage: Level::Off,
        },
        world_id: [0; 32],
        gates: vec![],
        betaflight: SitlPaths {
            elf: repo().join("external/betaflight/obj/main/betaflight_SITL.elf"),
            settings: text("betaflight.txt"),
            workdir: dir,
        },
    };
    (Session::start(config, Box::new(pilot)).unwrap(), orders)
}

fn off(s: &Snapshot) -> f64 {
    let now = s.poses[s.poses.len() - 1].position;
    now.distance(DVec3::Z * HEIGHT_M)
}

#[test]
#[ignore = "Betaflight"]
fn a_killed_opponent_changes_nothing_for_the_player() {
    let (mut me, orders) = player(folder("joueur"));
    wait(20, "joueur prêt", || {
        let s = me.snapshot();
        s.phase == Phase::Flying && s.fc.seq > 0 && s.fc.blocks.is_empty()
    });
    orders.set(Order::Armed);
    wait(2, "joueur armé", || me.snapshot().fc.armed);
    orders.set(Order::Hold(DVec3::Z * HEIGHT_M));

    let [killed_in, left_in] = ["tue", "abandonne"].map(folder);
    let mut killed = opponent(&killed_in);
    let mut left = opponent(&left_in);
    wait(12, "joueur en place", || off(me.snapshot()) < 0.1);
    me.poll_events();
    me.clear_stats();

    killed.kill().unwrap();
    killed.wait().unwrap();
    // L'autre perd seulement le jeu qui l'a lancé.
    drop(left.stdin.take());
    wait(5, "Betaflight d'un adversaire tué", || {
        !alive_in(&killed_in)
    });
    wait(5, "adversaire privé du jeu", || {
        let end = left.try_wait().unwrap();
        // Un abandon propre, pas une panique : plus personne ne lit ce qu'il écrit.
        end.is_some_and(|e| e.code() == Some(1))
    });
    assert!(!alive_in(&left_in));
    let until = me.snapshot().time_s + 3.0;
    let mut widest = 0.0f64;
    wait(6, "joueur en vol", || {
        let s = me.snapshot();
        widest = widest.max(off(s));
        s.time_s > until
    });

    let s = me.stats();
    let replies = s.replies as f64 / s.steps as f64;
    assert!(
        replies >= 0.99 && s.slowdowns == 0 && s.long_gaps == 0,
        "{s:?}"
    );
    assert!(widest < 0.1, "écart de {widest} m");
    let news = me.poll_events();
    let calm = |e: &EventKind| {
        !matches!(
            e,
            EventKind::Phase(_) | EventKind::Impact(_) | EventKind::Failed(_)
        )
    };
    assert!(news.iter().all(|e| calm(&e.kind)), "{news:?}");
}
