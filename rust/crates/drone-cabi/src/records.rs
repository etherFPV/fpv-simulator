//! Records à battre, leçons et leur progression, lus sans session.
use crate::catalog::DsCatalog;
use crate::session::{Failure, both, build, check_drone, damage_level, text};
use crate::types::*;
use drone_core::Environment;
use drone_runtime::{
    BestTimes, Choice, Device, Flight, FlightMode, Kind, Play, Text, Tries, best_times, progress,
};
use std::path::Path;
use weather::{CELL_M, Setup, WindMap};

/// [`DsRecordQuery`], pointeurs lus.
pub struct Query<'a> {
    pub mode: &'a [u8],
    pub map: &'a [u8],
    pub drone: &'a [u8],
    pub weather: Option<&'a [u8]>,
    pub seed: Option<u64>,
    pub shelter: f64,
    pub damage: u32,
    pub world: Option<&'a [u8]>,
}

/// Les records, et les notes du profil.
pub fn read(
    catalog: &DsCatalog,
    root: &Path,
    id: &str,
    q: &Query,
) -> Result<(Vec<DsRecord>, String), Failure> {
    let found = choose(catalog, q, |choice| best_times(root, id, choice))?;
    let found = found.map_err(|e| Failure::Failed(e.to_string()))?;
    Ok((found.0.iter().map(convert).collect(), found.1.join(" ; ")))
}

/// Les mêmes choix que ceux du vol.
fn choose<T>(catalog: &DsCatalog, q: &Query, then: impl FnOnce(Choice) -> T) -> Result<T, Failure> {
    let package = catalog.package(q.map)?;
    let mut obstacles = false;
    let weather = q.weather.map(|id| {
        let scenario = catalog.weather(id)?;
        let ground_z_m = package.course.start.position_m[2];
        // Même choix que le vol, sans calculer le vent.
        obstacles = scenario.wind_mps > 0.0
            && WindMap::is_needed(&package.scene, &scenario, ground_z_m, CELL_M);
        let setup = Setup {
            seed: q.seed.unwrap_or(scenario.seed),
            scenario,
            shelter: q.shelter,
            ground_z_m,
        };
        // L'abri demandé doit rester possible, même s'il ne compte pas.
        let open = build(setup.clone())?;
        if obstacles {
            build(setup.sheltered_by_map())
        } else {
            Ok(open)
        }
    });
    let (params, env) = match q.world {
        None => (catalog.drone(q.drone)?.params, Environment::default()),
        Some(id) => {
            let world = catalog.world(id)?;
            check_drone(&world, q.drone)?;
            (world.drone.params, world.env)
        }
    };
    Ok(then(Choice {
        damage: damage_level(q.damage)?,
        weather: weather.transpose()?,
        obstacles,
        mode: &catalog.mode(q.mode)?,
        params: &params,
        env,
        map: package.map_hash,
    }))
}

pub fn count(t: &Tries) -> DsProgress {
    DsProgress {
        successes: t.last.iter().filter(|ok| **ok).count() as u32,
        tries: t.last.len() as u32,
        total: t.total,
        done: t.done_unix_s.is_some().into(),
        done_unix_s: t.done_unix_s.unwrap_or(0) as i64,
    }
}

/// La progression, et ses notes.
pub fn lesson(
    catalog: &DsCatalog,
    root: &Path,
    profile: &str,
    id: &[u8],
    device: u32,
) -> Result<(DsProgress, String), Failure> {
    let device = match device {
        DS_DEVICE_RADIO => Device::Radio,
        DS_DEVICE_GAMEPAD => Device::Gamepad,
        _ => return Err(Failure::Argument("Appareil inconnu")),
    };
    let found = progress(root, profile, &catalog.lesson(id)?, device);
    let (tries, notes) = found.map_err(|e| Failure::Failed(e.to_string()))?;
    Ok((count(&tries), notes.join(" ; ")))
}

pub fn info(play: &Play) -> DsModeInfo {
    let any = text("");
    match play {
        Play::Mode(m) => DsModeInfo {
            kind: match m.kind {
                Kind::Race => DS_MODE_RACE,
                _ => DS_MODE_FREE,
            },
            flight_mode: DS_WANTED_ANY,
            needed: 0,
            last: 0,
            text: both(&Text::default()),
            map: any,
            drone: any,
            weather: any,
            prerequisite: any,
        },
        Play::Lesson(l) => DsModeInfo {
            kind: DS_MODE_LESSON,
            flight_mode: match l.flight {
                FlightMode::Any => DS_WANTED_ANY,
                FlightMode::Angle => DS_WANTED_ANGLE,
                FlightMode::Acro => DS_WANTED_ACRO,
            },
            needed: l.needed.into(),
            last: l.last.into(),
            text: both(&l.text),
            map: text(l.map.as_str()),
            drone: text(l.drone.as_str()),
            // Seule météo permise dans une leçon.
            weather: text("etherfpv.base/calme"),
            prerequisite: l.requires.first().map_or(any, |r| text(r.as_str())),
        },
    }
}

fn convert(b: &BestTimes) -> DsRecord {
    let both = [&b.lap, &b.three_laps];
    let [lap_ns, three_ns] = both.map(|r| r.as_ref().map_or(0, |r| r.ns));
    DsRecord {
        lap_ns,
        three_ns,
        unix_s: both
            .iter()
            .filter_map(|r| Some(r.as_ref()?.unix_s))
            .max()
            .unwrap_or(0) as i64,
        flight: match b.flight {
            Flight::Acro => DS_FLIGHT_ACRO,
            Flight::Assisted => DS_FLIGHT_ASSISTED,
        },
        device: match b.device {
            Device::Gamepad => DS_DEVICE_GAMEPAD,
            _ => DS_DEVICE_RADIO,
        },
        ranked: b.ranked.into(),
        has_ghost: b.lap.as_ref().is_some_and(|r| r.ghost.is_some()).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Avec des murs, le vol suit leur vent et oublie l'abri : la question aussi.
    #[test]
    fn records_are_asked_with_the_wind_of_the_map() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let Ok(catalog) = DsCatalog::open(&base, None) else {
            panic!("catalogue de base refusé")
        };
        for (map, weather, expected) in [
            ("bando", "venteux", (true, 0.0)),
            ("bando", "calme", (false, 0.5)),
        ] {
            let query = Query {
                mode: b"contre-la-montre",
                map: map.as_bytes(),
                drone: b"5inch-6s",
                world: None,
                weather: Some(weather.as_bytes()),
                seed: None,
                shelter: 0.5,
                damage: DS_DAMAGE_OFF,
            };
            let seen = choose(&catalog, &query, |c| {
                (c.obstacles, c.weather.unwrap().setup().shelter)
            });
            assert_eq!(seen.ok(), Some(expected), "{map}, {weather}");
        }
    }
}
