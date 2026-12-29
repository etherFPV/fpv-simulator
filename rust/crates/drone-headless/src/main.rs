//! Vols scriptés, mesures et étalonnage, sans affichage.
mod aiming;
mod chase;
mod complete;
mod contents;
mod course;
mod duel;
mod extension;
mod game;
mod lesson;
mod monde;
mod radio;
mod roof;
mod scenario;
mod settings;
mod upright;
mod wind;

use drone_bf_link::{Network, Priority, SitlPaths};
use drone_core::World;
use drone_course::Gate;
use drone_params::DroneParams;
use drone_pilot::aim::{Eyes, Gaze};
use drone_pilot::hands::Hands;
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::sight::Camera;
use drone_pilot::track::Track;
use drone_pilot::{hover, rates};
use drone_runtime::{
    Device, GameSetup, Labels, Level, Pose, ProfileSetup, Replay, Session, SessionConfig,
    SimConfig, Start, environment,
};
use glam::DVec3;
use scenario::Flight;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use weather::{Planet, Scenario, Setup, Weather, WindMap};

const HELP: &str = "\
drone-headless <commande> [options], depuis la racine du dépôt

  vol                    vol scripté : stationnaire et rotations sur trois axes
  complet                contrôle d'un drone composé, avec --partie et --rapport :
                         « plein » : vol, plein gaz, comparaison au calcul ; « faible » : à 25 %
  pannes                 pause de 10 s, radio perdue
  reapparitions          4 réapparitions depuis des attitudes variées
  meteo                  30 s sur place dans la météo donnée par --meteo ; avec --monde, --secondes N
  vent                   inclinaison et dérive calculées dans un vent régulier
  toit                   rase le toit et l'arête d'un cube, avec et sans son sillage, dans le vent
                         donné par --meteo
  monde                  essai du drone sur le monde donné par --monde, ou la Terre : 30 s sur place, 15° en mode
                         Angle, atterrissage, réapparition ; « --partie sol » : le drone doit rester
                         au sol à plein gaz ; « descente » : gaz en bas, de 20 à 5 m ; « ralenti » :
                         gaz en bas, il ne doit pas redescendre
  parcours CARTE.json    contrôle le parcours, puis le vole en entier : passages dans l'ordre et le
                         bon sens, sans aucun choc
  retourne CARTE.json    petit drone tombé sur le dos : désarmé, remis à l'endroit, il redécolle
  poursuite CARTE.json   partie entière contre le drone de tête, avec --niveau et --graine
  lecon LECON.toml CARTE.json
                         vole une leçon connue de src/lesson.rs, bien puis mal, et contrôle ce
                         qu'elle en dit ; --journal obligatoire
  mesure                 cadence de la boucle en stationnaire
  viser CIBLE            duel : touche une cible calculée, « immobile », « ligne » ou « huit » ;
                         --niveau debutant, moyen ou bon
  duel REGLES.toml       duel laser entier contre un autre programme, sur la carte nommée par ces
                         règles ; --niveau et --contre : debutant, moyen ou bon
  rejeu FICHIER          rejoue un journal et vérifie qu'il redonne le même vol
    --carte CARTE.json   sur cette carte ; sinon, sur un sol plat
  radio                  étalonne une radio ou une manette, pas à pas
  contenu DOSSIER        contrôle une extension et liste ses contenus
    --sceller            refait d'abord les empreintes de ses fichiers
    --origine TEXTE      avec --sceller : d'où viennent les fichiers nouveaux
  extension faire DOSSIER ARCHIVE.dext
  extension installer ARCHIVE.dext RACINE [--plus-ancienne]
  extension retirer|revenir ID RACINE
  extension lister BASE RACINE
                         extensions du joueur, comme dans le jeu ; BASE : extensions/etherfpv.base
    --cles FICHIER       clés publiques acceptées ; sinon, celles de la compilation

  --journal FICHIER      enregistre le vol
  --secondes N           durée de la mesure (60)
  --serie N              attitudes de départ des réapparitions, de 0 à 4 (0)
  --allure X             parcours : part de la vitesse estimée par le contrôle, de 0,1 à 1 (0.7)
  --tours N              parcours : nombre de tours (1)
  --mode NOM             parcours : mode de extensions/etherfpv.base, chronomètre contrôlé (aucun)
  --profil DOSSIER       parcours avec --mode : y garde les records, comme volés à la manette ; doit
                         être nouveau, pour ne jamais toucher à ceux d'un joueur (aucun)
  --niveau NOM           poursuite : facile, normal ou expert (normal) ; ou « places » : demande une
                         reprise à chaque place
  --contre NOM           duel : niveau de l'adversaire (moyen)
  --jusqu-a PORTIQUE     parcours : s'arrête après ce passage
  --dans EXTENSION/CARTE parcours : vole dans le décor de cette carte publiée, même départ ; les
                         portiques sont comptés, sans cadre
  --drone FICHIER        physics.toml d'un dossier de extensions/etherfpv.base/data/drones (5inch-6s)
  --monde FICHIER        monde où voler (la Terre)
  --graine N             graine du bruit des capteurs, du vent, et des fautes du joueur en poursuite (1)
  --meteo FICHIER        fichier de extensions/etherfpv.base/data/weather (aucune)
  --betaflight FICHIER   external/betaflight/obj/main/betaflight_SITL.elf
  --reglages FICHIER     betaflight.txt du même dossier : à donner avec --drone
  --partie PARTIE        complet : plein ou faible, la batterie
                         lecon : 1 ou 2, ce vol seulement
  --rapport FICHIER      complet : report.json produit avec physics.toml
  --paquet DOSSIER       duel : un paquet `.dsmap` hors du catalogue, à la place de la carte du mode
  --reseau isole         Betaflight dans un réseau à part, comme en partie à plusieurs ; code 4 si le
                         système refuse. « relais » : en plus, laisse entrer Configurator, comme en
                         vol dans le jeu
  --dossier DOSSIER      travail/headless : réglages et journaux de Betaflight";

