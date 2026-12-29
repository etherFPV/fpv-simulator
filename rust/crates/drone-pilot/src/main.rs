//! Un drone adverse : son réseau, son Betaflight et sa simulation, dans un programme à part. Il peut
//! planter ou être tué sans toucher au vol du joueur.
mod duel;
mod folder;

use crate::folder::Folder;
use content_id::ContentId;
use drone_bf_link::{Priority, SitlPaths};
use drone_core::{Environment, World, contact_points};
use drone_course::{Course, Direction, GateKind};
use drone_pilot::clock::{Call, Clock};
use drone_pilot::hover;
use drone_pilot::level::Level;
use drone_pilot::message::{self, Message};
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::rates::Rates;
use drone_pilot::track::{Track, path};
use drone_pilot::wind::{is_closed, wind};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{
    Device, EventKind, Level as Damage, Phase, Pose, Session, SessionConfig, SimConfig, Start,
    Weather,
};
use glam::DVec3;
use std::fmt::Display;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::Duration;

const HELP: &str = "\
drone-pilot CARTE [options], depuis la racine du dépôt : un drone adverse vole le tracé de la carte

  --drone ID             5inch-6s
  --niveau NIVEAU        debutant, moyen ou bon (moyen)
  --graine N             défauts du pilote (1)
  --tours N              de 1 à 20 (3)
  --duel REGLES          duel laser sur cette carte : mode de l'extension, ou fichier `.toml` ; écoute
                         alors le jeu sur son entrée
  --degats REGLAGE       en duel, chocs : aucun, simplifie ou realiste (realiste)
  --paquet DOSSIER       en duel, un paquet `.dsmap` hors du catalogue, à la place de la carte
  --extension DOSSIER    extensions/etherfpv.base
  --betaflight FICHIER   external/betaflight/obj/main/betaflight_SITL.elf
  --place N              course lancée par le jeu : départ N, de 1 à 3, à côté du joueur ; attend les
                         ordres DEPART, PAUSE et REPRISE sur son entrée
  --meteo ID GRAINE ABRI météo du joueur, dans l'extension (aucune) ; ABRI de 0, dehors, à 1, fermé
  --dossier DOSSIER      travail/adversaire : un dossier par vol, gardé si le vol échoue, cinq au plus

S'arrête quand son entrée se ferme, et est tué quand se termine le fil (thread) qui l'a lancé.
Écrit une ligne par message : version, poses, « VOL », passages, puis « ARRIVEE secondes ».
Code 0 : arrivé. 1 : abandon. 3 : impossible sur cette machine, prendre un vol enregistré.";

