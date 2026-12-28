//! Leçons volées avec le vrai Betaflight. Le jeu ne les branche pas encore sur la boucle de vol :
//! elles sont jugées en rejouant le journal, pas à pas, comme la boucle le ferait.
use crate::scenario::Flight;
use crate::{Options, course, params, start_at};
use drone_params::DroneParams;
use drone_pilot::pilot::Order;
use drone_pilot::track::Track;
use drone_rules::{Events, Game, GameEvent, Lesson, LessonEvent, Outcome};
use drone_runtime::{Replay, body};
use glam::{DVec3, dvec3};
use map_core::Build;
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
        _ => return None,
    })
}

/// Ce que la leçon dit de ce vol, avec le pas.
fn judge(
    lesson: &Arc<Lesson>,
    built: &Build,
    params: &DroneParams,
    mut replay: Replay,
) -> Result<Vec<(u64, LessonEvent)>, String> {
    let course = Arc::new(built.course.clone());
    let game = Game::teach(lesson.clone(), course, None, body(params), 0);
    let mut game = game.map_err(|e| e.to_string())?;
    let mut told = vec![];
    while let Some(done) = replay.advance().map_err(|e| e.to_string())? {
        let step = replay.sim().steps();
        let mut out = Events::new();
        if replay
            .poll_game()
            .iter()
            .any(|(_, e)| *e == GameEvent::Respawn)
        {
            game.respawned(&mut out);
            told.extend(game.lesson_event().map(|e| (step, e)));
            out.clear();
        }
        let _ = game.step(&replay.tick(&done), &mut out);
        told.extend(game.lesson_event().map(|e| (step, e)));
    }
    Ok(told)
}

pub fn run(file: &str, map: &str, o: Options) -> Result<u8, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
    let lesson = Lesson::from_toml(&text, "etherfpv.base").map_err(|e| e.to_string())?;
    let (document, built) = course::open(map)?;
    if document.id != lesson.map.name() {
        return Err(format!("{} se vole sur {}", lesson.id, lesson.map));
    }
    let tries = tries(lesson.id.name()).ok_or("Leçon inconnue du pilote d'essai")?;
    let journal = o.journal.clone().ok_or("lecon : --journal manque")?;
    let params = params(&o)?;
    // Le vol libre fait noter au journal ce que le pilote reçoit.
    let place = course::place(&built, Some("vol-libre"))?;
    let (world, id) = (place.world.clone(), place.id);
    let mut f = start_at(o, params.clone(), place, |_| Track::default())?;
    for (k, t) in tries.iter().enumerate() {
        if k > 0 {
            f.respawn();
        }
        if !f.take_off(2.0) {
            f.check("Décollage", false, "2 m non tenus".into());
            return Ok(1);
        }
        (t.fly)(&mut f);
        f.orders.set(Order::Disarmed);
        wait(0.1);
    }
    let failures = f.failures;
    // Fermer la session finit d'écrire le journal.
    drop(f);
    let bytes = std::fs::read(&journal).map_err(|e| format!("{} : {e}", journal.display()))?;
    let replay = Replay::new(&bytes, world, id).map_err(|e| e.to_string())?;
    let told = judge(&Arc::new(lesson.clone()), &built, &params, replay)?;
    for (step, e) in &told {
        println!("  leçon {step} {e:?}");
    }
    let ends = told.iter().filter_map(|(_, e)| match e {
        LessonEvent::TryEnd {
            outcome, advice, ..
        } => Some((*outcome, *advice)),
        LessonEvent::Step { .. } => None,
    });
    let ends: Vec<_> = ends.collect();
    let ok = failures == 0 && ends.iter().eq(tries.iter().map(|t| &t.end));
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
