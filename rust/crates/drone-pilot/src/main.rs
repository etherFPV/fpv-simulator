//! Un drone adverse : son réseau, son Betaflight et sa simulation, dans un programme à part. Il peut
//! planter ou être tué sans toucher au vol du joueur.
mod duel;
mod folder;
mod isolate;

use crate::folder::Folder;
use content_id::ContentId;
use drone_bf_link::{Priority, SitlPaths};
use drone_core::{Environment, World, contact_points};
use drone_course::{Course, Direction, GateKind};
use drone_pilot::hover;
use drone_pilot::level::Level;
use drone_pilot::message::{self, Message};
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::rates::Rates;
use drone_pilot::track::{Track, path};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{
    Device, EventKind, Level as Damage, Phase, Pose, Session, SessionConfig, SimConfig,
};
use glam::DVec3;
use std::fmt::Display;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::{sleep, spawn};
use std::time::Duration;

const HELP: &str = "\
drone-pilot CARTE [options], depuis la racine du dépôt : un drone adverse vole le tracé de la carte

  --drone ID             5inch-6s
  --niveau NIVEAU        debutant, moyen ou bon (moyen)
  --graine N             défauts du pilote (1)
  --tours N              de 1 à 20 (3)
  --duel FICHIER         duel laser sur cette carte, avec ces règles ; écoute alors le jeu sur son entrée
  --paquet DOSSIER       en duel, un paquet `.dsmap` hors du catalogue, à la place de la carte
  --extension DOSSIER    extensions/etherfpv.base
  --betaflight FICHIER   external/betaflight/obj/main/betaflight_SITL.elf
  --dossier DOSSIER      travail/adversaire : un dossier par vol, gardé si le vol échoue, cinq au plus

S'arrête quand son entrée se ferme, et est tué quand se termine le fil (thread) qui l'a lancé.
Écrit une ligne par message : version, poses, « VOL », passages, puis « ARRIVEE secondes ».
Code 0 : arrivé. 1 : abandon. 3 : impossible sur cette machine, prendre un vol enregistré.";

const POSE_NS: u64 = 10_000_000;
/// Un peu dans le passé : la pose est alors entre deux pas déjà calculés.
const POSE_AGE_NS: u64 = 3_000_000;

enum End {
    /// Le jeu a fermé notre entrée.
    Closed,
    Abandoned(String),
    /// Ni isolation, ni temps réel : voir la décision 47.
    Impossible(String),
}

fn lost(e: impl Display) -> End {
    End::Abandoned(e.to_string())
}

/// Le jeu a pu disparaître : plus personne ne lit, et ce n'est pas une erreur.
fn say(message: &Message) {
    let _ = writeln!(std::io::stdout(), "{message}");
}

/// Dit cela si le jeu lit assez vite. Sinon c'est perdu, ce qui ne gêne personne.
fn show(message: &Message) {
    let mut out = libc::pollfd {
        fd: libc::STDOUT_FILENO,
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: `out` est valide pendant l'appel, qui n'attend pas. Un tube prêt a la place d'une ligne.
    let ready = unsafe { libc::poll(&mut out, 1, 0) } == 1 && out.revents & libc::POLLOUT != 0;
    if ready {
        say(message);
    }
}

struct Options {
    map: String,
    drone: String,
    level: Level,
    seed: u64,
    laps: usize,
    /// Règles d'un duel : il ne suit alors aucun tracé.
    duel: Option<PathBuf>,
    package: Option<PathBuf>,
    level_name: String,
    extension: PathBuf,
    elf: PathBuf,
    workdir: PathBuf,
}

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let mut o = Options {
        map: args.next()?,
        drone: "5inch-6s".into(),
        level: Level::named("moyen")?,
        seed: 1,
        laps: 3,
        duel: None,
        package: None,
        level_name: "moyen".into(),
        extension: "extensions/etherfpv.base".into(),
        elf: "external/betaflight/obj/main/betaflight_SITL.elf".into(),
        workdir: "travail/adversaire".into(),
    };
    while let Some(name) = args.next() {
        let value = args.next()?;
        match name.as_str() {
            "--drone" => o.drone = value,
            "--niveau" => {
                o.level = Level::named(&value)?;
                o.level_name = value;
            }
            "--duel" => o.duel = Some(value.into()),
            "--paquet" => o.package = Some(value.into()),
            "--graine" => o.seed = value.parse().ok()?,
            "--tours" => o.laps = value.parse().ok().filter(|n| (1..=20).contains(n))?,
            "--extension" => o.extension = value.into(),
            "--betaflight" => o.elf = value.into(),
            "--dossier" => o.workdir = value.into(),
            _ => return None,
        }
    }
    Some(o)
}

