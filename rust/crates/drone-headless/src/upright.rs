//! Petit drone tombé sur le dos : désarmé, le jeu le remet à l'endroit, puis il repart, avec le vrai
//! Betaflight.
use crate::scenario::Flight;
use crate::{Options, course, params, start_at};
use drone_pilot::pilot::Order;
use drone_pilot::track::Track;
use drone_runtime::{GameEvent, Phase};
use glam::DVec3;
use std::thread::sleep;
use std::time::Duration;

/// Franchement sur le dos : la limite du jeu est 60°, soit 0,5.
const OVERTURNED_COS: f64 = 0.3;

fn up(f: &mut Flight) -> f64 {
    (f.last().poses[7].attitude * DVec3::Z).z
}

pub fn run(map: &str, o: Options) -> Result<u8, String> {
    let (_, built) = course::open(map)?;
    let mode = o.mode.clone().unwrap_or("vol-libre".into());
    let place = course::place(&built, Some(&mode))?;
    let world = place.world.clone();
    let params = params(&o)?;
    let mut f = start_at(o, params, place, |_| Track::default())?;
    if !f.take_off(1.0) {
        f.check("Décollage", false, "impossible".into());
        return Ok(1);
    }
    // Un tonneau arrêté à moitié, gaz coupés. Il peut rebondir et retomber à l'endroit, ou rester
    // penché contre un meuble : autre essai, depuis le départ.
    let mut falls = 0;
    while up(&mut f) > OVERTURNED_COS && falls < 6 {
        falls += 1;
        if falls > 1 {
            f.respawn();
            if !f.take_off(1.0) {
                break;
            }
        }
        let throttle = f.steady.throttle;
        let roll = |stick, throttle| Order::Acro {
            sticks: [stick, 0.0, 0.0],
            throttle,
        };
        // Vers le milieu de la pièce : tombé au pied d'un mur, il le toucherait en redécollant.
        f.orders.set(roll(-1.0, throttle));
        f.wait(2.0, |s| (s.poses[7].attitude * DVec3::Z).z < -0.8);
        f.orders.set(roll(0.0, 0.0));
        sleep(Duration::from_secs(3));
    }
    let (back, there) = (up(&mut f), f.last().poses[7].position);
    let armed = f.last().fc.armed;
    let early = helped(&mut f);
    f.check(
        "Sur le dos, armé : le jeu n'y touche pas",
        back < OVERTURNED_COS && armed && !early,
        format!("haut du drone {back:.2}, armé : {armed}, chute n° {falls}"),
    );
    f.orders.set(Order::Disarmed);
    let ready = f.wait(5.0, |s| {
        (s.poses[7].attitude * DVec3::Z).z > 0.95
            && s.phase == Phase::Flying
            && !s.fc.armed
            && s.fc.blocks.is_empty()
    });
    let moved = f.last().poses[7].position.distance(there);
    let told = helped(&mut f);
    // Rien à moins de 25 cm autour du drone tombé, sol à part : il a la place, donc sur place, à
    // 10 cm près. Contre un meuble, posé à côté : un mètre au plus, voir `Sim::turn_over`.
    // Jamais au départ, qui est bien plus loin.
    let open = world.is_clear(there + DVec3::Z * 0.30, 0.25);
    let (most, case) = if open {
        (0.1, "sans obstacle")
    } else {
        (1.1, "contre un obstacle")
    };
    f.check(
        "Désarmé : remis à l'endroit là où il est tombé, prêt à armer",
        ready.is_some() && told && moved < most,
        format!(
            "après {ready:.2?} s, annoncé : {told}, {case}, déplacé de {moved:.2} m ({most} m au plus)"
        ),
    );
    f.start = f.last().poses[7].position;
    let flown = f.take_off(1.0);
    sleep(Duration::from_secs(3));
    let error = f.last().poses[7].position.distance(f.start + DVec3::Z);
    f.check(
        "Réarmé, redécollé",
        flown && error < 0.3,
        format!("écart {error:.2} m à 1 m du sol"),
    );
    Ok(u8::from(f.failures > 0))
}

/// Vrai si le jeu a dit avoir remis le drone à l'endroit.
fn helped(f: &mut Flight) -> bool {
    f.events();
    let upright = |e: &(u64, GameEvent)| matches!(e.1, GameEvent::Upright { .. });
    f.told.iter().any(upright)
}
