//! Une poursuite entière : le pilote automatique suit le drone de tête, avec le vrai Betaflight.
use crate::course::{ground, identity, open, traced};
use crate::scenario::verdict;
use crate::{Options, Place, params, start_at};
use content_id::ContentId;
use drone_core::World;
use drone_pilot::hover;
use drone_pilot::pilot::Order;
use drone_pilot::player::Player;
use drone_pilot::pursuit::{FASTEST, Pursuit};
use drone_pilot::track::{Track, path};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::chase::prepare;
use drone_runtime::{
    ChaseEnd, ChaseLevel, ChaseView, EventKind, GameEvent, GameSetup, Phase, Play, Pose, Replay,
};
use map_check::{Drone, Line, check};
use map_core::Build;
use map_format::{TRACE_FORMAT, Trace, TracePass};
use std::path::Path;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

const BASE: &str = "extensions/etherfpv.base";
/// Plus long que les 90 s de vol et les reprises.
const LIMIT_S: f64 = 200.0;
/// Décollage fini à cette distance du tracé : la poursuite commence.
const JOINED_M: f64 = 0.8;
/// Après un choc, le pilote coupe tout sous cette vitesse.
const DOWN_MPS: f64 = 0.5;

/// Comme le fichier publié à côté d'une carte, sans son origine : rien ne la lit ici.
fn trace(line: &Line) -> Trace {
    let pass = |p: &map_check::Pass| TracePass {
        point: p.point,
        element: p.element.clone(),
        counted: p.counted,
    };
    Trace {
        format: TRACE_FORMAT,
        rules: String::new(),
        content_id: String::new(),
        version: String::new(),
        map_hash: String::new(),
        drone_id: String::new(),
        params_blake3: String::new(),
        approach: line.approach.iter().map(traced).collect(),
        points: line.points.iter().map(traced).collect(),
        passes: line.passes.iter().map(pass).collect(),
    }
}

/// La même partie, refaite depuis son journal : mêmes événements aux mêmes pas, même fin.
fn replayed(
    journal: &Path,
    (world, id, _): (World, [u8; 32], Build),
    told: &[(u64, GameEvent)],
    end: Option<ChaseView>,
) -> Result<String, String> {
    let bytes = std::fs::read(journal).map_err(|e| e.to_string())?;
    let mut replay = Replay::new(&bytes, world, id).map_err(|e| e.to_string())?;
    let steps = replay.run_to_end().map_err(|e| e.to_string())?;
    let again = replay.poll_game();
    // Des événements d'après la dernière lecture sont peut-être au journal, jamais l'inverse.
    if told.is_empty() || !again.starts_with(told) {
        return Err(format!("{again:?} au lieu de {told:?}"));
    }
    let view = replay.game_view().and_then(|g| g.chase);
    if view != end {
        return Err(format!("{view:?} au lieu de {end:?}"));
    }
    Ok(format!("{} événements en {steps} pas", told.len()))
}