/// Entre deux départs, en mètres : une envergure de drone et de la marge [supposé].
const SLOT_M: f64 = 1.5;
/// Monter droit jusque-là, puis seulement rejoindre le tracé [supposé].
const CLEAR_M: f64 = 0.7;
/// Retard sur le temps réel au-delà duquel le jeu est prévenu [supposé].
const LATE_NS: i64 = 1_000_000_000;
/// Pour armer, puis pour décoller, en temps simulé : une pause ne l'use pas [supposé].
const PATIENCE_S: f64 = 30.0;
/// Betaflight muet, en pas de 1 ms hors pause : tout est figé, il est perdu [supposé].
const SILENT_STEPS: u64 = 2_000;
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
    duel: Option<String>,
    damage: Damage,
    package: Option<PathBuf>,
    level_name: String,
    /// Absente : vol seul, sans attendre d'ordre.
    place: Option<u32>,
    extension: PathBuf,
    elf: PathBuf,
    workdir: PathBuf,
    weather: Option<(String, u64, f64)>,
}

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let mut o = Options {
        map: args.next()?,
        drone: "5inch-6s".into(),
        level: Level::named("moyen")?,
        seed: 1,
        laps: 3,
        duel: None,
        damage: Damage::Realistic,
        package: None,
        level_name: "moyen".into(),
        place: None,
        extension: "extensions/etherfpv.base".into(),
        elf: "external/betaflight/obj/main/betaflight_SITL.elf".into(),
        workdir: "travail/adversaire".into(),
        weather: None,
    };
    while let Some(name) = args.next() {
        let value = args.next()?;
        match name.as_str() {
            "--drone" => o.drone = value,
            "--niveau" => {
                o.level = Level::named(&value)?;
                o.level_name = value;
            }
            "--duel" => o.duel = Some(value),
            "--degats" => {
                o.damage = match value.as_str() {
                    "aucun" => Damage::Off,
                    "simplifie" => Damage::Simplified,
                    "realiste" => Damage::Realistic,
                    _ => return None,
                }
            }
            "--paquet" => o.package = Some(value.into()),
            "--graine" => o.seed = value.parse().ok()?,
            "--tours" => o.laps = value.parse().ok().filter(|n| (1..=20).contains(n))?,
            "--place" => o.place = Some(value.parse().ok().filter(|n| (1..=3).contains(n))?),
            "--extension" => o.extension = value.into(),
            "--betaflight" => o.elf = value.into(),
            "--dossier" => o.workdir = value.into(),
            "--meteo" => {
                let seed = args.next()?.parse().ok()?;
                o.weather = Some((value, seed, args.next()?.parse().ok()?));
            }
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

/// Départ d'un adversaire : à gauche, à droite, puis plus loin à gauche. Le joueur garde le sien.
fn slot(start: Pose, place: Option<u32>) -> Pose {
    let side = [0.0, 1.0, -1.0, 2.0][place.unwrap_or(0) as usize];
    let left = DVec3::new(-start.yaw.sin(), start.yaw.cos(), 0.0);
    Pose {
        ground: start.ground + SLOT_M * side * left,
        ..start
    }
}

struct Flight {
    session: Session,
    orders: Orders,
    parent_gone: Arc<AtomicBool>,
    /// Tenue par les ordres du jeu.
    clock: Arc<Mutex<Clock>>,
    paused: bool,
    /// Dernier pas où Betaflight répondait.
    heard_step: u64,
    shown_ns: u64,
    weather: Option<Arc<Weather>>,
    /// Voir [`is_closed`].
    closed: bool,
}

impl Flight {
    /// Rend les événements de vol, ou la raison d'abandonner. Toutes les 2 ms.
    fn events(&mut self) -> Result<Vec<(u64, EventKind)>, End> {
        sleep(Duration::from_millis(2));
        if self.parent_gone.load(Relaxed) {
            return Err(End::Closed);
        }
        let paused = self.clock().is_paused();
        if paused != self.paused && self.session.set_paused(paused) {
            self.paused = paused;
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
        let s = self.session.snapshot();
        let step = s.poses[s.poses.len() - 1].step;
        if s.phase != Phase::Frozen {
            self.heard_step = step;
        } else if step > self.heard_step + SILENT_STEPS {
            return Err(lost("Betaflight ne répond plus"));
        }
        let mut kept = vec![];
        for e in self.session.poll_events() {
            match e.kind {
                EventKind::Impact(i) => {
                    // Un choc peut venir d'une machine trop chargée : la cadence le dit.
                    let s = self.session.stats();
                    let share = s.replies as f64 / s.steps.max(1) as f64;
                    // Le jeu reconnaît un choc à ce premier mot.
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

    fn clock(&self) -> Clock {
        *self.clock.lock().expect("horloge")
    }

    /// Attend que Betaflight accepte d'armer.
    fn get_ready(&mut self) -> Result<(), End> {
        let limit_s = self.session.snapshot().time_s + PATIENCE_S;
        while self.session.snapshot().time_s < limit_s {
            self.events()?;
            let s = self.session.snapshot();
            if s.phase == Phase::Flying && s.fc.seq > 0 && s.fc.blocks.is_empty() {
                if self.session.priorities() != [Priority::Realtime; 2] {
                    return Err(End::Impossible("temps réel refusé par le système".into()));
                }
                return Ok(());
            }
        }
        Err(lost("Betaflight refuse d'armer"))
    }

    /// Attend le signal au sol, moteurs au ralenti dès qu'il est annoncé.
    fn wait_signal(&mut self) -> Result<(), End> {
        say(&Message::Ready);
        let mut called = false;
        loop {
            self.events()?;
            let counting = self.clock().time_ns(message::now_ns()).is_some();
            // Le vent repart de zéro avec le décompte, pour le joueur aussi : mêmes rafales, au
            // même moment.
            if counting && !called && self.weather.is_some() {
                self.session.set_weather(self.weather.clone());
            }
            called = counting;
            match self.clock().time_ns(message::now_ns()) {
                Some(0..) => return Ok(()),
                Some(_) => self.orders.set(Order::Armed),
                None => self.orders.set(Order::Disarmed),
            }
        }
    }

    /// Monte au-dessus de sa place, puis rejoint le début du tracé et s'y tient.
    fn take_off(&mut self, ground: DVec3, target: DVec3) -> Result<(), End> {
        // Apprendre à contrer le vent fait dépasser le départ de 2 m : dans une maison, il
        // toucherait la première porte, pour un vent qui n'y entre jamais.
        let windy = self.weather.is_some() && !self.closed;
        let hold = if windy {
            Order::HoldInWind
        } else {
            Order::Hold
        };
        // Dans le vent, un drone ne s'arrête jamais tout à fait [supposé].
        let (near, slow) = if windy { (1.0, 1.0) } else { (0.3, 0.2) };
        let limit_s = self.session.snapshot().time_s + PATIENCE_S;
        while self.session.snapshot().time_s < limit_s {
            self.events()?;
            let s = *self.session.snapshot();
            let now = s.poses[s.poses.len() - 1];
            self.orders.set(if !s.fc.armed {
                Order::Armed
            } else if now.position.z < (ground.z + CLEAR_M).min(target.z - 0.2) {
                hold(ground.with_z(target.z))
            } else {
                hold(target)
            });
            if now.position.distance(target) < near && now.velocity.length() < slow {
                return Ok(());
            }
        }
        Err(lost("décollage manqué"))
    }
}

impl Flight {
    /// Un choc ou un retard peut venir de la machine : la cadence de chaque vol est dite.
    fn say_rate(&self) {
        let s = self.session.stats();
        let share = s.replies as f64 / s.steps.max(1) as f64;
        let _ = writeln!(
            std::io::stderr(),
            "MESURE cadence {share:.4}, pire seconde {}, pas en retard {}, ralentissements {}, silence {} ms",
            s.worst_second_replies,
            s.late_steps,
            s.slowdowns,
            s.max_gap_steps
        );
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

/// Rend aussi le vol fini : arrêter son Betaflight peut attendre, l'annonce de la fin non.
fn run(
    o: Options,
    workdir: PathBuf,
    parent: libc::pid_t,
) -> Result<(Flight, Result<f64, End>), End> {
    drone_bf_link::isolate()
        .map_err(|e| End::Impossible(format!("réseau isolé refusé par le système : {e}")))?;
    follow_to_death(parent).map_err(lost)?;
    if let Some(rules) = o.duel.clone() {
        return Err(duel::run(&o, &rules, workdir));
    }
    let parent_gone = Arc::new(AtomicBool::new(false));
    let told = parent_gone.clone();
    let clock = Arc::new(Mutex::new(Clock::default()));
    let heard = clock.clone();
    spawn(move || {
        // L'entrée d'un vol seul peut contenir n'importe quoi : seule sa fin compte.
        for line in std::io::stdin().lock().split(b'\n').map_while(Result::ok) {
            if let Some(call) = str::from_utf8(&line).ok().and_then(Call::read) {
                heard.lock().expect("horloge").hear(call);
            }
        }
        told.store(true, Relaxed);
    });

    let catalog = ContentCatalog::open(&o.extension).map_err(lost)?;
    let id = |name: &str| ContentId::resolve(name, "etherfpv.base").map_err(lost);
    let drone = catalog.drone(&id(&o.drone)?).map_err(lost)?;
    let map = id(&o.map)?;
    let trace = catalog.trace(&map, &drone.params).map_err(lost)?;
    let package = catalog.map(&map).map_err(lost)?;
    // Avant le vol : jusqu'à une seconde de calcul autour des murs d'une grande carte.
    let weather = o.weather.map(|(name, seed, shelter)| {
        wind(&catalog, &id(&name)?, (seed, shelter), &package).map_err(lost)
    });
    let weather = weather.transpose()?;
    let (course, params) = (package.course.clone(), drone.params);

    let env = Environment::default();
    let gravity = env.gravity;
    let range = hover::Throttle::read(&drone.settings).map_err(lost)?;
    let steady =
        hover::hover(&params, &env, range).ok_or(lost("drone trop lourd pour ses moteurs"))?;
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

    let start = Pose {
        ground: DVec3::from(course.start.position_m),
        yaw: course.start.azimuth_deg.to_radians(),
    };
    let start = slot(start, o.place);
    let above = DVec3::from(points[0].position_m);
    let sky = weather.as_ref();
    let closed = sky.is_some_and(|w| is_closed(w, &package, above));
    let expected = passes(&course, o.laps);
    let config = SessionConfig {
        sim: SimConfig {
            params,
            world: World::from_scene(&package.scene).map_err(lost)?,
            env,
            wind: DVec3::ZERO,
            start,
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
    let pilot = orders.pilot(steady, range, track, rates, gravity, Device::Other);
    let mut f = Flight {
        session: Session::start_with(
            config,
            Start {
                weather: weather.clone(),
                ..Start::default()
            },
            None,
            Box::new(pilot),
        )
        .map_err(lost)?,
        orders,
        parent_gone,
        clock,
        paused: false,
        heard_step: 0,
        shown_ns: 0,
        weather,
        closed,
    };
    let mut fly = || {
        f.get_ready()?;
        let race = o.place.is_some();
        if race {
            f.wait_signal()?;
        } else {
            f.take_off(start.ground, above)?;
        }

        say(&Message::Flying);
        f.session.clear_stats();
        let start_s = f.session.snapshot().time_s;
        if race {
            f.take_off(start.ground, above)?;
        }
        let ready_s = f.session.snapshot().time_s - start_s;
        let mut told_late = false;
        let limit_s = 10.0 + 3.0 * (o.laps + 1) as f64 * lap.time_s / o.level.pace;
        let mut done = 0;
        loop {
            for (step, kind) in f.events()? {
                let EventKind::Gate { index, crossing } = kind else {
                    continue;
                };
                if expected[done] == (index, crossing.forward) {
                    done += 1;
                    let time_s = if race {
                        // L'horloge de tous, ramenée au pas du passage.
                        let s = f.session.snapshot();
                        let since = s.poses[s.poses.len() - 1].step.saturating_sub(step);
                        let at = message::now_ns() - since * 1_000_000;
                        f.clock().time_ns(at).unwrap_or(0) as f64 * 1e-9
                    } else {
                        step as f64 * 1e-3 - start_s
                    };
                    let count = done as u32;
                    say(&Message::Pass { count, time_s });
                    if done == expected.len() {
                        f.orders.set(Order::Disarmed);
                        return Ok(time_s);
                    }
                }
            }
            let flown_s = f.session.snapshot().time_s - start_s;
            let now = f.clock().time_ns(message::now_ns()).unwrap_or(0);
            if race && !told_late && now - (flown_s * 1e9) as i64 > LATE_NS {
                told_late = true;
                let time_s = now as f64 * 1e-9 - flown_s;
                say(&Message::Late { time_s });
            }
            if flown_s > ready_s + delay_s {
                f.orders.set(Order::Follow);
            }
            if flown_s > ready_s + limit_s {
                return Err(lost(format!(
                    "{done} passages sur {} seulement",
                    expected.len()
                )));
            }
        }
    };
    let end = fly();
    Ok((f, end))
}

fn main() -> ExitCode {
    let Some(o) = options(std::env::args().skip(1)) else {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    };
    say(&Message::Hello(message::VERSION));
    // SAFETY: appel système sans pointeur.
    let parent = unsafe { libc::getppid() };
    let folder = Folder::new(&o.workdir).map_err(lost);
    let (folder, flown) = match folder {
        Ok(folder) => {
            let path = folder.path.clone();
            (Some(folder), run(o, path, parent))
        }
        Err(e) => (None, Err(e)),
    };
    let (flight, end) = match flown {
        Ok((flight, end)) => (Some(flight), end),
        Err(e) => (None, Err(e)),
    };
    let keep = matches!(end, Err(End::Abandoned(_)));
    let (last, code) = match end {
        Ok(time_s) => (Message::Arrived { time_s }, 0),
        Err(End::Closed) => (Message::Abandoned("le jeu est fermé".into()), 1),
        Err(End::Abandoned(why)) => (Message::Abandoned(why), 1),
        Err(End::Impossible(why)) => (Message::Impossible(why), 3),
    };
    if let Some(flight) = &flight {
        flight.say_rate();
    }
    say(&last);
    drop(flight);
    if let Some(folder) = folder.filter(|_| !keep) {
        folder.remove();
    }
    ExitCode::from(code)
}