/// Rang du portique et sens de chaque passage, `laps` fois, puis le premier encore.
fn passes(course: &Course, laps: usize) -> Vec<(usize, bool)> {
    let one = course.passes.iter().filter_map(|p| {
        let index = course.gates.iter().position(|g| g.id == p.gate)?;
        Some((index, p.direction == Direction::Forward))
    });
    let one: Vec<_> = one.collect();
    let count = laps * one.len() + 1;
    one.into_iter().cycle().take(count).collect()
}

struct Flight {
    session: Session,
    orders: Orders,
    parent_gone: Arc<AtomicBool>,
    shown_ns: u64,
}

impl Flight {
    /// Rend les événements de vol, ou la raison d'abandonner. Toutes les 2 ms.
    fn events(&mut self) -> Result<Vec<(u64, EventKind)>, End> {
        sleep(Duration::from_millis(2));
        if self.parent_gone.load(Relaxed) {
            return Err(End::Closed);
        }
        let now = message::now_ns();
        if now - self.shown_ns >= POSE_NS {
            self.shown_ns = now;
            let pose = self.session.sample(1e-9 * POSE_AGE_NS as f64);
            show(&Message::Pose(message::Pose {
                at_ns: now - POSE_AGE_NS,
                position: pose.position,
                attitude: pose.attitude,
            }));
        }
        let mut kept = vec![];
        for e in self.session.poll_events() {
            match e.kind {
                EventKind::Impact(i) => {
                    // Un choc peut venir d'une machine trop chargée : la cadence le dit.
                    let s = self.session.stats();
                    let share = s.replies as f64 / s.steps.max(1) as f64;
                    return Err(lost(format!(
                        "choc à {:.1} m/s en {:.1} ; cadence {share:.3}, silence {} ms",
                        i.speed, i.point, s.max_gap_steps
                    )));
                }
                EventKind::Unstable(_)
                | EventKind::Settings(_)
                | EventKind::FlightControllerCrashed(_)
                | EventKind::Failed(_) => return Err(lost(format!("{:?}", e.kind))),
                kind => kept.push((e.step, kind)),
            }
        }
        Ok(kept)
    }

    /// Monte au-dessus du départ et s'y tient.
    fn take_off(&mut self, target: DVec3) -> Result<(), End> {
        let limit = 30_000 / 2;
        for _ in 0..limit {
            self.events()?;
            let s = *self.session.snapshot();
            if s.phase != Phase::Flying {
                continue;
            }
            if self.session.priorities() != [Priority::Realtime; 2] {
                return Err(End::Impossible("temps réel refusé par le système".into()));
            }
            let now = s.poses[s.poses.len() - 1];
            if s.fc.armed {
                self.orders.set(Order::Hold(target));
            } else if s.fc.seq > 0 && s.fc.blocks.is_empty() {
                self.orders.set(Order::Armed);
            }
            if now.position.distance(target) < 0.3 && now.velocity.length() < 0.2 {
                return Ok(());
            }
        }
        Err(lost("décollage manqué"))
    }
}

/// Tué avec le fil du jeu qui nous a lancés, même figé ou bloqué. À appeler après l'isolation, qui
/// efface ce réglage.
fn follow_to_death(parent: libc::pid_t) -> std::io::Result<()> {
    // SAFETY: appels système sans pointeur.
    let (done, now) = unsafe {
        let done = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        (done, libc::getppid())
    };
    if done != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // Le jeu est mort juste avant l'appel précédent : le signal ne viendra pas.
    if now != parent {
        return Err(std::io::Error::other("le jeu est mort au lancement"));
    }
    Ok(())
}