pub fn run(map: &str, mut o: Options) -> Result<u8, String> {
    // Une reprise demandée à chaque place, sans faute : seule la réapparition est jugée.
    let visit = o.level == "places";
    let level = if visit {
        ChaseLevel {
            again: u32::MAX,
            ..ChaseLevel::named("facile").ok_or("niveau facile absent")?
        }
    } else {
        ChaseLevel::named(&o.level).ok_or("--niveau : facile, normal, expert ou places")?
    };
    let (document, built) = open(map)?;
    if built.course.is_free_flight() {
        return Err("Carte de vol libre : aucun tracé à suivre".into());
    }
    let params = params(&o)?;
    let drone = Drone::new(&params).map_err(|e| e.to_string())?;
    let checked = check(&document, &built, &drone);
    if !checked.report.passed() {
        return Err("Parcours refusé par le contrôle : il n'est pas volé".into());
    }
    let trace = trace(&checked.line);
    let world = World::from_scene(&built.scene).map_err(|e| e.to_string())?;
    let chase = prepare(level, &trace, &built.course, &world).map_err(|e| e.to_string())?;
    let chase = Arc::new(chase);
    let places: Vec<_> = chase.spots().iter().map(|s| s.along_m.round()).collect();
    println!("  Places de reprise, en mètres : {places:?}");

    let catalog = ContentCatalog::open(Path::new(BASE)).map_err(|e| e.to_string())?;
    let free = ContentId::resolve("vol-libre", "etherfpv.base").map_err(|e| e.to_string())?;
    let mode = catalog.mode(&free).map_err(|e| e.to_string())?;
    let course = Arc::new(built.course.clone());
    let game = GameSetup {
        chase: Some(chase.clone()),
        ..GameSetup::new(Play::Mode(Arc::new(mode)), course, built.scene.footprint())
    };
    let start = chase.spots()[0];
    let place = Place {
        world,
        id: identity(&built)?,
        start: Pose {
            ground: start.ground,
            yaw: start.yaw,
        },
        gates: built.course.gates.clone(),
        game: Some(game),
        wind: None,
    };
    let route = chase.lead().route();
    // Vitesse moyenne du tracé sur un tour : l'allure de croisière en découle.
    let mean = checked.report.lap_m / checked.report.lap_s;
    let cruise = chase.level().speed_mps / mean;
    // Assez de tours pour 90 s à toute vitesse.
    let laps = (90.0 * FASTEST * mean / route.lap_m()).ceil() as usize + 1;
    let journal = o
        .journal
        .get_or_insert_with(|| o.workdir.join("partie.dsvol"))
        .clone();
    std::fs::create_dir_all(&o.workdir).map_err(|e| e.to_string())?;
    let throttle = hover::table(&params);
    let mut player = Player::new(o.seed);
    let mut f = start_at(o, params, place, |rates| {
        let mut points = path(&trace.approach, &trace.points, laps);
        if !visit {
            player.spoil(&mut points, route.lap_m(), chase.gates());
        }
        let mut track = Track::new(&points, 1.0, throttle, rates.clone());
        if !visit {
            track.shake(player.shake());
        }
        track
    })?;

    println!("  Joueur : part {:.2} s en retard", player.late_s);
    let (mut spot, mut falls, mut held, mut silences) = (start, 0, 0, 0);
    let mut gaps: Vec<f64> = vec![];
    let begin = f.last().time_s;
    let end = 'game: loop {
        let asked = f.last().time_s;
        if !f.arm() {
            break None;
        }
        let join = route.dot(spot.along_m).at;
        f.orders.set(Order::Hold(join));
        let (mut pursuit, mut joined, mut hurt) =
            (Pursuit::new(cruise, player.reaction_s), None, false);
        let mut asked_again = false;
        loop {
            let s = f.last();
            if s.time_s - begin > LIMIT_S || !f.session.is_running() {
                break 'game None;
            }
            let mut restarted = false;
            for e in f.events() {
                match e.kind {
                    EventKind::Game(GameEvent::Crash { .. }) => hurt = true,
                    EventKind::Game(GameEvent::Respawn) => restarted = true,
                    // Machine chargée : cette partie ne prouve plus rien.
                    EventKind::Phase(Phase::Frozen) => silences += 1,
                    EventKind::Game(GameEvent::Takeoff) if falls > 0 => {
                        let wait = s.time_s - asked;
                        f.check("Reprise", wait < 5.0, format!("en vol en {wait:.1} s"));
                    }
                    EventKind::Impact(i) => {
                        let what = built.objects.get(&i.object_id).map_or("sol", |k| k);
                        let detail = format!("{what} à {:.1} m/s", i.speed);
                        // Une place de reprise laisse décoller sans rien toucher.
                        if visit {
                            f.check("Aucun choc", false, detail);
                        } else {
                            println!("  Choc : {detail}");
                        }
                    }
                    _ => {}
                }
            }
            let Some(view) = s.game.and_then(|g| g.chase) else {
                break 'game None;
            };
            held = held.max(view.held_ns);
            if view.end.is_some() {
                break 'game view.end;
            }
            if restarted {
                falls += 1;
                // La vue lue avant l'événement peut dater d'avant la reprise.
                sleep(Duration::from_millis(20));
                let now = f.last().game.and_then(|g| g.chase);
                spot = chase.spots()[now.map_or(0, |v| v.start as usize)];
                break;
            }
            let now = s.poses[7];
            if hurt && now.velocity.length() < DOWN_MPS {
                f.orders.set(Order::Disarmed);
            } else if joined.is_some() || now.position.distance(join) < JOINED_M {
                // Il part en retard, sans que cela dépende du niveau.
                let since = s.time_s - *joined.get_or_insert(s.time_s);
                if since < player.late_s {
                    sleep(Duration::from_millis(2));
                    continue;
                }
                gaps.extend(view.go_ns.map(|_| view.gap_m));
                let time_s = view
                    .go_ns
                    .map_or(0.0, |go| (now.game_ns - go) as f64 * 1e-9);
                let place_m = chase.lead().motion(view.start as usize, time_s).along_m - view.gap_m;
                match chase.spots().get(view.start as usize + 1) {
                    None if visit => break 'game Some(ChaseEnd::Won),
                    Some(next) if visit && !asked_again && place_m > next.along_m + 1.0 => {
                        asked_again = f.session.reset();
                    }
                    _ => {}
                }
                let pace = pursuit.pace(s.time_s, view.gap_m);
                f.orders.set(Order::Pursue {
                    pace,
                    from_m: spot.along_m,
                });
            }
            sleep(Duration::from_millis(2));
        }
    };
    f.orders.set(Order::Disarmed);
    gaps.sort_by(f64::total_cmp);
    let share = |x: f64| gaps.get((x * gaps.len() as f64) as usize).copied();
    println!(
        "  Écart : {:.1} m au milieu, {:.1} m neuf fois sur dix ; {:.1} s tenues au mieux ; {falls} reprises",
        share(0.5).unwrap_or(f64::NAN),
        share(0.9).unwrap_or(f64::NAN),
        held as f64 * 1e-9
    );
    if silences > 0 {
        println!("  Silences de Betaflight : {silences}");
    }
    let result = match end {
        Some(ChaseEnd::Won) => "Victoire",
        Some(ChaseEnd::Escaped) => "Perdu de vue",
        Some(ChaseEnd::TimeUp) => "Temps écoulé",
        Some(ChaseEnd::Fallen) => "Chute",
        None => "Partie interrompue",
    };
    if visit {
        let all = falls + 1 == places.len();
        f.check("Places", all, format!("{falls} reprises, {places:?}"));
    }
    // Une partie finie ne change plus : la dernière vue est celle du journal, qui finit d'être écrit
    // quand la session se ferme.
    let last = f.last().game.and_then(|g| g.chase);
    let (told, mut ok) = (std::mem::take(&mut f.told), f.failures == 0);
    drop(f);
    if end.is_some() {
        let same = replayed(&journal, ground(map)?, &told, last);
        ok &= same.is_ok();
        verdict("Rejeu identique", same.is_ok(), &same.unwrap_or_else(|e| e));
    }
    ok &= end.is_some();
    let detail = format!("{result}, {}", document.id);
    verdict("Partie finie", end.is_some(), &detail);
    Ok(u8::from(!ok))
}

