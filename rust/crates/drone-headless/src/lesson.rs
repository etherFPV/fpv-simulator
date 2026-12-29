//! Leçons volées avec le vrai Betaflight, jugées par la boucle de vol. Le rejeu du journal doit
//! redire les mêmes étapes, les mêmes fins et les mêmes conseils, au pas près.
use crate::scenario::Flight;
use crate::{Options, course, params, start_at};
use drone_pilot::hover;
use drone_pilot::pilot::Order;
use drone_pilot::track::Track;
use drone_runtime::{FlightMode, GameEvent, GameSetup, Lesson, LessonEvent, Outcome, Play, Replay};
use glam::{DVec3, dvec3};
use map_check::{Drone, check};
use map_format::TracePoint;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

fn wait(seconds: f64) {
    sleep(Duration::from_secs_f64(seconds));
}

/// Un essai, et sa fin attendue avec le rang du conseil.
struct Try {
    fly: fn(&mut Flight),
    end: (Outcome, Option<u32>),
}

/// Décolle à 2 m, bouge chaque manche dans les deux sens, puis descend à cette vitesse.
fn controls(f: &mut Flight, down_mps: f64) {
    let above = f.start + DVec3::Z * 2.0;
    for k in 0..3 {
        for side in [0.4, -0.4] {
            let mut sticks = [0.0; 3];
            sticks[k] = side;
            f.orders.set(Order::Nudge(above, sticks));
            wait(0.25);
            f.orders.set(Order::Hold(above));
            wait(0.5);
        }
    }
    let height = f.last().poses[7].position.z - f.start.z;
    // Le point tenu passe sous le sol : les gaz continuent de baisser une fois posé.
    let steps = ((height + 3.0) / down_mps / 0.02) as u32;
    for k in 0..steps {
        let gone = down_mps * 0.02 * f64::from(k);
        f.orders.set(Order::Hold(above - DVec3::Z * gone));
        wait(0.02);
    }
}

fn hold(f: &mut Flight, at: DVec3, seconds: f64) {
    f.orders.set(Order::Hold(f.start + at));
    wait(seconds);
}

/// Hauteur de la leçon 4.
const LEVEL_M: f64 = 3.0;

/// Tout droit devant sur 115 m, à cette hauteur : 8 m/s au plus, 2 m/s² pour partir et freiner.
fn straight(start: DVec3) -> Vec<TracePoint> {
    const LENGTH: f64 = 115.0;
    let point = |k: u32| {
        let along = 0.5 * f64::from(k);
        TracePoint {
            position_m: (start + dvec3(0.0, along, LEVEL_M)).into(),
            direction: DVec3::Y.into(),
            curvature: DVec3::ZERO.into(),
            along_m: along,
            speed_mps: (4.0 * along.min(LENGTH - along)).sqrt().clamp(1.0, 8.0),
            time_s: 0.0,
        }
    };
    (0..=(2.0 * LENGTH) as u32).map(point).collect()
}

/// S'incline de 35° environ, gaz du stationnaire. À 24°, il ne perd que 1,46 m, puis remonte avec la
/// vitesse : la leçon le permet, de peu.
fn lean_without_throttle(f: &mut Flight) {
    let throttle = f.steady.throttle;
    let rate = 145.0 / f.rates.requested(1, 1.0);
    let pitch = f.rates.stick(1, rate);
    f.orders.set(Order::Acro {
        sticks: [0.0, pitch, 0.0],
        throttle,
    });
    wait(0.25);
    f.orders.set(Order::Acro {
        sticks: [0.0; 3],
        throttle,
    });
    let floor = f.start.z + 1.0;
    f.wait(8.0, |s| s.poses[7].position.z < floor);
}

/// Suit cette consigne jusqu'à cette distance au nord du départ.
fn until(f: &mut Flight, order: Order, north_m: f64) {
    f.orders.set(order);
    let end = f.start.y + north_m;
    f.wait(40.0, |s| s.poses[7].position.y > end);
}

/// Hauteur de départ des leçons de préparation A2.
const A2_LEVEL_M: f64 = 3.0;

/// Déplace peu à peu le point tenu de `from` à `to`, depuis le départ, à cette vitesse.
fn glide(f: &mut Flight, from: DVec3, to: DVec3, mps: f64) {
    let steps = (from.distance(to) / mps / 0.05).ceil() as u32;
    for k in 1..=steps {
        let at = from.lerp(to, f64::from(k) / f64::from(steps));
        f.orders.set(Order::Hold(f.start + at));
        wait(0.05);
    }
}

