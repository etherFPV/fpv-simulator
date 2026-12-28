//! Un parcours contrôlé, volé en entier avec le vrai Betaflight et le vrai décor de la carte.
use crate::pilot::Order;
use crate::track::Track;
use crate::{Options, Place, hover, params, start_at};
use drone_core::World;
use drone_course::{GateKind, map_hash};
use drone_runtime::{EventKind, Pose};
use glam::DVec3;
use map_check::{Drone, check};
use map_core::{Document, PassDirection, Quality, build};
use std::thread::sleep;
use std::time::Duration;

pub fn run(map: &str, o: Options) -> Result<u8, String> {
    let text = std::fs::read_to_string(map).map_err(|e| format!("{map} : {e}"))?;
    let document = Document::from_json(&text).map_err(|e| e.to_string())?;
    let built = build(&document, Quality::Final).map_err(|e| e.to_string())?;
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
    let json = course.to_json().map_err(|e| e.to_string())?;
    let ground = DVec3::from_array(course.start.position_m);
    let place = Place {
        world: World::from_scene(&built.scene).map_err(|e| e.to_string())?,
        id: map_hash(&built.scene.to_bytes(), json.as_bytes()),
        start: Pose {
            ground,
            yaw: course.start.azimuth_deg.to_radians(),
        },
        gates: course.gates.clone(),
    };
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

    let (laps, pace, height) = (o.laps, o.pace, line.approach[0].position_m.z - ground.z);
    let throttle: Vec<_> = (1..40)
        .map_while(|k| {
            let push = 2.0 * f64::from(k);
            Some([push, hover::push(&params, push)?.throttle])
        })
        .collect();
    let limit_s = 10.0 + 2.0 * (laps + 1) as f64 * report.lap_s / pace;
    let mut f = start_at(o, params, place, |rates| {
        Track::new(&line, laps, pace, throttle, rates.clone())
    })?;
    if !f.take_off(height) {
        f.check("Décollage", false, format!("{height:.1} m non tenus"));
        return Ok(1);
    }
    f.session.poll_events();
    f.orders.set(Order::Follow);

    let path: Vec<_> = line
        .approach
        .iter()
        .chain(&line.points)
        .map(|p| p.position_m)
        .collect();
    let (mut done, mut wrong, mut shocks) = (0, vec![], vec![]);
    let (mut off, mut fastest) = (0.0f64, 0.0f64);
    let mut times = vec![];
    let begin = f.last().time_s;
    while done < expected.len() && f.last().time_s - begin < limit_s && f.session.is_running() {
        for e in f.session.poll_events() {
            match e.kind {
                EventKind::Gate { index, crossing } => {
                    let seen = (index, crossing.forward);
                    if expected.get(done) == Some(&seen) {
                        done += 1;
                        times.push(e.step as f64 * 1e-3);
                    } else if course.gates[index].kind == GateKind::Gate {
                        // Un drapeau ou une haie se croise aussi de loin, sans que cela compte.
                        wrong.push(course.gates[index].id.clone());
                    }
                }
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
        let near = path.iter().map(|p| p.distance_squared(now.position));
        off = off.max(near.fold(f64::INFINITY, f64::min).sqrt());
        if !shocks.is_empty() {
            break;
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