#[cfg(test)]
mod tests {
    use super::*;
    use drone_runtime::ChaseSetup;
    use glam::DVec3;

    fn prepared(map: &str, level: &str) -> (ChaseSetup, World, Trace) {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
        let (document, built) = open(&format!("{root}/maps/{map}.json")).unwrap();
        let sheet = format!("{root}/{BASE}/data/drones/5inch-6s/physics.toml");
        let sheet = std::fs::read_to_string(sheet).unwrap();
        let params = drone_params::DroneParams::from_toml(&sheet).unwrap();
        let checked = check(&document, &built, &Drone::new(&params).unwrap());
        let trace = trace(&checked.line);
        let world = World::from_scene(&built.scene).unwrap();
        let level = ChaseLevel::named(level).unwrap();
        let chase = prepare(level, &trace, &built.course, &world).unwrap();
        (chase, world, trace)
    }

    /// Trois tours à chaque niveau, sur les deux cartes de la poursuite.
    #[test]
    fn the_lead_keeps_to_the_line_and_its_limits() {
        for map in ["base/bando", "foret/boucle-du-club"] {
            for (name, felt_g) in [("facile", 2.0), ("normal", 2.0), ("expert", 5.0)] {
                let (chase, _, trace) = prepared(map, name);
                let lead = chase.lead();
                let far = 3.0 * lead.route().lap_m() + lead.route().approach_m();
                let all = trace.approach.iter().chain(&trace.points);
                let all: Vec<DVec3> = all.map(|p| p.position_m.into()).collect();
                let mut last = lead.motion(0, 0.0);
                for k in 1.. {
                    let m = lead.motion(0, 0.01 * f64::from(k));
                    let change = (m.speed_mps - last.speed_mps) / 0.01;
                    assert!(change.abs() < 4.01, "{map} {name} : {change} m/s²");
                    let d = lead.route().dot(m.along_m);
                    let felt = d.curvature * m.speed_mps.powi(2) + DVec3::Z * 9.80665;
                    // 70 % de la vitesse permise : la force reste sous la limite.
                    assert!(felt.length() < felt_g * 9.80665, "{map} {name}");
                    if k % 10 == 0 {
                        let near = all.windows(2).map(|w| {
                            let (a, b) = (w[0], w[1] - w[0]);
                            let t = (d.at - a).dot(b) / b.length_squared().max(1e-12);
                            d.at.distance(a + b * t.clamp(0.0, 1.0))
                        });
                        let off = near.fold(f64::INFINITY, f64::min);
                        assert!(off < 0.01, "{map} {name} : {off} m");
                    }
                    if m.along_m > far {
                        break;
                    }
                    last = m;
                }
            }
        }
    }

