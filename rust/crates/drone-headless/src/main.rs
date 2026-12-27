//! Vols scriptés, mesures et étalonnage, sans affichage.
mod pilot;
mod scenario;

use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_runtime::{Pose, Session, SessionConfig, SimConfig};
use glam::DVec3;
use pilot::Orders;
use scenario::Flight;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

const HELP: &str = "\
drone-headless <commande> [options], depuis la racine du dépôt

  vol                    vol scripté : stationnaire et rotations sur trois axes
  pannes                 pause de 10 s, radio perdue
  reapparitions          4 réapparitions depuis des attitudes variées
  mesure                 cadence de la boucle en stationnaire

  --secondes N           durée de la mesure (60)
  --serie N              attitudes de départ des réapparitions, de 0 à 4 (0)
  --drone FICHIER        config/drones/5inch-6s.toml
  --betaflight FICHIER   external/betaflight/obj/main/betaflight_SITL.elf
  --reglages FICHIER     config/betaflight/5inch-6s.txt
  --dossier DOSSIER      travail/headless : réglages et journaux de Betaflight";

struct Options {
    seconds: u64,
    series: usize,
    drone: PathBuf,
    betaflight: SitlPaths,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        seconds: 60,
        series: 0,
        drone: "config/drones/5inch-6s.toml".into(),
        betaflight: SitlPaths {
            elf: "external/betaflight/obj/main/betaflight_SITL.elf".into(),
            config: "config/betaflight/5inch-6s.txt".into(),
            workdir: "travail/headless".into(),
        },
    };
    while let Some(name) = args.next() {
        let value = args.next().ok_or(format!("{name} : valeur absente"))?;
        match name.as_str() {
            "--secondes" => o.seconds = value.parse().map_err(|_| "--secondes : nombre attendu")?,
            "--serie" => o.series = value.parse().map_err(|_| "--serie : nombre attendu")?,
            "--drone" => o.drone = value.into(),
            "--betaflight" => o.betaflight.elf = value.into(),
            "--reglages" => o.betaflight.config = value.into(),
            "--dossier" => o.betaflight.workdir = value.into(),
            _ => return Err(format!("Option inconnue : {name}")),
        }
    }
    Ok(o)
}

fn start(o: Options) -> Result<Flight, String> {
    let text =
        std::fs::read_to_string(&o.drone).map_err(|e| format!("{} : {e}", o.drone.display()))?;
    let params = DroneParams::from_toml(&text).map_err(|e| e.to_string())?;
    let orders = Orders::new();
    let config = SessionConfig {
        sim: SimConfig {
            params,
            world: World {
                ground_z: Some(0.0),
            },
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.3,
            },
            seed: 1,
        },
        world_id: [0; 32],
        betaflight: o.betaflight,
    };
    let session = Session::start(config, Box::new(orders.pilot())).map_err(|e| e.to_string())?;
    Ok(Flight {
        session,
        orders,
        failures: 0,
        start: DVec3::ZERO,
    })
}

fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    match command.as_str() {
        "vol" | "pannes" | "reapparitions" => {
            let o = options(args)?;
            let series = o.series;
            let mut f = start(o)?;
            f.hover();
            match command.as_str() {
                _ if f.failures > 0 => {}
                "vol" => {
                    f.session.clear_stats();
                    f.rates();
                    f.timing("Boucle");
                }
                "pannes" => {
                    f.pause();
                    f.radio_loss();
                }
                _ => f.respawns(series),
            }
            Ok(f.failures == 0)
        }
        "mesure" => {
            let o = options(args)?;
            let seconds = o.seconds;
            let mut f = start(o)?;
            if !f.take_off(5.0) {
                return Err("Décollage impossible".into());
            }
            f.session.clear_stats();
            sleep(Duration::from_secs(seconds));
            f.timing("Mesure");
            Ok(f.failures == 0)
        }
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
