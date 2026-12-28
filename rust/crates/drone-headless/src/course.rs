//! Un parcours contrôlé, volé en entier avec le vrai Betaflight et le vrai décor de la carte.
use crate::{Options, Place, params, start_at};
use content_id::ContentId;
use drone_core::World;
use drone_course::{GateKind, map_hash};
use drone_pilot::hover;
use drone_pilot::pilot::Order;
use drone_pilot::track::{Track, path};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{
    Best, EventKind, GameEvent, GameSetup, Phase, Play, Pose, PoseSample, Reasons, RecordNews,
    Session,
};
use glam::DVec3;
use map_check::{Drone, Line, Point, check};
use map_core::{Build, Document, PassDirection, Quality, build};
use map_format::TracePoint;
use std::path::Path;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

const BASE: &str = "extensions/etherfpv.base";

pub fn open(map: &str) -> Result<(Document, Build), String> {
    let text = std::fs::read_to_string(map).map_err(|e| format!("{map} : {e}"))?;
    let document = Document::from_json(&text).map_err(|e| e.to_string())?;
    let built = build(&document, Quality::Final).map_err(|e| e.to_string())?;
    Ok((document, built))
}

pub fn identity(built: &Build) -> Result<[u8; 32], String> {
    let json = built.course.to_json().map_err(|e| e.to_string())?;
    Ok(map_hash(&built.scene.to_bytes(), json.as_bytes()))
}

pub fn traced(p: &Point) -> TracePoint {
    TracePoint {
        position_m: p.position_m.into(),
        direction: p.direction.into(),
        curvature: p.curvature.into(),
        along_m: p.along_m,
        speed_mps: p.speed_mps,
        time_s: p.time_s,
    }
}

/// Tracé contrôlé, arrivée et tours.
pub fn whole_line(line: &Line, laps: usize) -> Vec<TracePoint> {
    let [approach, lap] =
        [&line.approach, &line.points].map(|points| points.iter().map(traced).collect::<Vec<_>>());
    path(&approach, &lap, laps)
}

/// Décor et empreinte d'une carte, pour rejouer un vol.
pub fn ground(map: &str) -> Result<(World, [u8; 32], Build), String> {
    let (_, built) = open(map)?;
    let world = World::from_scene(&built.scene).map_err(|e| e.to_string())?;
    Ok((world, identity(&built)?, built))
}

/// Le parcours de `place`, dans le décor exact d'une carte publiée : prouve qu'une carte de vol
/// libre se traverse.
fn moved(place: Place, id: &str) -> Result<Place, String> {
    let id = ContentId::new(id).map_err(|e| e.to_string())?;
    let catalog = ContentCatalog::open(&Path::new("extensions").join(id.extension()));
    let map = catalog
        .and_then(|c| c.map(&id))
        .map_err(|e| e.to_string())?;
    let start = &map.course.start;
    let same = DVec3::from_array(start.position_m) == place.start.ground
        && start.azimuth_deg.to_radians() == place.start.yaw;
    if !same {
        return Err(format!("{id} : départ différent de celui du parcours"));
    }
    Ok(Place {
        world: World::from_scene(&map.scene).map_err(|e| e.to_string())?,
        id: map.map_hash,
        ..place
    })
}

fn game(name: &str, built: &Build) -> Result<GameSetup, String> {
    let catalog = ContentCatalog::open(Path::new(BASE)).map_err(|e| e.to_string())?;
    let id = ContentId::resolve(name, "etherfpv.base").map_err(|e| e.to_string())?;
    let mode = catalog.mode(&id).map_err(|e| e.to_string())?;
    let course = Arc::new(built.course.clone());
    Ok(GameSetup::new(
        Play::Mode(Arc::new(mode)),
        course,
        built.scene.footprint(),
    ))
}

/// Départ d'une carte, avec ce mode de jeu.
pub fn place(built: &Build, mode: Option<&str>) -> Result<Place, String> {
    let course = &built.course;
    Ok(Place {
        world: World::from_scene(&built.scene).map_err(|e| e.to_string())?,
        id: identity(built)?,
        start: Pose {
            ground: DVec3::from_array(course.start.position_m),
            yaw: course.start.azimuth_deg.to_radians(),
        },
        gates: course.gates.clone(),
        game: mode.map(|m| game(m, built)).transpose()?,
        wind: None,
    })
}