    /// Seuils de la conception. Manqués : revoir la carte, pas les seuils.
    #[test]
    fn the_lead_is_seen_from_ten_metres_behind() {
        let (chase, world, _) = prepared("foret/boucle-du-club", "normal");
        let (lead, lap_m) = (chase.lead(), chase.lead().route().lap_m());
        let (mut seen, mut total, mut hidden, mut longest) = (0, 0, 0, 0);
        for k in 0.. {
            let ahead = lead.motion(0, 0.01 * f64::from(k)).along_m;
            if ahead > lead.route().approach_m() + 3.0 * lap_m {
                break;
            }
            let [eye, target] = [ahead - 10.0, ahead].map(|s| lead.route().dot(s).at);
            total += 1;
            if world.ray(eye, target).is_none() {
                (seen, hidden) = (seen + 1, 0);
            } else {
                hidden += 1;
                longest = longest.max(hidden);
            }
        }
        // Contre-épreuve : de côté, à 30 m, des troncs cachent bien quelque chose.
        let across = (0..200).filter(|k| {
            let d = lead.route().dot(f64::from(*k));
            world
                .ray(d.at, d.at + DVec3::Z.cross(d.direction) * 30.0)
                .is_some()
        });
        println!("de côté : {} sur 200", across.count());
        let share = f64::from(seen) / f64::from(total);
        println!(
            "vu {:.0} % du temps, caché {longest} centièmes au plus",
            100.0 * share
        );
        assert!(share >= 0.6 && longest <= 150, "{share} {longest}");
    }

    /// La forêt et le bando ont des places de reprise, pas seulement le départ.
    #[test]
    fn both_maps_have_places_to_restart() {
        for map in ["base/bando", "foret/boucle-du-club"] {
            let (chase, _, _) = prepared(map, "normal");
            let places: Vec<_> = chase.spots().iter().map(|s| s.along_m).collect();
            println!("{map} : {places:.0?}");
            assert!(places.len() >= 3, "{map} : {places:?}");
        }
    }
}
