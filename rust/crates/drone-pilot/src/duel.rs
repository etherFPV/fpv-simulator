//! L'adversaire d'un duel : il vole pour lui-même, et ne sait du duel que ce que le jeu lui dit.
use crate::{End, Options, POSE_AGE_NS, POSE_NS, lost, show};
use content_id::ContentId;
use drone_bf_link::{Priority, SitlPaths};
use drone_core::World;
use drone_pilot::message::{self, MAX_LINE, Message, Told};
use drone_pilot::referee::RIVAL;
use drone_pilot::seat::{Seat, SeatSetup};
use drone_rules::DuelMode;
use drone_runtime::Phase;
use drone_runtime::catalog::ContentCatalog;
use map_format::Package;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::thread::{sleep, spawn};
use std::time::Duration;

/// Messages du jeu en attente : plus d'une seconde de poses.
const QUEUE: usize = 512;
/// Le tir reçu est montré pendant ce temps, comme au joueur.
const SHOT_S: f64 = 1.0;

/// Lit le jeu. Entrée fermée, ou ligne illisible : le jeu n'est plus là.
fn listen() -> Receiver<Told> {
    let (tell, told) = sync_channel(QUEUE);
    spawn(move || {
        let mut input = BufReader::new(std::io::stdin().lock());
        let mut line = String::new();
        loop {
            line.clear();
            let read = input.by_ref().take(MAX_LINE as u64).read_line(&mut line);
            let Some(what) = read.ok().and_then(|_| Told::read(line.trim_end())) else {
                return;
            };
            if tell.send(what).is_err() {
                return;
            }
        }
    });
    told
}

/// Rend la raison de l'arrêt : un duel ne finit que quand le jeu le ferme.
pub fn run(o: &Options, rules: &str, workdir: PathBuf) -> End {
    fly(o, rules, workdir).unwrap_or_else(|end| end)
}

fn fly(o: &Options, rules: &str, workdir: PathBuf) -> Result<End, End> {
    let told = listen();
    let catalog = ContentCatalog::open(&o.extension).map_err(lost)?;
    let id = |name: &str| ContentId::resolve(name, "etherfpv.base").map_err(lost);
    let drone = catalog.drone(&id(&o.drone)?).map_err(lost)?;
    let package = match &o.package {
        Some(path) => Package::read(path).map_err(lost)?,
        None => catalog.map(&id(&o.map)?).map_err(lost)?,
    };
    let mode = if rules.ends_with(".toml") {
        let text = std::fs::read_to_string(rules).map_err(lost)?;
        DuelMode::from_toml(&text, "etherfpv.base").map_err(lost)?
    } else {
        catalog.duel(&id(rules)?).map_err(lost)?
    };
    let world = World::from_scene(&package.scene).map_err(lost)?;
    let mut seat = Seat::launch(SeatSetup {
        params: drone.params,
        betaflight: SitlPaths {
            elf: o.elf.clone(),
            settings: drone.settings,
            workdir,
        },
        world,
        world_id: package.map_hash,
        mode: Arc::new(mode),
        damage: o.damage,
        level: o.level_name.clone(),
        seed: o.seed,
        start: RIVAL,
    })
    .map_err(lost)?;

    let (mut shown_ns, mut other, mut shot) = (0, None, None);
    loop {
        sleep(Duration::from_millis(2));
        let time_s = seat.session.snapshot().time_s;
        loop {
            match told.try_recv() {
                Ok(Told::Pose(p)) => other = Some(p.position),
                Ok(Told::Laser { rotor, hits }) => seat.laser(rotor, hits),
                Ok(Told::Shot(from)) => shot = Some((from, time_s)),
                Ok(Told::Pause) => seat.pause(true),
                Ok(Told::Resume) => seat.pause(false),
                Ok(Told::Respawn(start)) => seat.respawn(start).map_err(lost)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(End::Closed),
            }
        }
        shot = shot.filter(|(_, at)| time_s - at < SHOT_S);
        let shape = seat.tick(other, shot.map(|s| s.0)).map_err(lost)?;
        if seat.session.snapshot().phase == Phase::Flying
            && seat.session.priorities() != [Priority::Realtime; 2]
        {
            return Err(End::Impossible("temps réel refusé par le système".into()));
        }
        let now = message::now_ns();
        // Betaflight muet : son drone est figé, le montrer en ferait une cible facile. Le jeu le croit
        // perdu si cela dure.
        let frozen = seat.session.snapshot().phase == Phase::Frozen;
        if !frozen && now - shown_ns >= POSE_NS {
            shown_ns = now;
            let pose = seat.session.sample(1e-9 * POSE_AGE_NS as f64);
            show(&Message::Pose(message::Pose {
                at_ns: now - POSE_AGE_NS,
                position: pose.position,
                attitude: pose.attitude,
            }));
            show(&Message::Shape(shape));
        }
    }
}