fn run(o: Options, workdir: PathBuf, parent: libc::pid_t) -> Result<f64, End> {
    isolate::isolate()
        .map_err(|e| End::Impossible(format!("réseau isolé refusé par le système : {e}")))?;
    follow_to_death(parent).map_err(lost)?;
    if let Some(rules) = o.duel.clone() {
        return Err(duel::run(&o, &rules, workdir));
    }
    let parent_gone = Arc::new(AtomicBool::new(false));
    let told = parent_gone.clone();
    spawn(move || {
        let mut input = std::io::stdin().lock();
        while matches!(input.read(&mut [0; 64]), Ok(1..)) {}
        told.store(true, Relaxed);
    });

    let catalog = ContentCatalog::open(&o.extension).map_err(lost)?;
    let id = |name: &str| ContentId::resolve(name, "etherfpv.base").map_err(lost);
    let drone = catalog.drone(&id(&o.drone)?).map_err(lost)?;
    let map = id(&o.map)?;
    let trace = catalog.trace(&map, &drone.params).map_err(lost)?;
    let package = catalog.map(&map).map_err(lost)?;
    let (course, params) = (package.course, drone.params);

    let env = Environment::default();
    let gravity = env.gravity;
    let steady = hover::hover(&params, &env).ok_or(lost("drone trop lourd pour ses moteurs"))?;
    let radius_m = contact_points(&params)
        .map(|r| r.length())
        .fold(0.0, f64::max);
    let holes = course.gates.iter().filter(|g| g.kind == GateKind::Gate);
    let room_m = holes
        .map(|g| g.width_m.min(g.height_m) / 2.0 - radius_m)
        .fold(f64::INFINITY, f64::min);
    let lap = trace.points[trace.points.len() - 1];
    let mut points = path(&trace.approach, &trace.points, o.laps);
    let delay_s = o.level.spoil(&mut points, lap.along_m, room_m, o.seed);
    let rates = Rates::read(&drone.settings).map_err(lost)?;
    let track = Track::new(&points, o.level.pace, hover::table(&params), rates.clone());

    let ground = DVec3::from(course.start.position_m);
    let expected = passes(&course, o.laps);
    let config = SessionConfig {
        sim: SimConfig {
            params,
            world: World::from_scene(&package.scene).map_err(lost)?,
            env,
            wind: DVec3::ZERO,
            start: Pose {
                ground,
                yaw: course.start.azimuth_deg.to_radians(),
            },
            seed: o.seed,
            damage: Damage::Off,
        },
        world_id: package.map_hash,
        gates: course.gates.clone(),
        betaflight: SitlPaths {
            elf: o.elf,
            settings: drone.settings,
            workdir,
        },
    };
    let orders = Orders::default();
    let pilot = orders.pilot(steady.throttle, track, rates, gravity, Device::Other);
    let mut f = Flight {
        session: Session::start(config, Box::new(pilot)).map_err(lost)?,
        orders,
        parent_gone,
        shown_ns: 0,
    };
    f.take_off(DVec3::from(points[0].position_m))?;

    say(&Message::Flying);
    f.session.clear_stats();
    let start_s = f.session.snapshot().time_s;
    let limit_s = 10.0 + 3.0 * (o.laps + 1) as f64 * lap.time_s / o.level.pace;
    let mut done = 0;
    loop {
        for (step, kind) in f.events()? {
            let EventKind::Gate { index, crossing } = kind else {
                continue;
            };
            if expected[done] == (index, crossing.forward) {
                done += 1;
                let time_s = step as f64 * 1e-3 - start_s;
                let count = done as u32;
                say(&Message::Pass { count, time_s });
                if done == expected.len() {
                    f.orders.set(Order::Disarmed);
                    return Ok(time_s);
                }
            }
        }
        let flown_s = f.session.snapshot().time_s - start_s;
        if flown_s > delay_s {
            f.orders.set(Order::Follow);
        }
        if flown_s > limit_s {
            return Err(lost(format!(
                "{done} passages sur {} seulement",
                expected.len()
            )));
        }
    }
}

fn main() -> ExitCode {
    let Some(o) = options(std::env::args().skip(1)) else {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    };
    say(&Message::Hello(message::VERSION));
    // SAFETY: appel système sans pointeur.
    let parent = unsafe { libc::getppid() };
    let end = Folder::new(&o.workdir).map_err(lost).and_then(|folder| {
        let end = run(o, folder.path.clone(), parent);
        if !matches!(end, Err(End::Abandoned(_))) {
            folder.remove();
        }
        end
    });
    let (last, code) = match end {
        Ok(time_s) => (Message::Arrived { time_s }, 0),
        Err(End::Closed) => (Message::Abandoned("le jeu est fermé".into()), 1),
        Err(End::Abandoned(why)) => (Message::Abandoned(why), 1),
        Err(End::Impossible(why)) => (Message::Impossible(why), 3),
    };
    say(&last);
    ExitCode::from(code)
}