#[derive(Clone)]
struct Options {
    pace: f64,
    laps: usize,
    mode: Option<String>,
    profile: Option<PathBuf>,
    until: Option<String>,
    level: String,
    rival: String,
    seed: u64,
    inside: Option<String>,
    seconds: u64,
    series: usize,
    drone: PathBuf,
    weather: Option<PathBuf>,
    world: Option<PathBuf>,
    journal: Option<PathBuf>,
    /// Donné par la commande qui vise.
    gaze: Option<Eyes>,
    elf: PathBuf,
    settings: PathBuf,
    /// `--reglages` donné : le texte doit vraiment servir.
    settings_asked: bool,
    workdir: PathBuf,
    part: String,
    report: PathBuf,
    package: Option<PathBuf>,
    network: Network,
    /// `--reseau relais`
    configurator: bool,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        pace: 0.7,
        laps: 1,
        mode: None,
        profile: None,
        until: None,
        level: "normal".into(),
        rival: "moyen".into(),
        seed: 1,
        inside: None,
        seconds: 60,
        series: 0,
        journal: None,
        gaze: None,
        weather: None,
        world: None,
        drone: "extensions/etherfpv.base/data/drones/5inch-6s/physics.toml".into(),
        elf: "external/betaflight/obj/main/betaflight_SITL.elf".into(),
        settings: "extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt".into(),
        settings_asked: false,
        workdir: "travail/headless".into(),
        part: String::new(),
        report: PathBuf::new(),
        package: None,
        network: Network::Shared,
        configurator: false,
    };
    while let Some(name) = args.next() {
        let value = args.next().ok_or(format!("{name} : valeur absente"))?;
        match name.as_str() {
            "--secondes" => o.seconds = value.parse().map_err(|_| "--secondes : nombre attendu")?,
            "--serie" => o.series = value.parse().map_err(|_| "--serie : nombre attendu")?,
            "--allure" => {
                let pace = value.parse().ok().filter(|x| (0.1..=1.0).contains(x));
                o.pace = pace.ok_or("--allure : de 0.1 à 1")?;
            }
            "--tours" => {
                let laps = value.parse().ok().filter(|n| (1..=20).contains(n));
                o.laps = laps.ok_or("--tours : de 1 à 20")?;
            }
            "--mode" => o.mode = Some(value),
            "--profil" => o.profile = Some(value.into()),
            "--niveau" => o.level = value,
            "--contre" => o.rival = value,
            "--graine" => o.seed = value.parse().map_err(|_| "--graine : nombre attendu")?,
            "--jusqu-a" => o.until = Some(value),
            "--dans" => o.inside = Some(value),
            "--journal" => o.journal = Some(value.into()),
            "--meteo" => o.weather = Some(value.into()),
            "--monde" => o.world = Some(value.into()),
            "--drone" => o.drone = value.into(),
            "--betaflight" => o.elf = value.into(),
            "--reglages" => {
                o.settings = value.into();
                o.settings_asked = true;
            }
            "--partie" => o.part = value,
            "--paquet" => o.package = Some(value.into()),
            "--reseau" if ["isole", "relais"].contains(&&*value) => {
                o.configurator = value == "relais";
                o.network = Network::own().unwrap_or_else(|e| {
                    eprintln!("Réseau isolé refusé par le système : {e}");
                    std::process::exit(NO_NETWORK)
                });
            }
            "--rapport" => o.report = value.into(),
            "--dossier" => o.workdir = value.into(),
            _ => return Err(format!("Option inconnue : {name}")),
        }
    }
    Ok(o)
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))
}

