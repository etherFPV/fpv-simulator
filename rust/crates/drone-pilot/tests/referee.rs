//! L'arbitre dans la boucle du joueur, avec le vrai Betaflight et un adversaire récité.
use content_id::ContentId;
use drone_bf_link::SitlPaths;
use drone_core::World;
use drone_pilot::referee::{Outcome, Referee, Refusal};
use drone_pilot::seat::{Seat, SeatSetup};
use drone_rules::{Cone, DuelMode};
use drone_runtime::Level;
use drone_runtime::catalog::ContentCatalog;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const RULES: &str = include_str!("../../drone-headless/essais/duel-bando.toml");
/// Immobile dix mètres au-dessus du départ, il vise droit vers le bas : l'axe du tir monte de 10 degrés
/// dans le drone. Il se déclare impossible quand ce fichier paraît.
const RECITER: &str = r#"
import os, sys, time
x, y, z, stop = sys.argv[1:]
print("PILOTE 2", flush=True)
while not os.path.exists(stop):
    print("POSE", time.monotonic_ns(), x, y, float(z) + 10, "0 0.766044 0 0.642788")
    print("ETAT 0 1 0 0 0 1 0 0 0 0", flush=True)
    time.sleep(0.01)
print("IMPOSSIBLE essai", flush=True)
time.sleep(5)
"#;

/// L'adversaire renonce en plein duel : le vol libre qui suit a quatre hélices normales.
#[test]
#[ignore = "vrai Betaflight"]
fn a_duel_refused_in_the_middle_frees_the_propellers() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("refus");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let base = format!("{ROOT}/extensions/etherfpv.base");
    let catalog = ContentCatalog::open(Path::new(&base)).unwrap();
    let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
    let drone = ContentId::resolve("5inch-6s", "etherfpv.base").unwrap();
    let drone = catalog.drone(&drone).unwrap();
    let package = catalog.map(&mode.map).unwrap();
    let world = World::from_scene(&package.scene).unwrap();
    let camera = drone.params.camera.pos_m.into();
    let mut seat = Seat::launch(SeatSetup {
        params: drone.params,
        betaflight: SitlPaths {
            elf: format!("{ROOT}/external/betaflight/obj/main/betaflight_SITL.elf").into(),
            settings: drone.settings,
            workdir: dir.clone(),
        },
        world: world.clone(),
        world_id: package.map_hash,
        mode: mode.clone(),
        damage: Level::Realistic,
        level: "moyen".into(),
        seed: 1,
        start: 0,
    })
    .unwrap();

    let stop = dir.join("stop");
    let mut rival = Command::new("python3");
    rival.args(["-c", RECITER]);
    rival.args(mode.starts[0].ground.to_array().map(|v| v.to_string()));
    rival.arg(&stop);
    let me = &mut seat.session;
    let referee = Referee::new(me, mode, Cone::Wide, 1, world, camera, rival);
    let mut referee = referee.unwrap();
    let limit = Instant::now() + Duration::from_secs(40);
    let bridled = |s: &mut Seat| s.session.snapshot().laser != [0; 4];

    while !bridled(&mut seat) {
        assert!(Instant::now() < limit, "jamais touché");
        let outcome = referee.step(&mut seat.session, &mut vec![]);
        assert_eq!(outcome, Ok(Outcome::Running));
        sleep(Duration::from_millis(10));
    }
    fs::write(&stop, "").unwrap();
    while referee.step(&mut seat.session, &mut vec![]) != Err(Refusal::Rival("essai".into())) {
        assert!(Instant::now() < limit, "refus jamais dit");
        sleep(Duration::from_millis(10));
    }
    sleep(Duration::from_millis(200));
    assert!(!bridled(&mut seat), "hélices encore bridées");
}