/// Avance penché de 10° jusqu'à `north` m devant le départ, à cette hauteur, puis s'y arrête :
/// tenir un point lointain n'avance qu'à 1,4 m/s.
fn dash(f: &mut Flight, north: f64, height: f64) {
    f.orders.set(Order::Lean {
        degrees: [0.0, 10.0],
        height: f.start.z + height,
    });
    let near = f.start.y + north - 6.0;
    f.wait(20.0, |s| s.poses[7].position.y > near);
    let target = f.start + dvec3(0.0, north, height);
    f.orders.set(Order::Hold(target));
    f.wait(20.0, |s| {
        s.poses[7].position.distance(target) < 2.0 && s.poses[7].velocity.length() < 0.5
    });
}

/// « Un pour un » : monte à 20 m, avance jusqu'à `north` m devant, puis monte à 60 m.
fn away_then_up(f: &mut Flight, north: f64) {
    glide(f, DVec3::Z * A2_LEVEL_M, DVec3::Z * 20.0, 2.5);
    wait(2.0);
    dash(f, north, 20.0);
    wait(3.0);
    glide(f, dvec3(0.0, north, 20.0), dvec3(0.0, north, 60.0), 2.5);
    wait(8.0);
}

/// Mode Angle, penché en avant de tant de degrés, à la hauteur des leçons A2.
fn lean(f: &Flight, forward_deg: f64) {
    f.orders.set(Order::Lean {
        degrees: [0.0, forward_deg],
        height: f.start.z + A2_LEVEL_M,
    });
}

/// « S'arrêter à temps » : passe la borne 40 à 10 m/s environ, ne change rien pendant une seconde,
/// le temps de réagir, puis se cabre de tant de degrés.
fn run_then_brake(f: &mut Flight, back_deg: f64) {
    // Penché de 20°, il passe la borne sous 5 m de haut.
    lean(f, 17.0);
    let line = f.start.y + 40.0;
    f.wait(10.0, |s| s.poses[7].position.y > line);
    let from = f.last().poses[7];
    wait(1.0);
    lean(f, -back_deg);
    f.wait(12.0, |s| s.poses[7].velocity.y < 0.3);
    let here = f.last().poses[7].position;
    println!(
        "  {:.1} m/s à la borne, 1 s de réaction, cabré de {back_deg}° : arrêt en {:.1} m",
        from.velocity.y,
        here.y - from.position.y
    );
    f.orders.set(Order::Hold(here));
    wait(6.0);
}

/// « Trois mètres par seconde » : 43 m devant, à cette vitesse, tenue par l'inclinaison.
fn creep(f: &mut Flight, mps: f64) {
    let end = f.start.y + 43.0;
    for _ in 0..2_000 {
        let p = f.last().poses[7];
        if p.position.y > end {
            break;
        }
        lean(f, (4.0 * (mps - p.velocity.y)).clamp(-8.0, 8.0));
        wait(0.02);
    }
    let here = f.last().poses[7].position;
    f.orders.set(Order::Hold(here));
    wait(1.0);
}

/// Le dernier portique est à 95 m au nord du départ.
const PAST_GATES_M: f64 = 98.0;

fn tries(lesson: &str) -> Option<Vec<Try>> {
    let good = (Outcome::Success, None);
    let bad = (Outcome::Failed, Some(0));
    Some(match lesson {
        "lecon-1" => vec![
            Try {
                fly: |f| controls(f, 0.5),
                end: good,
            },
            Try {
                // Touche le sol à 1,5 m/s environ : trop vite, mais sous les 2 m/s d'un choc.
                fly: |f| controls(f, 1.1),
                end: bad,
            },
        ],
        // Le vol fautif durerait les 90 s de la leçon : il est dans `drone-rules/tests/lessons.rs`.
        "lecon-2" => vec![Try {
            fly: |f| hold(f, dvec3(0.0, 5.0, 2.0), 14.0),
            end: good,
        }],
        "lecon-3" => vec![
            Try {
                fly: |f| hold(f, dvec3(0.0, 20.0, 2.2), 20.0),
                end: good,
            },
            Try {
                // Penché en avant sans jamais redresser.
                fly: |f| {
                    let above = f.start + DVec3::Z * 2.2;
                    f.orders.set(Order::Nudge(above, [0.0, 0.4, 0.0]));
                    wait(8.0);
                },
                end: bad,
            },
        ],
        "lecon-4" => vec![
            Try {
                fly: |f| until(f, Order::Follow, 105.0),
                end: good,
            },
            Try {
                fly: lean_without_throttle,
                end: bad,
            },
        ],
        "lecon-5" => vec![
            Try {
                fly: |f| until(f, Order::Follow, PAST_GATES_M),
                end: good,
            },
            Try {
                // À côté des portiques de 4 m : un mètre dehors.
                fly: |f| until(f, Order::FollowAside(DVec3::X * 3.0), PAST_GATES_M),
                end: (Outcome::Failed, Some(4)),
            },
        ],
        "a2-un-pour-un" => vec![
            Try {
                fly: |f| away_then_up(f, 105.0),
                end: good,
            },
            Try {
                // Monte au-dessus de 30 m avant la borne 60.
                fly: |f| away_then_up(f, 40.0),
                end: (Outcome::Failed, Some(5)),
            },
        ],
        "a2-arret" => vec![
            Try {
                fly: |f| run_then_brake(f, 30.0),
                end: good,
            },
            Try {
                // Freinage mou.
                fly: |f| run_then_brake(f, 2.0),
                end: bad,
            },
        ],
        "a2-basse-vitesse" => vec![
            Try {
                fly: |f| creep(f, 2.3),
                end: good,
            },
            Try {
                fly: |f| creep(f, 5.0),
                end: bad,
            },
        ],
        _ => return None,
    })
}