/// Où voler.
struct Place {
    world: World,
    id: [u8; 32],
    start: Pose,
    gates: Vec<Gate>,
    game: Option<GameSetup>,
    /// Vent autour des obstacles, ajouté à la météo demandée.
    wind: Option<Arc<WindMap>>,
}

fn params(o: &Options) -> Result<DroneParams, String> {
    DroneParams::from_toml(&read(&o.drone)?).map_err(|e| e.to_string())
}

/// `--partie` de la commande `monde` : le drone ne doit pas décoller.
const GROUNDED: &str = "sol";

/// Au-dessus d'un sol plat, sans obstacle.
fn start(o: Options) -> Result<Flight, String> {
    let params = params(&o)?;
    start_flat(o, params)
}

fn start_flat(o: Options, params: DroneParams) -> Result<Flight, String> {
    let place = Place {
        world: World::flat(0.0),
        id: [0; 32],
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.3,
        },
        gates: Vec::new(),
        game: None,
        wind: None,
    };
    start_at(o, params, place, |_| Track::default())
}

fn start_at(
    o: Options,
    params: DroneParams,
    place: Place,
    track: impl FnOnce(&rates::Rates) -> Track,
) -> Result<Flight, String> {
    let planet = match &o.world {
        Some(path) => Some(Planet::from_toml(&read(path)?).map_err(|e| e.to_string())?),
        None => None,
    };
    let env = environment(planet.as_ref(), &params).map_err(|e| e.to_string())?;
    let settings = read(&o.settings)?;
    let range = hover::Throttle::read(&settings)?;
    let steady = match hover::hover(&params, &env, range) {
        Some(steady) => steady,
        // Contre-épreuve : c'est ce qui est attendu.
        None if o.part == GROUNDED => hover::Hover {
            omega: f64::NAN,
            throttle: 1.0,
            command: 1.0,
        },
        None => return Err("Ce drone est trop lourd pour ses moteurs".into()),
    };
    let gravity = env.gravity;
    settings::check(&o.workdir, &settings, o.settings_asked)?;
    let weather = match &o.weather {
        Some(path) => {
            let scenario = Scenario::from_toml(&read(path)?).map_err(|e| e.to_string())?;
            // Sur Terre, le scénario a déjà ses propres bornes.
            if let Some(planet) = &planet {
                planet.check_wind(&scenario).map_err(|e| e.to_string())?;
            }
            // Une autre graine donne aussi un autre vent ; 1, celui du fichier.
            let seed = scenario.seed.wrapping_add(o.seed).wrapping_sub(1);
            let setup = Setup {
                scenario,
                seed,
                shelter: 0.0,
                ground_z_m: 0.0,
            };
            let open = Weather::new(setup).map_err(|e| e.to_string())?;
            Some(Arc::new(match place.wind {
                Some(map) => open.with_map(map),
                None => open,
            }))
        }
        None => None,
    };
    let rates = rates::Rates::read(&settings)?;
    let orders = Orders::default();
    let c = &params.camera;
    let camera = Camera::new(c.pos_m.into(), aiming::TILT_DEG, c.fov_h_rad);
    let table = o.gaze.map_or(vec![], |_| hover::table(&params));
    let config = SessionConfig {
        sim: SimConfig {
            params,
            world: place.world,
            env,
            wind: DVec3::ZERO,
            start: place.start,
            seed: o.seed,
            damage: Level::Off,
        },
        world_id: place.id,
        gates: place.gates,
        betaflight: SitlPaths {
            elf: o.elf,
            settings,
            workdir: o.workdir,
        },
    };
    if let Some(root) = &o.profile {
        std::fs::create_dir(root).map_err(|e| format!("--profil {} : {e}", root.display()))?;
    }
    let device = match o.profile {
        Some(_) => Device::Gamepad,
        None => Device::Other,
    };
    let profile = o.profile.map(|root| ProfileSetup {
        root,
        id: "essai".into(),
        labels: Labels::default(),
    });
    let mut pilot = orders.pilot(steady, range, track(&rates), rates.clone(), gravity, device);
    if let Some(eyes) = &o.gaze {
        let hands = Hands::new(table, rates.clone());
        pilot = pilot.with_gaze(Gaze::new(hands, camera, *eyes, o.seed));
    }
    let mut session = Session::start_on(
        o.network,
        config,
        Start {
            weather,
            game: place.game,
            configurator: o.configurator,
            ..Start::default()
        },
        profile,
        Box::new(pilot),
    )
    .map_err(|e| e.to_string())?;
    if let Some(path) = &o.journal {
        session
            .start_recording(path)
            .map_err(|e| format!("{} : {e}", path.display()))?;
    }
    Ok(Flight {
        session,
        orders,
        failures: 0,
        start: place.start.ground,
        steady,
        range,
        rates,
        told: vec![],
    })
}