/// Plus grand écart entre le fantôme et les poses du tour d'où il vient, au même temps depuis la
/// ligne. `None` : pas encore de fantôme.
fn widest_gap(session: &mut Session, flown: &[PoseSample], from: u64, now: u64) -> Option<f64> {
    let mut widest = 0.0f64;
    for p in flown.iter().filter(|p| p.game_ns >= from) {
        let same = PoseSample {
            game_ns: now + p.game_ns - from,
            ..*p
        };
        let (position, _) = session.ghost(&same)?;
        widest = widest.max(position.distance(p.position));
    }
    Some(widest)
}

pub fn run(map: &str, o: Options) -> Result<u8, String> {
    let (document, built) = open(map)?;
    if built.course.is_free_flight() {
        return Err("Carte de vol libre : aucun parcours à voler".into());
    }
    let params = params(&o)?;
    let checked = check(
        &document,
        &built,
        &Drone::new(&params).map_err(|e| e.to_string())?,
    );
    let report = &checked.report;
    if !report.passed() {
        for p in &report.problems {
            println!("  {} : {}", p.object, p.message);
        }
        return Err("Parcours refusé par le contrôle : il n'est pas volé".into());
    }
    let line = checked.line;
    let course = &built.course;
    let ground = DVec3::from_array(course.start.position_m);
    let mut place = place(&built, o.mode.as_deref())?;
    if let Some(id) = &o.inside {
        place = moved(place, id)?;
    }
    // Tous les passages de chaque tour, puis l'arrivée : le premier passage, encore.
    let lap = document.course.passes.iter().filter_map(|p| {
        let index = course.gates.iter().position(|g| g.id == p.element)?;
        Some((index, p.direction == PassDirection::Forward))
    });
    let lap: Vec<_> = lap.collect();
    let mut expected: Vec<_> = (0..o.laps)
        .flat_map(|_| lap.iter())
        .chain(&lap[..1])
        .copied()
        .collect();
    let whole = o.until.is_none();
    if let Some(id) = &o.until {
        let last = expected
            .iter()
            .position(|(i, _)| course.gates[*i].id == *id);
        expected.truncate(1 + last.ok_or(format!("{id} : pas un passage de ce parcours"))?);
    }

    let timed = o.mode.is_some();
    let kept = o.profile.is_some();
    let (laps, pace, height) = (o.laps, o.pace, line.approach[0].position_m.z - ground.z);
    let throttle = hover::table(&params);
    let limit_s = 10.0 + 2.0 * (laps + 1) as f64 * report.lap_s / pace;
    let mut f = start_at(o, params, place, |rates| {
        Track::new(&whole_line(&line, laps), pace, throttle, rates.clone())
    })?;
    if !f.take_off(height) {
        f.check("Décollage", false, format!("{height:.1} m non tenus"));
        return Ok(1);
    }
    f.events();
    f.orders.set(Order::Follow);

    let route: Vec<_> = line
        .approach
        .iter()
        .chain(&line.points)
        .map(|p| p.position_m)
        .collect();
    let (mut done, mut wrong, mut shocks) = (0, vec![], vec![]);
    let (mut off, mut fastest) = (0.0f64, 0.0f64);
    let mut times = vec![];
    let mut measured = vec![];
    // Poses du premier tour, puis plus grand écart de son fantôme, relu pendant le second.
    let (mut lines, mut first, mut ghost_gap) = (vec![], None, None);
    let mut flown: Vec<PoseSample> = vec![];
    // Pas figés par un silence de Betaflight : le temps de jeu ne les compte pas.
    let (mut stopped, mut since) = (0, None);
    let begin = f.last().time_s;
    while done < expected.len() && f.last().time_s - begin < limit_s && f.session.is_running() {
        for e in f.events() {
            match e.kind {
                EventKind::Gate { index, crossing } => {
                    let seen = (index, crossing.forward);
                    if expected.get(done) == Some(&seen) {
                        done += 1;
                        // Le pas annoncé vient de finir : le passage est à la fraction `t` de ce pas.
                        times.push(((e.step - 1 - stopped) as f64 + crossing.t) * 1e-3);
                    } else if course.gates[index].kind == GateKind::Gate {
                        // Un drapeau ou une haie se croise aussi de loin, sans que cela compte.
                        wrong.push(course.gates[index].id.clone());
                    }
                }
                EventKind::Phase(p) => {
                    stopped += since.take().map_or(0, |from| e.step - from);
                    since = (p != Phase::Flying).then_some(e.step);
                }
                EventKind::Game(GameEvent::Lap { lap, .. }) => {
                    measured.push(lap.ns as f64 * 1e-9);
                    first.get_or_insert(lap);
                }
                EventKind::Game(GameEvent::LapStart { at_ns }) => lines.push(at_ns),
                EventKind::Impact(i) => shocks.push(format!(
                    "{} à {:.1} m/s en {:.1}",
                    built.objects.get(&i.object_id).map_or("sol", |k| k),
                    i.speed,
                    i.point
                )),
                EventKind::Unstable(_)
                | EventKind::Failed(_)
                | EventKind::FlightControllerCrashed(_) => wrong.push(format!("{:?}", e.kind)),
                _ => {}
            }
        }
        let s = f.last();
        let now = s.poses[7];
        fastest = fastest.max(now.velocity.length());
        let near = route.iter().map(|p| p.distance_squared(now.position));
        off = off.max(near.fold(f64::INFINITY, f64::min).sqrt());
        if !shocks.is_empty() {
            break;
        }
        match lines[..] {
            [_] if kept => flown.push(now),
            [line, second] if ghost_gap.is_none() => {
                ghost_gap = widest_gap(&mut f.session, &flown, line, second);
            }
            _ => {}
        }
        sleep(Duration::from_millis(2));
    }
    f.orders.set(Order::Disarmed);

    let missing = expected.get(done).map_or(String::new(), |(i, _)| {
        format!(", {} manqué", course.gates[*i].id)
    });
    f.check(
        "Passages dans l'ordre et le bon sens",
        done == expected.len() && wrong.is_empty(),
        format!(
            "{done} sur {}{missing} {}",
            expected.len(),
            wrong.join(", ")
        ),
    );
    f.check(
        "Aucun choc",
        shocks.is_empty(),
        shocks.first().cloned().unwrap_or("aucun".into()),
    );
    if timed {
        // Le compte des pas et la fraction du passage donnent le même temps.
        let from_steps = times.iter().step_by(lap.len()).collect::<Vec<_>>();
        let from_steps = from_steps.windows(2).map(|w| w[1] - w[0]);
        let gap = from_steps.zip(&measured).map(|(a, b)| (a - b).abs());
        let gap = gap.fold(0.0, f64::max);
        f.check(
            "Chronomètre",
            measured.len() == laps && gap < 1e-3,
            format!(
                "{} tours, {:.6} ms d'écart au plus",
                measured.len(),
                1e3 * gap
            ),
        );
    }
    if let (true, Some(first)) = (kept, first) {
        let news = f.session.poll_records();
        // Un tour ralenti n'est pas un record : alors, rien ne doit être gardé.
        let slowed = first.unranked.contains(Reasons::SLOWED);
        let told = |n: &RecordNews| matches!(n, RecordNews::Beaten { what: Best::Lap, ns, .. } if *ns == first.ns);
        f.check(
            "Record et fantôme du premier tour",
            news.iter().any(told) != slowed && ghost_gap.map_or(slowed, |gap| gap < 0.01),
            match ghost_gap {
                Some(gap) => format!("{:.2} mm d'écart au plus avec le vol", 1e3 * gap),
                None if slowed => "tour ralenti, non gardé".into(),
                None => format!("aucun fantôme, {news:?}"),
            },
        );
    }
    if whole && done == expected.len() {
        let lap = (times[done - 1] - times[0]) / laps as f64;
        println!(
            "  Tour de {:.0} m en {lap:.1} s, à {:.0} % de la vitesse estimée ({:.1} s estimées à 100 %) ; \
             {fastest:.1} m/s au plus, {off:.2} m d'écart au tracé au plus ; drone non calé",
            report.lap_m,
            100.0 * pace,
            report.lap_s
        );
    }
    println!(
        "{} : {}",
        if f.failures == 0 && whole {
            "✔ Parcours volé en entier"
        } else if f.failures == 0 {
            "✔ Début du parcours volé"
        } else {
            "✘ Parcours non terminé"
        },
        document.id
    );
    Ok(u8::from(f.failures > 0))
}
