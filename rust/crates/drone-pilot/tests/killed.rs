//! Un adversaire tué, ou privé du jeu, ne change rien au vol du joueur et ne laisse rien derrière lui.
use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_pilot::hover::{Throttle, hover};
use drone_pilot::message::Message;
use drone_pilot::opponent::Opponent;
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::rates::Rates;
use drone_pilot::track::Track;
use drone_runtime::{
    Device, EventKind, Level, Phase, Pose, Session, SessionConfig, SimConfig, Snapshot,
};
use glam::DVec3;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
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

/// Programmes placés dans ce dossier, même effacé : seulement des Betaflight.
fn inside(dir: &Path) -> Vec<i32> {
    let all = fs::read_dir("/proc").unwrap().flatten();
    let there = |p: &fs::DirEntry| {
        let cwd = fs::read_link(p.path().join("cwd"));
        cwd.is_ok_and(|cwd| cwd.starts_with(dir))
    };
    all.filter(there)
        .filter_map(|p| p.file_name().to_str()?.parse().ok())
        .collect()
}

fn alive_in(dir: &Path) -> bool {
    !inside(dir).is_empty()
}

/// Ni fini, ni en attente d'être lu par son parent.
fn runs(pid: i32) -> bool {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"));
    stat.is_ok_and(|s| !s.rsplit(')').next().unwrap().starts_with(" Z"))
}

fn stop(pid: i32) {
    // SAFETY: appel système sans pointeur.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
}

fn wait(limit_s: u64, what: &str, mut ok: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(limit_s);
    while !ok() {
        assert!(Instant::now() < limit, "{what} : rien après {limit_s} s");
        sleep(Duration::from_millis(5));
    }
}

const PILOT: &str = env!("CARGO_BIN_EXE_drone-pilot");

fn flight(mut program: Command, dir: &Path) -> Command {
    program
        .args(["anneau-10", "--niveau", "bon", "--tours", "1", "--dossier"])
        .arg(dir)
        .current_dir(repo())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    program
}

/// Première ligne après la version et les poses de l'attente.
fn first_news(out: ChildStdout) -> String {
    let mut lines = BufReader::new(out).lines().map(|l| l.unwrap());
    let news = lines.find(|l| !l.starts_with("PILOTE") && !l.starts_with("POSE"));
    news.unwrap()
}

/// Lance un adversaire et attend son départ.
fn opponent(dir: &Path) -> Child {
    let mut child = flight(Command::new(PILOT), dir).spawn().unwrap();
    assert_eq!(first_news(child.stdout.take().unwrap()), "VOL");
    assert!(alive_in(dir));
    child
}