pub fn run(file: &str, map: &str, o: Options) -> Result<u8, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
    let lesson = Lesson::from_toml(&text, "etherfpv.base").map_err(|e| e.to_string())?;
    let (document, built) = course::open(map)?;
    if document.id != lesson.map.name() {
        return Err(format!("{} se vole sur {}", lesson.id, lesson.map));
    }
    let mut tries = tries(lesson.id.name()).ok_or("Leçon inconnue du pilote d'essai")?;
    if !o.part.is_empty() {
        let rank = o.part.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        let rank = rank.filter(|n| *n < tries.len());
        tries = vec![tries.swap_remove(rank.ok_or("--partie : rang d'un essai de la leçon")?)];
    }
    let journal = o.journal.clone().ok_or("lecon : --journal manque")?;
    let params = params(&o)?;
    let mut place = course::place(&built, None)?;
    place.game = Some(GameSetup::new(
        Play::Lesson(Arc::new(lesson.clone())),
        Arc::new(built.course.clone()),
        built.scene.footprint(),
    ));
    let (world, id) = (place.world.clone(), place.id);
    let acro = lesson.flight == FlightMode::Acro;
    let points = match lesson.id.name() {
        "lecon-4" => straight(place.start.ground),
        "lecon-5" => {
            let drone = Drone::new(&params).map_err(|e| e.to_string())?;
            course::whole_line(&check(&document, &built, &drone).line, 0)
        }
        _ => vec![],
    };
    let height = points
        .first()
        .map(|p| p.position_m[2] - place.start.ground.z);
    let a2 = lesson.id.name().starts_with("a2-");
    let height = height.unwrap_or(if a2 { A2_LEVEL_M } else { 2.0 });
    let (pace, throttle) = (o.pace, hover::table(&params));
    let mut f = start_at(o, params.clone(), place, |rates| {
        Track::new(&points, pace, throttle, rates.clone())
    })?;
    for (k, t) in tries.iter().enumerate() {
        if k > 0 {
            f.respawn();
        }
        // Une leçon en Acro ne commence qu'à un décollage en Acro.
        let up = if acro {
            f.climb(height)
        } else {
            f.take_off(height)
        };
        if !up {
            f.check("Décollage", false, format!("{height:.1} m non tenus"));
            return Ok(1);
        }
        (t.fly)(&mut f);
        f.orders.set(Order::Disarmed);
        wait(0.1);
    }
    f.events();
    let live = std::mem::take(&mut f.told);
    let failures = f.failures;
    // Fermer la session finit d'écrire le journal.
    drop(f);
    let bytes = std::fs::read(&journal).map_err(|e| format!("{} : {e}", journal.display()))?;
    let mut replay = Replay::new(&bytes, world, id).map_err(|e| e.to_string())?;
    replay.run_to_end().map_err(|e| e.to_string())?;
    let told = replay.poll_game();
    // Le vol s'arrête de lire avant la fin du journal : le rejeu peut en dire plus.
    let same = told.starts_with(&live);
    println!("{} rejeu identique", if same { "✔" } else { "✘" });
    let ends = live.iter().filter_map(|(_, e)| match e {
        GameEvent::Lesson(LessonEvent::TryEnd {
            outcome, advice, ..
        }) => Some((*outcome, *advice)),
        _ => None,
    });
    let ends: Vec<_> = ends.collect();
    let ok = same && failures == 0 && ends.iter().eq(tries.iter().map(|t| &t.end));
    println!(
        "{} {} : {}",
        if ok { "✔" } else { "✘" },
        lesson.id.name(),
        ends.iter()
            .map(|e| format!("{:?}", e.0))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(u8::from(!ok))
}
