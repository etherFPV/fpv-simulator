//! Records à battre, lus sans session.
use crate::catalog::DsCatalog;
use crate::session::{Failure, build, check_drone, damage_level};
use crate::types::*;
use drone_core::Environment;
use drone_runtime::{BestTimes, Choice, Device, Flight, best_times};
use std::path::Path;
use weather::Setup;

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
    let weather = q.weather.map(|id| {
        let scenario = catalog.weather(id)?;
        build(Setup {
            seed: q.seed.unwrap_or(scenario.seed),
            scenario,
            shelter: q.shelter,
            ground_z_m: 0.0,
        })
    });
    let (params, env) = match q.world {
        None => (catalog.drone(q.drone)?.params, Environment::default()),
        Some(id) => {
            let world = catalog.world(id)?;
            check_drone(&world, q.drone)?;
            (world.drone.params, world.env)
        }
    };
    let choice = Choice {
        damage: damage_level(q.damage)?,
        weather: weather.transpose()?,
        mode: &catalog.mode(q.mode)?,
        params: &params,
        env,
        map: catalog.map_hash(q.map)?,
    };
    let found = best_times(root, id, choice).map_err(|e| Failure::Failed(e.to_string()))?;
    Ok((found.0.iter().map(convert).collect(), found.1.join(" ; ")))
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