fn player(dir: PathBuf) -> (Session, Orders) {
    let drone = repo().join("extensions/etherfpv.base/data/drones/5inch-6s");
    let text = |name| fs::read_to_string(drone.join(name)).unwrap();
    let params = DroneParams::from_toml(&text("physics.toml")).unwrap();
    let orders = Orders::default();
    let env = Environment::default();
    let rates = Rates::read(&text("betaflight.txt")).unwrap();
    let range = Throttle::default();
    let steady = hover(&params, &env, range).unwrap();
    let pilot = orders.pilot(
        steady,
        range,
        Track::default(),
        rates,
        env.gravity,
        Device::Other,
    );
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

/// Figé, il ne voit pas son entrée se fermer : seul le système peut l'arrêter.
#[test]
#[ignore = "Betaflight"]
fn a_frozen_opponent_dies_with_the_game() {
    let dir = folder("fige");
    // Le jeu : un programme qui lance l'adversaire. Son entrée reste ouverte ici après sa mort.
    let mut game = Command::new("sh");
    let launch = r#"exec 3<&0; "$0" "$@" <&3 & echo $!; wait"#;
    game.args(["-c", launch, PILOT]);
    let mut game = flight(game, &dir).spawn().unwrap();
    let mut out = game.stdout.take().unwrap();
    // Octet par octet : la suite reste à lire.
    let digits = std::iter::from_fn(|| {
        let mut byte = [0];
        out.read_exact(&mut byte).unwrap();
        (byte[0] != b'\n').then_some(byte[0] as char)
    });
    let pilot: i32 = digits.collect::<String>().parse().unwrap();
    assert_eq!(first_news(out), "VOL");
    let betaflight = inside(&dir);
    assert_eq!(betaflight.len(), 1);
    stop(pilot);
    stop(betaflight[0]);

    game.kill().unwrap();
    game.wait().unwrap();
    wait(3, "adversaire figé, jeu tué", || {
        !runs(pilot) && !alive_in(&dir)
    });
}

/// Décision 47 : le jeu prend alors un vol enregistré.
#[test]
#[ignore = "Betaflight"]
fn without_real_time_it_refuses_to_race() {
    let mut program = Command::new("prlimit");
    program.args(["--rtprio=0:0", PILOT]);
    let mut child = flight(program, &folder("sans-temps-reel")).spawn().unwrap();
    let line = first_news(child.stdout.take().unwrap());
    assert!(line.starts_with("IMPOSSIBLE temps réel"), "{line}");
    assert_eq!(child.wait().unwrap().code(), Some(3));
}

/// Un vol fini ne laisse rien. Un vol raté garde son dossier, parmi les cinq derniers.
#[test]
#[ignore = "Betaflight"]
fn only_the_last_failed_flights_keep_their_folder() {
    let dir = folder("dossiers");
    for k in 0..8 {
        fs::create_dir(dir.join(format!("vol-{k}"))).unwrap();
    }
    fs::create_dir(dir.join("a-garder")).unwrap();
    let mut child = opponent(&dir);
    let count = || fs::read_dir(&dir).unwrap().count();
    // Cinq anciens, le vol en cours, et ce qui n'est pas un vol.
    assert_eq!(count(), 7);
    // `wait` fermerait l'entrée, ce qui arrête le vol.
    wait(40, "arrivée", || child.try_wait().unwrap().is_some());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert_eq!(count(), 6);
    assert!(dir.join("a-garder").exists() && dir.join("vol-7").exists());
    assert!(!dir.join("vol-0").exists());
}

/// Le jeu suit une course entière, et une autre dont l'adversaire se fige en vol.
#[test]
#[ignore = "Betaflight"]
fn the_game_follows_a_race_and_drops_a_frozen_opponent() {
    let [whole_in, frozen_in] = ["entier", "fige-en-vol"].map(folder);
    let launch = |dir| Opponent::launch(&mut flight(Command::new(PILOT), dir)).unwrap();
    let (mut whole, mut frozen) = (launch(&whole_in), launch(&frozen_in));
    let mut news = vec![];
    let (mut poses, mut last, mut widest_ns) = (0, None, 0);
    let mut stopped = None;
    wait(60, "course", || {
        for m in whole.poll() {
            match m {
                Message::Pose(p) => {
                    poses += 1;
                    let before = last.replace(p.at_ns).unwrap_or(p.at_ns);
                    widest_ns = widest_ns.max(p.at_ns - before);
                }
                m => news.push(m),
            }
        }
        for m in frozen.poll() {
            if m == Message::Flying {
                // Betaflight d'abord : son pilote ne peut plus rien pour lui.
                inside(&frozen_in).into_iter().for_each(stop);
                stop(frozen.pid().unwrap() as i32);
                stopped = Some(Instant::now());
            }
        }
        matches!(news.last(), Some(Message::Arrived { .. })) || whole.lost().is_some()
    });
    assert_eq!(whole.lost(), None);
    let passes = news.iter().filter(|m| matches!(m, Message::Pass { .. }));
    // Dix portiques, puis le premier.
    assert_eq!(passes.count(), 11, "{news:?}");
    assert!(
        poses > 1_000 && widest_ns < 200_000_000,
        "{poses}, {widest_ns}"
    );
    assert_eq!(frozen.lost(), Some("adversaire muet"));
    assert!(stopped.unwrap().elapsed() > Duration::from_secs(2));
    wait(3, "Betaflight de l'adversaire figé", || {
        !alive_in(&frozen_in)
    });
}