/// Mesure sans valeur, faute de priorité temps réel ; attendu par `scripts/mesurer.sh`.
const NOT_MEASURABLE: u8 = 3;
/// Le système refuse un réseau à part : rien n'a volé. Lu par `hangar-core`.
const NO_NETWORK: i32 = 4;

/// Rend le code de sortie.
fn run() -> Result<u8, String> {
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
                    f.rates(0.05);
                    f.timing("Boucle");
                    f.no_long_gap();
                }
                "pannes" => {
                    f.pause();
                    f.radio_loss();
                }
                _ => f.respawns(series),
            }
            Ok(u8::from(f.failures > 0))
        }
        "meteo" => {
            let o = options(args)?;
            if o.weather.is_none() {
                return Err("meteo : donner --meteo FICHIER".into());
            }
            // Ailleurs que sur Terre, le pilote compte en m/s² : à manche égal, tout y change.
            let (seconds, hold): (_, fn(DVec3) -> Order) = match o.world {
                None => (30, Order::HoldInWind),
                Some(_) => (o.seconds, Order::HoldSoftInWind),
            };
            let mut f = start(o)?;
            f.hold_in_wind(seconds, hold);
            f.timing("Boucle");
            f.no_long_gap();
            Ok(u8::from(f.failures > 0))
        }
        "monde" => {
            let o = options(args)?;
            let part = o.part.clone();
            let mut f = start(o)?;
            match part.as_str() {
                "" => f.world_trial(),
                GROUNDED => f.stays_down(),
                "descente" => f.sink(),
                "ralenti" => f.stays_up(),
                _ => return Err("--partie : sol, descente ou ralenti".into()),
            }
            f.timing("Boucle");
            f.no_long_gap();
            Ok(u8::from(f.failures > 0))
        }
        "retourne" => {
            let map = args.next().ok_or("retourne : fichier de carte attendu")?;
            upright::run(&map, options(args)?)
        }
        "toit" => roof::run(&options(args)?),
        "vent" => wind::report(&params(&options(args)?)?).map(|()| 0),
        "parcours" => {
            let map = args.next().ok_or("parcours : fichier de carte attendu")?;
            course::run(&map, options(args)?)
        }
        "poursuite" => {
            let map = args.next().ok_or("poursuite : fichier de carte attendu")?;
            chase::run(&map, options(args)?)
        }
        "viser" => {
            let path = args.next().ok_or("viser : immobile, ligne ou huit")?;
            aiming::run(&path, options(args)?)
        }
        "duel" => {
            let rules = args.next().ok_or("duel : fichier de règles attendu")?;
            duel::run(&rules, options(args)?)
        }
        "lecon" => {
            let file = args.next().ok_or("lecon : fichier de leçon attendu")?;
            let map = args.next().ok_or("lecon : fichier de carte attendu")?;
            lesson::run(&file, &map, options(args)?)
        }
        "complet" => complete::run(options(args)?),
        "mesure" => {
            let o = options(args)?;
            let seconds = o.seconds;
            let mut f = start(o)?;
            if !f.take_off(5.0) {
                return Err("Décollage impossible".into());
            }
            f.session.clear_stats();
            sleep(Duration::from_secs(seconds));
            f.cadence();
            if f.session.priorities() != [Priority::Realtime; 2] {
                return Ok(NOT_MEASURABLE);
            }
            Ok(u8::from(f.failures > 0))
        }
        "rejeu" => {
            let path = args.next().ok_or("rejeu : fichier attendu")?;
            let bytes = std::fs::read(&path).map_err(|e| format!("{path} : {e}"))?;
            let (world, id, built) = match (args.next().as_deref(), args.next()) {
                (None, _) => (World::flat(0.0), [0; 32], None),
                (Some("--carte"), Some(map)) => {
                    let (world, id, built) = course::ground(&map)?;
                    (world, id, Some(built))
                }
                _ => return Err("rejeu FICHIER [--carte CARTE.json]".into()),
            };
            let start = Instant::now();
            let mut replay = Replay::new(&bytes, world, id).map_err(|e| e.to_string())?;
            if let Some(b) = &built {
                replay = replay.with_scene(&b.scene);
            }
            let steps = replay.run_to_end().map_err(|e| e.to_string())?;
            for (step, e) in replay.poll_game() {
                println!("{}", game::line(step, &e));
            }
            let seconds = steps as f64 * 1e-3;
            let speed = seconds / start.elapsed().as_secs_f64();
            println!("✔ Rejeu identique : {seconds:.1} s de vol, {speed:.0} fois le temps réel");
            Ok(u8::from(steps == 0))
        }
        "contenu" => contents::run(args).map(|()| 0),
        "extension" => extension::run(args).map(|()| 0),
        "radio" => radio::calibrate().map(|()| 0),
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans ce refus, le vol partirait : il s'arrêterait ici faute de Betaflight, avec un autre message.
    #[test]
    fn a_wind_too_strong_for_the_world_stops_the_flight() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let base = root.join("../../../extensions/etherfpv.base/data");
        let mut o = options(std::iter::empty()).unwrap();
        o.world = Some(base.join("worlds/titan.toml"));
        o.weather = Some(base.join("weather/rafales.toml"));
        o.drone = base.join("drones/5inch-6s/physics.toml");
        o.settings = base.join("drones/5inch-6s/betaflight.txt");
        o.elf = "absent".into();
        let why = start(o).err().expect("vol refusé");
        assert!(why.contains("Vent trop fort"), "{why}");
    }
}
