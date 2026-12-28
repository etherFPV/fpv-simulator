//! Un duel laser entier, sans affichage : ce programme tient la place du joueur et l'arbitre,
//! `drone-pilot` celle de l'adversaire. Deux vrais Betaflight.
use crate::{Options, params, read};
use content_id::ContentId;
use drone_bf_link::SitlPaths;
use drone_core::World;
use drone_pilot::referee::{LOST, Outcome, PLAYER, RIVAL, Referee};
use drone_pilot::seat::{Seat, SeatSetup};
use drone_pilot::sight::Camera;
use drone_rules::{Cone, DuelEnd, DuelEvent, DuelMode};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{HISTORY, Level};
use glam::DVec3;
use map_format::Package;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

const BASE: &str = "extensions/etherfpv.base";
/// Plus long que les 8 minutes d'un duel et les lancements.
const LIMIT_S: u64 = 540;

pub fn run(rules: &str, o: Options) -> Result<u8, String> {
    let text = read(Path::new(rules))?;
    let mode = Arc::new(DuelMode::from_toml(&text, "etherfpv.base").map_err(|e| e.to_string())?);
    let catalog = ContentCatalog::open(Path::new(BASE)).map_err(|e| e.to_string())?;
    let package = match &o.package {
        Some(path) => Package::read(path).map_err(|e| e.to_string())?,
        None => catalog.map(&mode.map).map_err(|e| e.to_string())?,
    };
    let world = World::from_scene(&package.scene).map_err(|e| e.to_string())?;
    let params = params(&o)?;
    let camera = params.camera.pos_m.into();
    let eye = Camera::new(camera, mode.camera_deg, params.camera.fov_h_rad);
    let scenery = world.clone();

    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(program.with_file_name("drone-pilot"));
    command
        .arg(ContentId::as_str(&mode.map))
        .args(["--duel", rules, "--niveau", &o.rival])
        .args(["--graine", &(o.seed + 1000).to_string(), "--dossier"])
        .arg(o.workdir.join("adversaire"));
    if let Some(path) = &o.package {
        command.arg("--paquet").arg(path);
    }
    let mut seat = Seat::launch(SeatSetup {
        params,
        betaflight: SitlPaths {
            elf: o.elf.clone(),
            settings: read(&o.settings)?,
            workdir: o.workdir.join("joueur"),
        },
        world: world.clone(),
        world_id: package.map_hash,
        mode: mode.clone(),
        damage: Level::Realistic,
        level: o.level.clone(),
        seed: o.seed,
        start: PLAYER,
    })?;
    let (session, cone) = (&mut seat.session, Cone::Normal);
    let referee = Referee::new(session, mode.clone(), cone, o.seed, world, camera, command);
    let mut referee = referee.map_err(|e| format!("drone-pilot : {e}"))?;

    let begin = Instant::now();
    let mut touches = [0u32; 2];
    // Part du temps où chacun voit l'autre, et contacts en vol, pour comprendre un résultat.
    let (mut steps, mut seen) = (0u32, [0u32; 2]);
    // Temps de partie avant que chaque caméra montre l'autre drone, et chocs de plus de 2 m/s : un au
    // plus par vie.
    let (mut met, mut crashes, mut broken) = ([None; 2], [0u32; 2], [false; 2]);
    let (mut upright, mut flips) = ([true; 2], [0u32; 2]);
    let (mut near, mut contacts) = ([true; 2], [0u32; 2]);
    let end = loop {
        sleep(Duration::from_millis(2));
        if begin.elapsed().as_secs() > LIMIT_S {
            return Err("duel sans fin".into());
        }
        let view = referee.view();
        let other = referee.rival().map(|p| p.position);
        let shape = seat.tick(other, view.seats[PLAYER].shot_from)?;
        if shape.crashed {
            referee.crashed();
        }
        let mut news = vec![];
        let outcome = referee.step(&mut seat.session, &mut news);
        let time_s = seat.session.snapshot().time_s;
        for e in &news {
            match *e {
                DuelEvent::Hit { seat, rotor } => {
                    touches[1 - seat] += 1;
                    println!("  {time_s:6.1} s : place {seat} touchée, hélice {rotor:?}");
                }
                DuelEvent::Respawn {
                    seat: PLAYER,
                    start,
                } => {
                    println!("  {time_s:6.1} s : place 0 repart");
                    seat.respawned(start);
                }
                DuelEvent::Respawn { .. } => println!("  {time_s:6.1} s : place 1 repart"),
                DuelEvent::Idle { seat } => {
                    println!("  {time_s:6.1} s : place {seat} restée posée, un point à l'autre")
                }
                DuelEvent::Repaired { .. } | DuelEvent::End(_) => {}
            }
        }
        let view = referee.view();
        if view.seats[PLAYER].fallen {
            referee.ask();
        }
        steps += 1;
        let shapes = [shape, referee.rival_shape()];
        for k in [PLAYER, RIVAL] {
            // Pas au départ, où le drone est posé.
            let touches = shapes[k].contact && !view.seats[k].protected;
            contacts[k] += u32::from(touches && !near[k]);
            near[k] = shapes[k].contact;
        }
        let played_s = f64::from(mode.duration_s) - 1e-9 * view.left_ns as f64;
        let mine = seat.session.snapshot().poses[HISTORY - 1];
        if let Some(r) = referee.rival().filter(|_| played_s > 0.0) {
            let poses = [(mine.position, mine.attitude), (r.position, r.attitude)];
            for k in [PLAYER, RIVAL] {
                let (at, turn) = poses[k];
                // Renversé : le dessus sous l'horizon. Redressé à 60°, pour ne pas compter deux fois.
                let up = (turn * DVec3::Z).z;
                flips[k] += u32::from(upright[k] && up < 0.0);
                upright[k] = up >= if upright[k] { 0.0 } else { 0.5 };
                if met[k].is_none() && eye.sees(&scenery, at, turn, poses[1 - k].0) {
                    met[k] = Some((played_s * 10.0).round() / 10.0);
                }
            }
        }
        for k in [PLAYER, RIVAL] {
            crashes[k] += u32::from(shapes[k].crashed && !broken[k]);
            broken[k] = shapes[k].crashed;
        }
        for (n, s) in seen.iter_mut().zip(&view.seats) {
            *n += u32::from(s.sees);
        }
        match outcome {
            Err(refusal) => return Err(refusal.to_string()),
            Ok(Outcome::Ended(end)) => break end,
            Ok(Outcome::Running) => {}
        }
        if std::env::var_os("SUIVRE").is_some() && steps.is_multiple_of(500) {
            let p = seat.session.snapshot().poses[HISTORY - 1].position;
            let r = referee.rival().map(|r| r.position);
            println!("  {time_s:6.1} s : {p:.1} {:?} ; {r:.1?}", seat.doing());
        }
    };
    let view = referee.view();
    let time_s = f64::from(mode.duration_s) - 1e-9 * view.left_ns as f64;
    let share = seen.map(|n| 100 * n / steps.max(1));
    let respawns = view.seats.each_ref().map(|s| s.respawns);
    println!("  Contacts avec le décor : {contacts:?}");
    println!("  Première image de l'autre, en s de partie : {met:?}");
    println!("  Chutes ou chocs de plus de 2 m/s : {crashes:?}");
    println!("  Renversements : {flips:?}");
    println!("  Vue libre {share:?} % du temps ; réapparitions {respawns:?}");
    let shocks: Vec<_> = seat
        .shocks
        .iter()
        .map(|v| (v * 10.0).round() / 10.0)
        .collect();
    println!("  Chocs du joueur, en m/s : {shocks:?}");
    let mut delays = referee.delays_ns();
    delays.sort_unstable();
    let ms = |ns: Option<&u64>| 1e-6 * ns.copied().unwrap_or(0) as f64;
    println!(
        "  Touche subie par l'autre programme en {:.0} ms au plus, {:.0} ms une fois sur deux",
        ms(delays.last()),
        ms(delays.get(delays.len() / 2))
    );
    // À part des touches : le critère de 2 à 9 ne compte qu'elles.
    println!(
        "  Points d'inactivité : {} à {}",
        view.seats[PLAYER].idle_points, view.seats[RIVAL].idle_points
    );
    if !seat.silences_s.is_empty() {
        let (count, dates) = (seat.silences_s.len(), &seat.silences_s);
        println!("  Silences de Betaflight : {count}, à {dates:.1?} s");
    }
    let [a, b] = [PLAYER, RIVAL].map(|k| view.seats[k].score);
    match end {
        DuelEnd::Lost => {
            println!("{LOST} ({})", referee.why_lost().unwrap_or("abandon"));
            return Ok(1);
        }
        DuelEnd::Won(k) => print!("✔ Duel fini : place {k} gagne"),
        DuelEnd::Draw => print!("✔ Duel fini : égalité"),
    }
    println!(", {a} à {b} en {time_s:.0} s");
    Ok(0)
}
