//! Session complète avec le vrai Betaflight : `scripts/verifier.sh complet`.
use drone_bf_link::{
    CONFIGURATOR_PORT, EepromStore, GAME_PORT, MspClient, Network, Saved, SitlPaths, VersionReason,
    exposed_ports,
};
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_runtime::*;
use glam::{DQuat, DVec3};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

const ARM_LINE: &str = "aux 0 0 0 1700 2100 0 0";

fn sticks(arm_channel: usize, arm: u16, throttle: u16) -> [u16; 16] {
    let mut c = [1000; 16];
    c[..4].copy_from_slice(&[1500, 1500, throttle, 1500]);
    c[5] = 2000;
    c[arm_channel] = arm;
    c
}

struct Flight {
    session: Session,
    rc: Arc<Mutex<Option<[u16; 16]>>>,
    workdir: PathBuf,
    seen: Vec<EventKind>,
}

impl Flight {
    /// `arm_line` remplace la plage d'armement des réglages livrés.
    fn start(name: &str, arm_line: &str) -> Self {
        Self::start_in_wind(name, arm_line, DVec3::ZERO)
    }

    fn start_in_wind(name: &str, arm_line: &str, wind: DVec3) -> Self {
        Self::start_with(name, arm_line, wind, Level::Off)
    }

    fn start_with(name: &str, arm_line: &str, wind: DVec3, damage: Level) -> Self {
        Self::start_in(name, arm_line, wind, damage, World::flat(0.0), None)
    }

    fn start_in(
        name: &str,
        arm_line: &str,
        wind: DVec3,
        damage: Level,
        world: World,
        game: Option<GameSetup>,
    ) -> Self {
        Self::start_of("5inch-6s", name, arm_line, wind, damage, world, game)
    }

    /// Comme dans le jeu : Betaflight isolé, 5761 rendu à cet ordinateur.
    fn start_hidden(name: &str) -> Self {
        Self::start_plugged(name, false)
    }

    fn start_plugged(name: &str, bench: bool) -> Self {
        let start = Start {
            configurator: true,
            bench,
            ..Start::default()
        };
        let own = Network::own().unwrap();
        let (world, calm) = (World::flat(0.0), DVec3::ZERO);
        Self::start_on(
            own,
            "5inch-6s",
            name,
            ARM_LINE,
            calm,
            Level::Off,
            world,
            start,
        )
    }

    /// Avec un autre drone livré que le 5 pouces.
    fn start_of(
        drone: &str,
        name: &str,
        arm_line: &str,
        wind: DVec3,
        damage: Level,
        world: World,
        game: Option<GameSetup>,
    ) -> Self {
        let start = Start {
            game,
            ..Start::default()
        };
        Self::start_on(
            Network::Shared,
            drone,
            name,
            arm_line,
            wind,
            damage,
            world,
            start,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_on(
        network: Network,
        drone: &str,
        name: &str,
        arm_line: &str,
        wind: DVec3,
        damage: Level,
        world: World,
        start: Start,
    ) -> Self {
        let folder = format!("extensions/etherfpv.base/data/drones/{drone}");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let workdir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&workdir);
        std::fs::create_dir_all(&workdir).unwrap();
        let settings = std::fs::read_to_string(root.join(&folder).join("betaflight.txt"));
        let settings = settings.unwrap();
        assert!(settings.contains(ARM_LINE));
        let drone = std::fs::read_to_string(root.join(&folder).join("physics.toml")).unwrap();
        let rc = Arc::new(Mutex::new(Some(sticks(4, 1000, 1000))));
        let source = rc.clone();
        let session = Session::start_on(
            network,
            SessionConfig {
                sim: SimConfig {
                    params: DroneParams::from_toml(&drone).unwrap(),
                    world,
                    env: Environment::default(),
                    wind,
                    start: Pose {
                        ground: DVec3::ZERO,
                        yaw: 0.3,
                    },
                    seed: 1,
                    damage,
                },
                world_id: [0; 32],
                gates: Vec::new(),
                betaflight: SitlPaths {
                    elf: root.join("external/betaflight/obj/main/betaflight_SITL.elf"),
                    settings: settings.replace(ARM_LINE, arm_line),
                    workdir: workdir.join("sitl"),
                },
            },
            start,
            None,
            Box::new(move |_: &RcView| *source.lock().unwrap()),
        );
        Self {
            session: session.unwrap(),
            rc,
            workdir,
            seen: Vec::new(),
        }
    }

    fn set(&self, channels: Option<[u16; 16]>) {
        *self.rc.lock().unwrap() = channels;
    }

    fn wait(&mut self, seconds: f64, done: impl Fn(&Snapshot, &[EventKind]) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            let new = self.session.poll_events();
            self.seen.extend(new.into_iter().map(|e| e.kind));
            if done(self.session.snapshot(), &self.seen) {
                return true;
            }
            sleep(Duration::from_millis(2));
        }
        false
    }

    fn take_off(&mut self) {
        assert!(
            self.wait(20.0, |s, _| s.fc.seq > 0 && s.fc.blocks.is_empty()),
            "{:?}",
            self.seen
        );
        self.set(Some(sticks(4, 2000, 1000)));
        assert!(self.wait(3.0, |s, _| s.fc.armed));
        self.set(Some(sticks(4, 2000, 1450)));
        assert!(self.wait(3.0, |s, _| s.poses[7].position.z > 0.5));
    }

    /// Comme Betaflight Configurator : commandes, sauvegarde, puis redémarrage.
    fn save(&mut self, lines: &[&str]) {
        let mut msp = MspClient::connect(CONFIGURATOR_PORT, Duration::from_secs(1)).unwrap();
        for line in lines {
            msp.cli(line).unwrap();
        }
        // `freeze_at_launch` ne lira que le journal du lancement suivant.
        std::fs::remove_file(self.workdir.join("sitl/betaflight.log")).unwrap();
        msp.save().unwrap();
        let _ = msp.reboot();
        self.seen.clear();
        let saved = |_: &Snapshot, seen: &[EventKind]| {
            seen.iter()
                .any(|e| matches!(e, EventKind::FlightControllerSaved(_)))
        };
        assert!(self.wait(5.0, saved), "{:?}", self.seen);
        self.seen.clear();
    }

    /// Le lancement interroge Betaflight sur ses deux ports, puis attend une seconde.
    fn freeze_at_launch(&mut self) {
        let log = self.workdir.join("sitl/betaflight.log");
        let asked = |_: &Snapshot, _: &[EventKind]| {
            std::fs::read_to_string(&log).is_ok_and(|t| t.contains("[CLS]UART1"))
        };
        assert!(self.wait(20.0, asked));
        self.signal("-STOP");
    }

    fn signal(&self, signal: &str) {
        let pid = std::fs::read_to_string(self.workdir.join("sitl/betaflight.pid")).unwrap();
        let pid = pid.split(' ').next().unwrap();
        assert!(
            Command::new("kill")
                .args([signal, pid])
                .status()
                .unwrap()
                .success()
        );
    }
}

fn phase(p: Phase) -> impl Fn(&Snapshot, &[EventKind]) -> bool {
    move |_, seen| seen.contains(&EventKind::Phase(p))
}

/// Le jeu ne saurait pas désarmer : la réapparition laisserait un drone armé.
#[test]
#[ignore = "vrai Betaflight"]
fn arming_elsewhere_than_aux1_high_never_flies() {
    let mut flights = Vec::new();
    for (name, line, channel, on) in [
        ("aux3", "aux 0 0 2 1700 2100 0 0", 6, 2000),
        ("aux1-bas", "aux 0 0 0 900 1300 0 0", 4, 1000),
    ] {
        let off = 3000 - on;
        let mut f = Flight::start(name, line);
        f.set(Some(sticks(channel, off, 1000)));
        let told = f.wait(20.0, |_, seen| {
            seen.iter()
                .any(|e| matches!(e, EventKind::Settings(p) if p[0].name == "voie d'armement"))
        });
        assert!(told, "{name} : {:?}", f.seen);
        f.wait(1.5, |_, _| false);
        f.set(Some(sticks(channel, on, 1000)));
        assert!(!f.wait(1.5, |s, _| s.fc.armed), "{name} : armé");
        flights.push(f.seen);
    }
}

#[test]
#[ignore = "vrai Betaflight"]
fn pause_freeze_and_respawn_are_reported() {
    let mut f = Flight::start("phases", ARM_LINE);
    f.take_off();
    f.seen.clear();
    f.session.set_paused(true);
    assert!(f.wait(0.2, phase(Phase::Paused)));
    f.wait(0.1, |_, _| false);
    let seq = f.session.snapshot().fc.seq;
    f.wait(1.0, |_, _| false);
    assert_eq!(
        f.session.snapshot().fc.seq,
        seq,
        "questions pendant la pause"
    );
    f.session.set_paused(false);
    assert!(f.wait(0.2, phase(Phase::Flying)));

    // Réapparition demandée pendant un gel : aussi rapide qu'une autre.
    f.signal("-STOP");
    assert!(f.wait(1.0, phase(Phase::Frozen)));
    f.session.reset();
    assert!(f.wait(0.2, phase(Phase::Respawning)));
    f.seen.clear();
    f.signal("-CONT");
    f.set(Some(sticks(4, 2000, 1450)));
    assert!(f.wait(1.0, phase(Phase::Flying)), "{:?}", f.seen);
    // Interrupteur resté levé : le drone ne repart pas.
    f.wait(0.5, |_, _| false);
    let s = *f.session.snapshot();
    assert!(!s.fc.armed && s.poses[7].position.z < 0.1);
}

fn relaunches(seen: &[EventKind]) -> usize {
    let told =
        |e: &&EventKind| matches!(e, EventKind::FlightControllerSilent(t) if t.contains("relance"));
    seen.iter().filter(told).count()
}

/// Figé avant le départ, Betaflight est relancé et le vol se fait ; figé en vol, jamais.
#[test]
#[ignore = "vrai Betaflight"]
fn a_betaflight_silent_before_the_start_is_relaunched_never_in_flight() {
    let mut f = Flight::start("muet", ARM_LINE);
    assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    f.seen.clear();
    f.signal("-STOP");
    let frozen = Instant::now();
    assert!(f.wait(5.0, |_, seen| relaunches(seen) == 1), "{:?}", f.seen);
    assert!(frozen.elapsed() > Duration::from_millis(2_900));
    assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    f.take_off();
    f.signal("-STOP");
    f.wait(5.0, |_, _| false);
    assert_eq!(f.session.snapshot().phase, Phase::Frozen);
    f.signal("-CONT");
    assert!(f.wait(1.0, |s, _| s.phase == Phase::Flying));
    assert_eq!(relaunches(&f.seen), 1, "{:?}", f.seen);
}

/// Lent mais sain : arrêté pendant les deux premières secondes du vol, il n'est pas relancé.
#[test]
#[ignore = "vrai Betaflight"]
fn a_slow_start_is_not_a_failure() {
    let mut f = Flight::start("lent", ARM_LINE);
    f.freeze_at_launch();
    assert!(f.wait(5.0, |s, _| s.poses[7].step >= 2_000), "{:?}", f.seen);
    assert_eq!(f.session.snapshot().phase, Phase::Starting);
    f.signal("-CONT");
    assert!(f.wait(1.0, phase(Phase::Flying)), "{:?}", f.seen);
    f.take_off();
    assert_eq!(relaunches(&f.seen), 0, "{:?}", f.seen);
}

/// Option 3D cochée : la raison est dite, sans relance inutile.
#[test]
#[ignore = "vrai Betaflight"]
fn the_3d_option_is_named_instead_of_a_silence() {
    let mut f = Flight::start("trois-d", &format!("feature 3D\n{ARM_LINE}"));
    let told = |seen: &[EventKind]| {
        seen.iter()
            .any(|e| matches!(e, EventKind::Settings(p) if p[0].name == "option 3D"))
    };
    assert!(f.wait(20.0, |_, seen| told(seen)), "{:?}", f.seen);
    f.wait(4.0, |_, _| false);
    assert_eq!(relaunches(&f.seen), 0, "{:?}", f.seen);
}

/// Avec ce protocole, aucun ordre n'arrive : le vol reste « au départ », même après une relance.
#[test]
#[ignore = "vrai Betaflight"]
fn a_setting_that_mutes_betaflight_is_told_after_each_save() {
    let line = "set motor_pwm_protocol = DSHOT600";
    let mut f = Flight::start("protocole", &format!("{line}\n{ARM_LINE}"));
    let told = |_: &Snapshot, seen: &[EventKind]| {
        seen.iter()
            .any(|e| matches!(e, EventKind::Settings(p) if p[0].name == "motor_pwm_protocol"))
    };
    assert!(f.wait(20.0, told), "{:?}", f.seen);
    // Sauvegardé sans le corriger : redit.
    f.save(&[]);
    assert!(f.wait(20.0, told), "{:?}", f.seen);
    f.wait(4.0, |_, _| false);
    assert_eq!(relaunches(&f.seen), 0, "{:?}", f.seen);
    // Corrigé, mais Betaflight repart muet : l'ancien refus ne l'explique plus.
    f.save(&["set motor_pwm_protocol = PWM"]);
    f.freeze_at_launch();
    assert!(f.wait(5.0, |_, seen| relaunches(seen) == 1), "{:?}", f.seen);
    f.take_off();
}

/// Après un vol, une sauvegarde relance Betaflight : muet, il est surveillé comme au départ.
#[test]
#[ignore = "vrai Betaflight"]
fn a_silence_after_landing_and_saving_is_relaunched() {
    let mut f = Flight::start("muet-sauve", ARM_LINE);
    f.take_off();
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(3.0, |s, _| !s.fc.armed));
    f.save(&[]);
    f.freeze_at_launch();
    assert!(f.wait(5.0, |_, seen| relaunches(seen) == 1), "{:?}", f.seen);
    f.take_off();
}

#[test]
#[ignore = "vrai Betaflight"]
fn a_betaflight_always_silent_ends_the_flight_with_advice() {
    let mut f = Flight::start("toujours-muet", ARM_LINE);
    for n in 0..=2 {
        assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
        assert_eq!(relaunches(&f.seen), n);
        f.seen.retain(|e| *e != EventKind::Phase(Phase::Flying));
        f.signal("-STOP");
        assert!(f.wait(5.0, phase(Phase::Frozen)), "{:?}", f.seen);
        f.seen.retain(|e| *e != EventKind::Phase(Phase::Frozen));
    }
    let ended = |seen: &[EventKind]| {
        let last = seen.last();
        matches!(last, Some(EventKind::Failed(t)) if t.contains("Quitte le vol"))
    };
    assert!(f.wait(8.0, |_, seen| ended(seen)), "{:?}", f.seen);
    assert_eq!(relaunches(&f.seen), 2);
}

fn ask(what: &str) -> Option<String> {
    let mut msp = MspClient::connect(CONFIGURATOR_PORT, Duration::from_secs(1)).ok()?;
    msp.setting(what).ok()
}

/// Régler dans Configurator, enregistrer : Betaflight redémarre, et Configurator revient sans que
/// le joueur touche au jeu. Entre-temps, il insiste.
#[test]
#[ignore = "vrai Betaflight"]
fn configurator_saves_and_comes_back_through_the_relay() {
    let mut f = Flight::start_hidden("relais-sauve");
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    assert_eq!(exposed_ports().unwrap(), [CONFIGURATOR_PORT]);
    assert!(MspClient::connect(GAME_PORT, Duration::from_secs(1)).is_err());
    for expo in ["33", "44"] {
        f.save(&[&format!("set roll_expo = {expo}")]);
        let end = Instant::now() + Duration::from_secs(20);
        let kept = loop {
            // Chaque essai raté laisse un client parti dans la file.
            match ask("roll_expo") {
                None if Instant::now() < end => {}
                kept => break kept,
            }
        };
        assert_eq!(kept.as_deref(), Some(expo));
    }
    // Relancé à la demande du joueur, client branché : coupé, puis de nouveau servi.
    let mut msp = MspClient::connect(CONFIGURATOR_PORT, Duration::from_secs(1)).unwrap();
    assert_eq!(msp.setting("roll_expo").unwrap(), "44");
    // Vide les nouvelles de la relance d'avant.
    f.wait(0.1, |_, _| false);
    f.seen.clear();
    assert!(f.session.relaunch());
    assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    assert!(msp.setting("roll_expo").is_err(), "liaison d'avant");
    assert_eq!(msp.setting("roll_expo").unwrap(), "44");
    f.take_off();
    drop(f);
    assert!(exposed_ports().unwrap().is_empty());
}

/// Défauts de page des enfants déjà finis : chaque copie du jeu par `fork` en ajoute.
fn children() -> i64 {
    // SAFETY: une structure vide est valide, et vit pendant l'appel.
    unsafe {
        let mut used: libc::rusage = std::mem::zeroed();
        assert_eq!(libc::getrusage(libc::RUSAGE_CHILDREN, &mut used), 0);
        used.ru_minflt
    }
}

/// Un client en boucle, plus de fois que la réserve n'a de prises : copier le jeu en plein vol
/// l'arrêterait plusieurs dizaines de ms. Le jeu parle toujours à Betaflight.
#[test]
#[ignore = "vrai Betaflight"]
fn a_client_in_a_loop_never_copies_the_game() {
    let mut f = Flight::start_hidden("relais-boucle");
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    let before = children();
    for n in 0..80 {
        let mut client = web(&[b"$M<\0\x01\x01"]);
        let mut answer = [0; 3];
        client.read_exact(&mut answer).unwrap();
        assert_eq!(&answer, b"$M>", "client {n}");
    }
    assert_eq!(children(), before, "le jeu s'est copié pendant le vol");
    let seen = f.session.snapshot().fc.seq;
    assert!(f.wait(2.0, |s, _| s.fc.seq > seen + 5), "jeu muet");
}

/// Client du relais qui envoie ces paquets, un par un.
fn web(packets: &[&[u8]]) -> TcpStream {
    let mut client = TcpStream::connect(("127.0.0.1", CONFIGURATOR_PORT)).unwrap();
    client.set_nodelay(true).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    for packet in packets {
        // Coupé dès le premier paquet, le client peut ne plus pouvoir écrire.
        let _ = client.write_all(packet);
        std::thread::sleep(Duration::from_millis(60));
    }
    client
}

/// Une page web peut faire envoyer une demande HTTP à 127.0.0.1, avec du MSP dans son corps.
#[test]
#[ignore = "vrai Betaflight"]
fn a_web_page_never_reaches_betaflight() {
    let mut f = Flight::start_hidden("relais-page");
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    // MSP_SET_NAME, puis la ligne de commande sans invite ouverte par l'octet 2.
    let rename = b"\r\n\r\n$M<\x03\x0bWEBX";
    let line = b"\r\n\r\n\x02set craft_name = WEB\n\x03";
    let post = b"POST / HTTP/1.1\r\nHost: 127.0.0.1:5761";
    let cases: [&[&[u8]]; 6] = [
        &[post, rename],
        &[post, line],
        &[b"P", b"OST / HTTP/1.1", rename],
        // Méthodes choisies par une page qui a détourné son propre nom de domaine.
        &[b"$", b"M / HTTP/1.1", rename],
        &[b"$M / HTTP/1.1", rename],
        &[b"# / HTTP/1.1", b"\r\nset craft_name = WEB\r\n"],
    ];
    for (n, packets) in cases.into_iter().enumerate() {
        let mut client = web(packets);
        let mut answer = [0; 64];
        // Fermé, ou coupé net : jamais une réponse, ni une attente.
        let read = client.read(&mut answer);
        let shut = match &read {
            Ok(read) => *read == 0,
            Err(e) => e.kind() == ErrorKind::ConnectionReset,
        };
        assert!(shut, "cas {n} : {read:?}");
        drop(client);
        assert_eq!(ask("craft_name").as_deref(), Some("-"), "cas {n}");
    }
    // Le vrai début de Configurator, octet par octet.
    let mut client = web(&[b"$", b"M", b"<\0\x01\x01"]);
    let mut answer = [0; 3];
    client.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"$M>");
}

/// Demande d'un navigateur, écrite depuis cette page.
fn from_page(origin: &str) -> Vec<u8> {
    format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:5761\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Origin: {origin}\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: binary\r\n\r\n"
    )
    .into_bytes()
}

/// Le site officiel parle à Betaflight ; une autre page, même par WebSocket, jamais.
#[test]
#[ignore = "vrai Betaflight"]
fn only_the_official_site_reaches_betaflight() {
    let mut f = Flight::start_hidden("relais-site");
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    // `$M<`, version de l'API demandée, masque nul.
    let version = b"\x82\x86\0\0\0\0$M<\0\x01\x01";
    let mut other = web(&[&from_page("https://exemple.com"), version]);
    let mut answer = [0; 64];
    let read = other.read(&mut answer);
    assert!(!matches!(read, Ok(1..)), "{read:?}");
    // Un client muet ne garde pas la place.
    let _silent = web(&[]);
    let mut site = web(&[&from_page("https://app.betaflight.com"), version]);
    let mut seen = vec![];
    let end = Instant::now() + Duration::from_secs(5);
    while !seen.windows(3).any(|w| w == b"$M>") && Instant::now() < end {
        let n = site.read(&mut answer).unwrap();
        assert!(n > 0, "coupé : {seen:?}");
        seen.extend(&answer[..n]);
    }
    assert!(seen.starts_with(b"HTTP/1.1 101 "), "{seen:?}");
    // Fermé par le site : la place est rendue au logiciel de bureau.
    site.write_all(b"\x88\x80\0\0\0\0").unwrap();
    drop(site);
    assert_eq!(ask("craft_name").as_deref(), Some("-"));
}

/// 5761 pris par un autre programme : dit une fois, et le vol a lieu.
#[test]
#[ignore = "vrai Betaflight"]
fn a_busy_configurator_port_never_stops_the_flight() {
    let _other = std::net::TcpListener::bind(("0.0.0.0", CONFIGURATOR_PORT)).unwrap();
    let mut f = Flight::start_hidden("relais-pris");
    f.take_off();
    let shut = |e: &&EventKind| matches!(e, EventKind::ConfiguratorShut(t) if t.contains("5761"));
    assert_eq!(f.seen.iter().filter(shut).count(), 1, "{:?}", f.seen);
}

/// Une leçon sans fin : 100 m de haut à atteindre.
fn endless_lesson() -> GameSetup {
    let text = r#"
schema = 1
id = "essai"
kind = "lesson"
ranked = false
text = { fr = "a", en = "b" }
[setup]
world = "etherfpv.base/terre"
map = "terrain"
drone = "drone"
weather = "calme"
flight_mode = "any"
time_limit_s = 60.0
[repeat]
needed = 1
last = 1
[[step]]
text = { fr = "a", en = "b" }
success = [{ measure = "height_m", min = 100.0 }]
"#;
    let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap();
    let start = drone_course::Start {
        position_m: [0.0; 3],
        azimuth_deg: 0.0,
    };
    let course = drone_course::Course {
        schema: 1,
        start,
        gates: vec![],
        passes: vec![],
        finish: 0,
        default_laps: 1,
    };
    GameSetup::new(Play::Lesson(Arc::new(lesson)), Arc::new(course), None)
}

/// Betaflight planté en plein essai, le joueur revient au départ avant de le relancer : la cause
/// reste Betaflight, même si la boucle a vu le plantage avant que le vol se fige.
#[test]
#[ignore = "vrai Betaflight"]
fn respawning_after_a_crash_does_not_blame_the_pupil() {
    let (flat, game) = (World::flat(0.0), Some(endless_lesson()));
    let mut f = Flight::start_in("panne", ARM_LINE, DVec3::ZERO, Level::Off, flat, game);
    let crashed = |_: &Snapshot, seen: &[EventKind]| {
        seen.iter()
            .any(|e| matches!(e, EventKind::FlightControllerCrashed(_)))
    };
    // La boucle regarde tous les 100 pas, et le vol se fige après 20 pas sans réponse : tuer
    // Betaflight juste avant un contrôle. L'horloge du système peut faire manquer cet instant.
    for _ in 0..8 {
        f.take_off();
        f.seen.clear();
        assert!(f.wait(1.0, |s, _| (85..90).contains(&(s.poses[7].step % 100))));
        f.signal("-KILL");
        assert!(f.wait(1.0, crashed), "{:?}", f.seen);
        let frozen = f.seen.contains(&EventKind::Phase(Phase::Frozen));
        f.session.reset();
        let ended = |_: &Snapshot, seen: &[EventKind]| {
            seen.iter().any(|e| {
                matches!(
                    e,
                    EventKind::Game(GameEvent::Lesson(LessonEvent::TryEnd { .. }))
                )
            })
        };
        assert!(f.wait(1.0, ended), "{:?}", f.seen);
        let ends = f.seen.iter().filter_map(|e| match e {
            EventKind::Game(GameEvent::Lesson(LessonEvent::TryEnd { outcome, .. })) => {
                Some(*outcome)
            }
            _ => None,
        });
        assert_eq!(
            ends.collect::<Vec<_>>(),
            [Outcome::Betaflight],
            "figé : {frozen}"
        );
        if !frozen {
            return;
        }
        f.set(Some(sticks(4, 1000, 1000)));
        assert!(f.session.relaunch());
        f.wait(1.0, |_, _| false);
    }
    panic!("jamais planté avant le gel");
}

#[test]
#[ignore = "vrai Betaflight"]
fn respawning_without_radio_disarms_at_once() {
    let mut f = Flight::start("sans-radio", ARM_LINE);
    f.take_off();
    f.set(None);
    f.session.reset();
    f.seen.clear();
    assert!(f.wait(3.0, phase(Phase::Flying)));
    assert!(f.wait(0.15, |s, _| !s.fc.armed));
}

/// Vent illisible : la cause est dite, sans accuser Betaflight, et le vol reprend ensuite.
#[test]
#[ignore = "vrai Betaflight"]
fn an_impossible_state_is_told_and_leaves_the_flight_usable() {
    let mut f = Flight::start_in_wind("impossible", ARM_LINE, DVec3::NAN);
    let told =
        |_: &Snapshot, seen: &[EventKind]| seen.contains(&EventKind::Unstable(Phase::Respawning));
    assert!(f.wait(20.0, told), "{:?}", f.seen);
    f.wait(2.0, |_, _| false);
    let count = |e: &&EventKind| matches!(e, EventKind::Unstable(_));
    assert!(f.seen.iter().filter(count).count() < 20, "{:?}", f.seen);
    assert!(!f.seen.contains(&EventKind::Phase(Phase::Frozen)));
    assert!(f.session.snapshot().poses[7].position.is_finite());
    f.session
        .set_environment(Environment::default(), DVec3::ZERO);
    f.take_off();
}

/// Une mesure par pas de 1 ms.
#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    position: DVec3,
    /// Rotation du châssis, dans le corps, rad/s.
    rate: DVec3,
    /// Angle entre l'axe du drone et la verticale.
    tilt: f64,
    /// Régimes des rotors, rad/s.
    omega: [f64; 4],
    armed: bool,
}

impl Flight {
    /// Monte en mode Angle, puis tient l'altitude en réglant les gaz, comme un pilote. Rend les
    /// gaz du stationnaire, en µs.
    fn climb_and_hover(&mut self, height: f64) -> u16 {
        self.take_off();
        let (mut trim, mut gas) = (0.0f64, 1450);
        let (mut steady, mut last) = (0, 0);
        let end = Instant::now() + Duration::from_secs(25);
        while steady < 1_500 {
            assert!(Instant::now() < end, "stationnaire jamais tenu");
            let p = self.session.snapshot().poses[7];
            if p.step != last {
                last = p.step;
                let climb = 1.5 * (height - p.position.z) - p.velocity.z;
                trim = (trim + 0.06 * climb).clamp(-150.0, 150.0);
                gas = (1270.0 + trim + 120.0 * climb).clamp(1050.0, 1700.0) as u16;
                self.set(Some(sticks(4, 2000, gas)));
                let calm = (height - p.position.z).abs() < 0.3 && p.velocity.length() < 0.15;
                steady = if calm { steady + 1 } else { 0 };
            }
            sleep(Duration::from_micros(500));
        }
        gas
    }

    fn record(&mut self, seconds: f64) -> Vec<Sample> {
        let mut all: Vec<Sample> = Vec::new();
        let (mut last, mut start) = (0, None);
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            let now = *self.session.snapshot();
            let (poses, armed) = (now.poses, now.fc.armed);
            let seen = last;
            for pair in poses.windows(2).filter(|p| p[1].step > seen) {
                let dt = (pair[1].step - pair[0].step) as f64 * 1e-3;
                let turn = pair[0].attitude.inverse() * pair[1].attitude;
                let first = *start.get_or_insert(pair[1].step);
                all.push(Sample {
                    t: (pair[1].step - first) as f64 * 1e-3,
                    position: pair[1].position,
                    rate: turn.to_scaled_axis() / dt,
                    tilt: (pair[1].attitude * DVec3::Z).angle_between(DVec3::Z),
                    omega: pair[1].omega,
                    armed,
                });
                last = pair[1].step;
            }
            sleep(Duration::from_millis(1));
        }
        all
    }
}

fn mean(samples: &[Sample], from: f64, to: f64, of: impl Fn(&Sample) -> f64) -> f64 {
    let inside: Vec<f64> = samples
        .iter()
        .filter(|s| (from..to).contains(&s.t))
        .map(of)
        .collect();
    inside.iter().sum::<f64>() / inside.len().max(1) as f64
}

/// Armé, Betaflight ne commande jamais zéro : au sol comme gaz coupés en l'air, il garde son
/// ralenti. La roue libre à commande nulle ne touche donc que le drone désarmé, où l'hélice
/// met alors une demi-seconde à s'arrêter au lieu de 0,05 s.
#[test]
#[ignore = "vrai Betaflight"]
fn an_armed_betaflight_never_commands_zero() {
    for drone in ["5inch-6s", "whoop-65-1s", "reference-5inch-6s"] {
        idle_of(drone);
    }
}

fn idle_of(drone: &str) {
    let name = format!("ralenti-{drone}");
    let world = World::flat(0.0);
    let mut f = Flight::start_of(drone, &name, ARM_LINE, DVec3::ZERO, Level::Off, world, None);
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0 && s.fc.blocks.is_empty()));
    f.set(Some(sticks(4, 2000, 1000)));
    assert!(f.wait(3.0, |s, _| s.fc.armed));
    f.wait(0.3, |_, _| false);
    // Plus petite commande vue, armé : au sol, en montée, puis gaz coupés en l'air.
    let lowest = |f: &mut Flight, seconds: f64| {
        let (mut low, end) = (
            f64::INFINITY,
            Instant::now() + Duration::from_secs_f64(seconds),
        );
        while Instant::now() < end {
            let s = f.session.snapshot();
            assert!(s.fc.armed);
            low = s.motor_cmd.iter().fold(low, |a, b| a.min(*b));
            sleep(Duration::from_micros(500));
        }
        low
    };
    let ground = lowest(&mut f, 1.5);
    f.set(Some(sticks(4, 2000, 1600)));
    let climb = lowest(&mut f, 1.5);
    f.set(Some(sticks(4, 2000, 1000)));
    let cut = lowest(&mut f, 0.8);
    println!(
        "RALENTI {drone} armé : au sol {ground:.4}, en montée {climb:.4}, gaz coupés en l'air {cut:.4}"
    );
    assert!(ground > 0.02 && climb > 0.02 && cut > 0.02);
    // Désarmé en l'air : commande nulle, hélices en roue libre.
    let before = f.session.snapshot().poses[7].omega;
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(2.0, |s, _| s.motor_cmd == [0.0; 4]));
    let free = f.record(0.7);
    let at = |t: f64| free.iter().find(|s| s.t >= t).unwrap().omega[0];
    println!(
        "RALENTI {drone} désarmé : {:.0} rad/s, puis {:.0} à 0,05 s, {:.0} à 0,25 s, {:.0} à 0,6 s",
        before[0],
        at(0.05),
        at(0.25),
        at(0.6)
    );
    // Roue libre, pas un freinage : l'ancien frein arrêtait l'hélice du 5 pouces en 0,05 s. Une
    // petite hélice s'arrête d'elle-même bien plus vite : seule sa fin est contrôlée.
    assert!(at(0.6) < 0.1 * before[0]);
    if drone == "5inch-6s" {
        assert!(at(0.05) > 0.5 * before[0]);
    }
}

/// Stationnaire, puis une hélice entière part. Betaflight n'en sait rien : il garde ses trois
/// moteurs, et c'est ce qui fait tourner le drone. Rien d'autre que les forces.
fn lose_a_propeller(rotor: u8) {
    let name = format!("helice-perdue-{rotor}");
    let mut f = Flight::start_with(&name, ARM_LINE, DVec3::ZERO, Level::Realistic);
    let gas = f.climb_and_hover(25.0);
    let calm = f.record(0.5);
    let before = calm.last().unwrap().position.z;
    assert!(mean(&calm, 0.0, 1.0, |s| s.rate.length()) < 0.5);
    for blade in 0..3 {
        f.session.wear_blade(rotor, blade, 1.0);
    }
    let fall = f.record(2.5);
    // Courbe de la chute, pour la lire ou la tracer.
    let mut curve = String::from(
        "t,x,y,z,roulis_rad_s,tangage_rad_s,lacet_rad_s,inclinaison_deg,arme,\
         rotor0_rad_s,rotor1_rad_s,rotor2_rad_s,rotor3_rad_s\n",
    );
    for s in &fall {
        let (p, w, o) = (s.position, s.rate, s.omega);
        let (tilt, armed) = (s.tilt.to_degrees(), u8::from(s.armed));
        curve += &format!(
            "{:.3},{:.3},{:.3},{:.3},{:.2},{:.2},{:.2},{tilt:.1},{armed},{:.0},{:.0},{:.0},{:.0}\n",
            s.t, p.x, p.y, p.z, w.x, w.y, w.z, o[0], o[1], o[2], o[3]
        );
    }
    std::fs::write(f.workdir.join("chute.csv"), curve).unwrap();
    let params = DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap();
    let r = &params.rotors[usize::from(rotor)];
    // Poussée en moins à (x, y) : le drone bascule de ce côté, couple (−y, +x).
    let roll = mean(&fall, 0.01, 0.08, |s| s.rate.x) * -r.pos_m[1].signum();
    let pitch = mean(&fall, 0.01, 0.08, |s| s.rate.y) * r.pos_m[0].signum();
    // Betaflight met le moteur opposé au ralenti. Les deux autres tournent dans le même sens :
    // leur couple emporte le drone en lacet, du côté où tournait l'hélice perdue. Pour tenir le
    // cap, Betaflight les baisse aussi, et le drone tombe.
    let yaw = mean(&fall, 0.5, 2.0, |s| s.rate.z) * r.spin;
    let fastest = fall.iter().map(|s| s.rate.length()).fold(0.0, f64::max);
    let yaw_peak = fall.iter().map(|s| s.rate.z.abs()).fold(0.0, f64::max);
    let tilt = fall.iter().map(|s| s.tilt).fold(0.0, f64::max);
    let lowest = fall
        .iter()
        .map(|s| s.position.z)
        .fold(f64::INFINITY, f64::min);
    let down = fall.iter().map(|s| s.position.z).fold(f64::NAN, |_, z| z);
    println!(
        "DEGATS helice {rotor}, gaz {gas} µs : roulis {roll:.1} tangage {pitch:.1} rad/s vers l'hélice ; \
         lacet moyen {yaw:.1} rad/s, lacet max {yaw_peak:.1}, rotation max {fastest:.1} rad/s ; \
         inclinaison max {:.0}° ; de {before:.1} m à {down:.1} m en 2,5 s (plus bas {lowest:.1})",
        tilt.to_degrees()
    );
    assert!(roll > 0.5 && pitch > 0.5, "roulis {roll}, tangage {pitch}");
    // Lacet calculé depuis les régimes mesurés : chaque rotor rend au châssis le couple de son
    // hélice et ce qu'il faut pour changer son régime. Le moteur sans pales s'emballe : ce
    // terme dépend de l'inertie qui lui reste.
    let lost = usize::from(rotor);
    let blade = {
        let d = params.damage.as_ref().unwrap();
        d.blade_mass_kg * (0.5 * r.prop.diameter_m).powi(2) / 3.0
    };
    let at = 0.125;
    let mut expected = 0.0;
    for (k, rotor) in params.rotors.iter().enumerate() {
        let (kq, j) = if k == lost {
            (0.0, rotor.j_kg_m2 - 3.0 * blade)
        } else {
            (rotor.prop.kq, rotor.j_kg_m2)
        };
        let drag: f64 = fall
            .iter()
            .filter(|s| s.t < at)
            .map(|s| kq * s.omega[k] * s.omega[k] * 1e-3)
            .sum();
        let now = mean(&fall, at - 0.005, at + 0.005, |s| s.omega[k]);
        expected -= rotor.spin * (drag + j * (now - fall[0].omega[k]));
    }
    expected /= params.body.inertia_kg_m2[2][2];
    let measured = mean(&fall, at - 0.025, at + 0.025, |s| s.rate.z);
    println!(
        "DEGATS helice {rotor} : lacet à 0,125 s mesuré {measured:.2} rad/s, calculé {expected:.2}"
    );
    assert!(
        (measured - expected).abs() < 0.25 * expected.abs() + 0.3,
        "lacet {measured} rad/s, calculé {expected}"
    );
    assert!(yaw > 0.0, "lacet {yaw} rad/s");
    assert!(lowest < before - 8.0, "de {before} m à {lowest} m");
    // Au sol : le pilote désarme, le drone ne bouge plus et ne repart pas seul.
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(15.0, |s, _| s.still && s.poses[7].position.z < 1.0));
    // « Immobile » est un seuil de vitesse : le drone finit de se poser [Mesuré : 2,5 mm en
    // 1,5 s]. Ensuite, plus rien ne doit bouger, au bit près.
    f.wait(1.5, |_, _| false);
    let rest = f.session.snapshot().poses[7];
    f.wait(1.5, |_, _| false);
    let later = *f.session.snapshot();
    let moved = (later.poses[7].position - rest.position).length();
    println!(
        "DEGATS au sol : immobile {}, déplacement {moved:e} m en 1,5 s, régimes {:.1?} puis {:.1?}, \
         vitesse {:e} m/s, pales {:?}",
        later.still,
        rest.omega,
        later.poses[7].omega,
        later.poses[7].velocity.length(),
        later.blades
    );
    assert!(later.still && moved == 0.0, "déplacement {moved} m");
    assert_eq!(later.blades[usize::from(rotor)][..3], [1.0; 3]);
    // Réapparition : drone neuf.
    f.session.reset();
    f.seen.clear();
    assert!(f.wait(5.0, phase(Phase::Flying)));
    f.wait(0.1, |_, _| false);
    assert_eq!(f.session.snapshot().blades, [[0.0; 4]; 4]);
}

#[test]
#[ignore = "vrai Betaflight"]
fn losing_the_rear_right_propeller_makes_the_drone_fall_and_spin() {
    lose_a_propeller(0);
}

#[test]
#[ignore = "vrai Betaflight"]
fn losing_the_front_right_propeller_makes_the_drone_fall_and_spin() {
    lose_a_propeller(1);
}

#[test]
#[ignore = "vrai Betaflight"]
fn losing_the_rear_left_propeller_makes_the_drone_fall_and_spin() {
    lose_a_propeller(2);
}

#[test]
#[ignore = "vrai Betaflight"]
fn losing_the_front_left_propeller_makes_the_drone_fall_and_spin() {
    lose_a_propeller(3);
}

/// 8 % d'un bout de pale en moins : balourd de 5,5 N à 169 Hz. Le stationnaire doit tenir.
#[test]
#[ignore = "vrai Betaflight"]
fn a_chipped_blade_still_hovers() {
    let mut f = Flight::start_with("pale-ebrechee", ARM_LINE, DVec3::ZERO, Level::Realistic);
    f.climb_and_hover(10.0);
    let calm = f.record(1.0);
    f.session.wear_blade(1, 0, 0.08);
    let hurt = f.record(4.0);
    let drift = |s: &[Sample]| s.last().unwrap().position.z - s[0].position.z;
    let shake = |s: &[Sample]| mean(s, 0.0, 9.0, |s| s.rate.length());
    let tilt = hurt.iter().map(|s| s.tilt).fold(0.0, f64::max);
    println!(
        "DEGATS pale ebrechee 8 % : rotation moyenne {:.2} rad/s (avant {:.2}), inclinaison max \
         {:.1}°, dérive verticale {:.2} m en 4 s (avant {:.2} m en 1 s)",
        shake(&hurt),
        shake(&calm),
        tilt.to_degrees(),
        drift(&hurt),
        drift(&calm)
    );
    assert!(shake(&hurt) > 1.5 * shake(&calm), "aucune vibration");
    assert!(tilt < 0.26 && f.session.snapshot().fc.armed);
    // Pas plus de dérive qu'avant, au vent de la mesure près.
    assert!((drift(&hurt) / 4.0 - drift(&calm)).abs() < 1.0);
}

/// Réglage simplifié : la même hélice « perdue » garde 45 % de poussée, et le drone tient en
/// l'air. C'est pour cela qu'un choc ne le faisait jamais tomber.
#[test]
#[ignore = "vrai Betaflight"]
fn the_simplified_level_keeps_the_drone_level() {
    let mut f = Flight::start_with(
        "helice-simplifiee",
        ARM_LINE,
        DVec3::ZERO,
        Level::Simplified,
    );
    f.climb_and_hover(10.0);
    for blade in 0..3 {
        f.session.wear_blade(1, blade, 1.0);
    }
    let after = f.record(3.0);
    let tilt = after.iter().map(|s| s.tilt).fold(0.0, f64::max);
    let lowest = after
        .iter()
        .map(|s| s.position.z)
        .fold(f64::INFINITY, f64::min);
    println!(
        "DEGATS simplifie : inclinaison max {:.1}°, plus bas {lowest:.1} m",
        tilt.to_degrees()
    );
    // Le drone perd de la hauteur à gaz fixes, mais reste à plat et pilotable.
    assert!(tilt < 0.17 && f.session.snapshot().fc.armed);
}

/// Le pilote voit tomber le drone et met plein gaz : Betaflight n'a plus de marge pour tenir le
/// cap, les deux moteurs de même sens emportent le drone en lacet. Valeur publiée pour un drone
/// qui vole sur trois hélices : plus de 20 rad/s (voir le document de conception).
fn full_throttle_without(rotor: u8) {
    let name = format!("helice-plein-gaz-{rotor}");
    let mut f = Flight::start_with(&name, ARM_LINE, DVec3::ZERO, Level::Realistic);
    f.climb_and_hover(25.0);
    for blade in 0..3 {
        f.session.wear_blade(rotor, blade, 1.0);
    }
    f.set(Some(sticks(4, 2000, 2000)));
    // En l'air seulement : au sol, les rebonds donnent n'importe quelle rotation.
    let fall: Vec<Sample> = f
        .record(3.0)
        .into_iter()
        .take_while(|s| s.position.z > 1.0)
        .collect();
    let spin = DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
    .rotors[usize::from(rotor)]
    .spin;
    let end = fall.last().unwrap();
    let yaw = mean(&fall, 0.5, 9.0, |s| s.rate.z) * spin;
    let yaw_peak = fall.iter().map(|s| s.rate.z.abs()).fold(0.0, f64::max);
    let fastest = fall.iter().map(|s| s.rate.length()).fold(0.0, f64::max);
    let tilt = fall.iter().map(|s| s.tilt).fold(0.0, f64::max);
    println!(
        "DEGATS plein gaz sans helice {rotor} : lacet moyen {yaw:.1} rad/s, lacet max {yaw_peak:.1}, \
         rotation max {fastest:.1} rad/s, inclinaison max {:.0}°, de {:.1} m à {:.1} m en {:.2} s, armé {}",
        tilt.to_degrees(),
        fall[0].position.z,
        end.position.z,
        end.t,
        end.armed
    );
    // Le drone ne tient plus son assiette : il bascule au-delà de 60° et perd de la hauteur.
    assert!(tilt > 1.0 && end.position.z < fall[0].position.z - 5.0);
}

#[test]
#[ignore = "vrai Betaflight"]
fn full_throttle_without_the_rear_right_propeller_tumbles() {
    full_throttle_without(0);
}

#[test]
#[ignore = "vrai Betaflight"]
fn full_throttle_without_the_front_right_propeller_tumbles() {
    full_throttle_without(1);
}

#[test]
#[ignore = "vrai Betaflight"]
fn full_throttle_without_the_rear_left_propeller_tumbles() {
    full_throttle_without(2);
}

#[test]
#[ignore = "vrai Betaflight"]
fn full_throttle_without_the_front_left_propeller_tumbles() {
    full_throttle_without(3);
}

/// Sol, et mur à `distance` mètres devant le drone ; `angle` : 0 de face, 45° en biais.
fn wall_ahead(distance: f64, angle: f64) -> World {
    use dscol::{Instance, Material, Mesh, Scene};
    let ahead = DVec3::new(0.3f64.cos(), 0.3f64.sin(), 0.0);
    let normal = DQuat::from_rotation_z(angle.to_radians()) * -ahead;
    let (along, middle) = (DVec3::Z.cross(normal), ahead * distance);
    let corner = |side: f64, z: f64| (middle + along * side + DVec3::Z * z).as_vec3().to_array();
    let wall = Mesh {
        vertices: vec![
            corner(-30.0, -1.0),
            corner(30.0, -1.0),
            corner(30.0, 40.0),
            corner(-30.0, 40.0),
        ],
        triangles: vec![[0, 2, 1], [0, 3, 2]],
        triangle_materials: vec![0; 2],
    };
    let floor = Mesh {
        vertices: vec![
            [-300.0, -300.0, 0.0],
            [300.0, -300.0, 0.0],
            [300.0, 300.0, 0.0],
            [-300.0, 300.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        triangle_materials: vec![0; 2],
    };
    let place = |mesh: u32, object_id: u64| Instance {
        mesh,
        object_id,
        position: [0.0; 3],
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale: 1.0,
    };
    let scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![floor, wall],
        instances: vec![place(0, 1), place(1, 2)],
        ..Scene::default()
    };
    World::from_scene(&scene).unwrap()
}

/// Le pilote avance en mode Angle jusqu'à la vitesse voulue et la tient, à 5 m de haut, jusqu'au
/// mur. Au choc il lâche le manche et garde les gaz du stationnaire. Une ligne du tableau.
fn hit_a_wall(speed: f64, angle: f64) {
    let name = format!("mur-{speed}-{angle}");
    // De quoi prendre la vitesse à 4 m/s² environ, puis la tenir 2 s.
    let distance = 6.0 + speed * speed / 8.0 + 2.0 * speed;
    let world = wall_ahead(distance, angle);
    let mut f = Flight::start_in(&name, ARM_LINE, DVec3::ZERO, Level::Realistic, world, None);
    let hover = f.climb_and_hover(5.0);
    let ahead = DVec3::new(0.3f64.cos(), 0.3f64.sin(), 0.0);
    let normal = DQuat::from_rotation_z(angle.to_radians()) * -ahead;
    let (mut trim, mut lean, mut last, mut sign) = (0.0f64, 0.0f64, 0, 1.0);
    let mut before = f.session.snapshot().poses[7];
    let end = Instant::now() + Duration::from_secs(40);
    let hurt = |s: &Snapshot| s.blades.as_flattened().iter().any(|x| *x > 0.0);
    loop {
        assert!(Instant::now() < end, "mur jamais atteint");
        let now = *f.session.snapshot();
        let p = now.poses[7];
        // Juste avant que le disque d'une hélice avant touche le mur (14 cm de face, 17 cm en
        // biais), ou déjà un dégât.
        let gap = (ahead * distance - p.position).dot(-normal);
        if hurt(&now) || gap < 0.21 {
            break;
        }
        if p.step != last {
            last = p.step;
            before = p;
            let climb = 1.5 * (5.0 - p.position.z) - p.velocity.z;
            trim = (trim + 0.06 * climb).clamp(-150.0, 300.0);
            let gas = (f64::from(hover) + trim + 120.0 * climb).clamp(1050.0, 1900.0) as u16;
            // Manche de tangage : de quoi garder la vitesse, plus l'écart.
            let fast = p.velocity.dot(ahead);
            if fast < -0.5 {
                sign = -1.0;
            }
            let short = speed - fast;
            lean = (lean + 0.0004 * short).clamp(0.0, 0.9);
            let stick = (lean + 0.12 * short).clamp(-0.3, 0.95);
            let mut c = sticks(4, 2000, gas);
            c[1] = (1500.0 + sign * 500.0 * stick) as u16;
            f.set(Some(c));
        }
        sleep(Duration::from_micros(300));
    }
    f.set(Some(sticks(4, 2000, hover)));
    let after = f.record(3.0);
    f.wait(0.05, |_, _| false);
    // Pièces autres que les pales : moteurs et bras par rotor, puis châssis, éléments, sangle.
    let worst = |part: Part, rotor: usize| {
        let changes = f.seen.iter().filter_map(|e| match e {
            EventKind::Damage(c) if c.part == part && c.rotor == rotor => Some(c.after),
            _ => None,
        });
        (changes.fold(0.0, f64::max) * 100.0).round() / 100.0
    };
    let motors = [0, 1, 2, 3].map(|r| worst(Part::Motor, r));
    let arms = [0, 1, 2, 3].map(|r| worst(Part::Arm, r));
    let body = [Part::Frame, Part::Cells, Part::Strap].map(|part| worst(part, 0));
    let now = *f.session.snapshot();
    let lost = now.blades.map(|b| b.iter().filter(|x| **x >= 1.0).count());
    let missing: f64 = now.blades.as_flattened().iter().sum();
    let tilt = after.iter().map(|s| s.tilt).fold(0.0, f64::max);
    let end = after.last().unwrap();
    let arrival = before.velocity.dot(-normal);
    println!(
        "DEGATS mur {angle}° visé {speed} m/s : choc à {arrival:.1} m/s vers le mur ({:.1} m/s en tout), \
         incliné de {:.0}° ; pales perdues {lost:?}, manque total {missing:.2}, moteurs {motors:?}, bras {arms:?}, \
         châssis, éléments, sangle {body:?} ; ensuite inclinaison max {:.0}°, \
         hauteur {:.1} m après 1 s, {:.1} m après 3 s, au sol {} ; à la fin : incliné de {:.0}°, \
         à {:.2} m du mur, {:.1} m/s, armé {}",
        before.velocity.length(),
        (before.attitude * DVec3::Z)
            .angle_between(DVec3::Z)
            .to_degrees(),
        tilt.to_degrees(),
        mean(&after, 0.95, 1.05, |s| s.position.z),
        end.position.z,
        end.position.z < 0.5,
        end.tilt.to_degrees(),
        (ahead * distance - end.position).dot(-normal),
        now.poses[7].velocity.length(),
        end.armed
    );
    // L'essai a bien fait le choc demandé.
    assert!(
        (before.velocity.length() - speed).abs() < 0.15 * speed + 0.3,
        "choc à {} m/s",
        before.velocity.length()
    );
    // Rien n'est jamais réparé ni ajouté : pales arrière intactes de face, et à 2 m/s aucune
    // pale perdue.
    if speed <= 2.0 {
        assert_eq!(lost, [0; 4]);
    }
    if speed >= 5.0 {
        assert!(missing > 0.5, "manque {missing}");
    }
}

macro_rules! walls {
    ($($name:ident: $speed:expr, $angle:expr;)*) => {$(
        #[test]
        #[ignore = "vrai Betaflight"]
        fn $name() {
            hit_a_wall($speed, $angle);
        }
    )*};
}

walls! {
    a_wall_at_2_mps_head_on: 2.0, 0.0;
    a_wall_at_5_mps_head_on: 5.0, 0.0;
    a_wall_at_7_mps_head_on: 7.0, 0.0;
    a_wall_at_10_mps_head_on: 10.0, 0.0;
    a_wall_at_15_mps_head_on: 15.0, 0.0;
    a_wall_at_20_mps_head_on: 20.0, 0.0;
    a_wall_at_2_mps_at_45_degrees: 2.0, 45.0;
    a_wall_at_5_mps_at_45_degrees: 5.0, 45.0;
    a_wall_at_7_mps_at_45_degrees: 7.0, 45.0;
    a_wall_at_10_mps_at_45_degrees: 10.0, 45.0;
    a_wall_at_15_mps_at_45_degrees: 15.0, 45.0;
    a_wall_at_20_mps_at_45_degrees: 20.0, 45.0;
}

/// Sol penché autour de l'axe x, qui ne glisse pas.
fn slope(degrees: f64) -> World {
    use dscol::{Instance, Material, Mesh, Scene};
    let (sin, cos) = degrees.to_radians().sin_cos();
    let at = |x: f32, along: f64| [x, (along * cos) as f32, (along * sin) as f32];
    let floor = Mesh {
        vertices: vec![
            at(-40.0, -40.0),
            at(40.0, -40.0),
            at(40.0, 40.0),
            at(-40.0, 40.0),
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        triangle_materials: vec![0; 2],
    };
    let scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.0,
            friction: 1.0,
        }],
        meshes: vec![floor],
        instances: vec![Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Scene::default()
    };
    World::from_scene(&scene).unwrap()
}

fn reasons(s: &Snapshot) -> String {
    s.fc.blocks.reasons().collect::<Vec<_>>().join(", ")
}

fn tilt_of(s: &Snapshot) -> f64 {
    (s.poses[7].attitude * DVec3::Z)
        .angle_between(DVec3::Z)
        .to_degrees()
}

/// Betaflight refuse d'armer un drone trop penché (`small_angle`, 25° par défaut) : c'est lui
/// qui le dit, le jeu ne bloque rien.
#[test]
#[ignore = "vrai Betaflight"]
fn betaflight_refuses_to_arm_a_drone_lying_beyond_25_degrees() {
    for (degrees, arms) in [(20.0, true), (35.0, false)] {
        let name = format!("pente-{degrees}");
        let world = slope(degrees);
        let mut f = Flight::start_in(&name, ARM_LINE, DVec3::ZERO, Level::Off, world, None);
        assert!(f.wait(20.0, |s, _| s.fc.seq > 0));
        // Délai de mise sous tension de Betaflight, puis drone posé sur la pente.
        f.wait(7.0, |_, _| false);
        assert!(f.wait(10.0, |s, _| s.still));
        let lying = tilt_of(f.session.snapshot());
        f.set(Some(sticks(4, 2000, 1000)));
        f.wait(2.0, |s, _| s.fc.armed);
        let s = *f.session.snapshot();
        println!(
            "REPRISE pente {degrees}° : drone à {lying:.1}°, Betaflight l'estime à {:.1}°, armé {}, refus « {} »",
            s.fc.estimated_tilt.to_degrees(),
            s.fc.armed,
            reasons(&s)
        );
        assert!((lying - degrees).abs() < 3.0, "{lying}°");
        assert_eq!(s.fc.armed, arms);
        assert_eq!(
            s.fc.blocks.contains(drone_bf_link::ArmingBlocks::ANGLE),
            !arms
        );
    }
}

/// Stationnaire, puis une pièce casse. Après la chute : désarmer, réarmer, remettre les gaz.
fn break_in_hover(name: &str, part: Part, rotor: u8) {
    let mut f = Flight::start_with(name, ARM_LINE, DVec3::ZERO, Level::Realistic);
    let gas = f.climb_and_hover(25.0);
    let calm = f.record(0.5);
    let before = calm.last().unwrap().position.z;
    f.session.wear_part(part, rotor, 1.0);
    let fall = f.record(3.0);
    let k = usize::from(rotor);
    let ground = fall.iter().find(|s| s.position.z < 0.3).map(|s| s.t);
    // En l'air seulement : les rebonds au sol donnent des rotations sans rapport avec la panne.
    let air: Vec<Sample> = fall
        .iter()
        .filter(|s| ground.is_none_or(|t| s.t < t - 0.05))
        .copied()
        .collect();
    let kick = mean(&fall, 0.05, 0.15, |s| s.rate.z);
    let yaw = mean(&fall, 0.5, 2.0, |s| s.rate.z);
    let fastest = air.iter().map(|s| s.rate.length()).fold(0.0, f64::max);
    let tilt = air.iter().map(|s| s.tilt).fold(0.0, f64::max);
    let at = |t: f64| fall.iter().find(|s| s.t >= t).unwrap();
    let yaw_at = |t: f64| at(t).rate.z;
    println!(
        "REPRISE {name}, lacet : {:.2} rad/s à 5 ms, {:.2} à 20 ms, {:.2} à 50 ms, {:.2} à 0,1 s, \
         {:.2} à 0,3 s, {:.2} à 1 s",
        yaw_at(0.005),
        yaw_at(0.02),
        yaw_at(0.05),
        yaw_at(0.1),
        yaw_at(0.3),
        yaw_at(1.0)
    );
    let s = *f.session.snapshot();
    println!(
        "REPRISE {name}, gaz {gas} µs : lacet {kick:.2} rad/s à 0,1 s, {yaw:.1} en moyenne ; rotation max \
         {fastest:.1} rad/s, inclinaison max {:.0}° ; de {before:.1} m à {:.1} m en 1 s, {:.1} m en 2 s, \
         au sol à {ground:.2?} s ; régime du rotor {:.0} puis {:.0} rad/s ; Betaflight armé {}, commandes \
         {:.2?}, {:.1} V, {:.1} A",
        tilt.to_degrees(),
        at(1.0).position.z,
        at(2.0).position.z,
        fall[0].omega[k],
        at(0.5).omega[k],
        s.fc.armed,
        s.motor_cmd,
        s.battery_v,
        s.current_a
    );
    // Le pilote désarme, attend, puis réarme et remet les gaz du stationnaire.
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(20.0, |s, _| s.still && !s.fc.armed));
    let rest = *f.session.snapshot();
    f.set(Some(sticks(4, 2000, 1000)));
    f.wait(2.0, |s, _| s.fc.armed);
    let armed = *f.session.snapshot();
    f.set(Some(sticks(4, 2000, gas + 150)));
    let try_again = f.record(2.5);
    let top = try_again.iter().map(|s| s.position.z).fold(0.0, f64::max);
    let turned = try_again.iter().map(|s| s.tilt).fold(0.0, f64::max);
    let after = *f.session.snapshot();
    println!(
        "REPRISE {name}, au sol : penché de {:.0}°, à {:.1} m du départ ; réarmement {} (refus « {} ») ; \
         gaz remis : monte à {top:.2} m au plus, penche jusqu'à {:.0}°, armé ensuite {} (refus « {} »)",
        tilt_of(&rest),
        rest.poses[7].position.truncate().length(),
        armed.fc.armed,
        reasons(&armed),
        turned.to_degrees(),
        after.fc.armed,
        reasons(&after)
    );
    assert!(ground.is_some(), "le drone ne tombe pas");
    assert!(top < 1.0, "un drone cassé a redécollé : {top} m");
}

#[test]
#[ignore = "vrai Betaflight"]
fn a_broken_arm_makes_the_drone_fall_for_good() {
    break_in_hover("bras-rompu", Part::Arm, 3);
}

#[test]
#[ignore = "vrai Betaflight"]
fn a_seized_motor_makes_the_drone_fall_for_good() {
    break_in_hover("moteur-bloque", Part::Motor, 3);
}

#[test]
#[ignore = "vrai Betaflight"]
fn an_ejected_battery_makes_the_drone_fall_for_good() {
    break_in_hover("batterie-ejectee", Part::Strap, 0);
}

/// Retourné en vol en mode Acro, le drone tombe sur le dos. Resté armé, que fait-il ? Puis
/// désarmé : Betaflight accepte-t-il de réarmer ?
#[test]
#[ignore = "vrai Betaflight"]
fn a_drone_on_its_back_is_refused_by_betaflight() {
    let mut f = Flight::start_with("sur-le-dos", ARM_LINE, DVec3::ZERO, Level::Off);
    let gas = f.climb_and_hover(6.0);
    let acro = |roll: u16, throttle: u16| {
        let mut c = sticks(4, 2000, throttle);
        (c[0], c[5]) = (roll, 1000);
        Some(c)
    };
    f.set(acro(2000, gas));
    assert!(f.wait(2.0, |s, _| tilt_of(s) > 165.0));
    f.set(acro(1500, 1000));
    assert!(f.wait(6.0, |s, _| s.poses[7].position.z < 0.3));
    f.wait(2.0, |_, _| false);
    let landed = *f.session.snapshot();
    // Resté armé, des gaz : les hélices poussent le drone contre le sol.
    f.set(acro(1500, 1300));
    let pushed = f.record(3.0);
    let from = pushed[0].position;
    let far = pushed.iter().map(|s| (s.position - from).length());
    let far = far.fold(0.0, f64::max);
    let spin = pushed.iter().map(|s| s.rate.length()).fold(0.0, f64::max);
    let high = pushed.iter().map(|s| s.position.z).fold(0.0, f64::max);
    let end = *f.session.snapshot();
    println!(
        "REPRISE sur le dos, armé : posé à {:.0}°, commandes au ralenti {:.2?} ; gaz à 30 % pendant 3 s : \
         déplacé de {far:.2} m au plus, monté à {high:.2} m, rotation max {spin:.1} rad/s, régimes {:.0?}, \
         penché de {:.0}° ensuite",
        tilt_of(&landed),
        landed.motor_cmd,
        end.poses[7].omega,
        tilt_of(&end)
    );
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(20.0, |s, _| s.still && !s.fc.armed));
    let rest = tilt_of(f.session.snapshot());
    f.set(Some(sticks(4, 2000, 1000)));
    f.wait(2.0, |s, _| s.fc.armed);
    let s = *f.session.snapshot();
    println!(
        "REPRISE sur le dos, désarmé : penché de {rest:.0}°, réarmement {} (refus « {} »)",
        s.fc.armed,
        reasons(&s)
    );
    if rest > 25.0 {
        assert!(!s.fc.armed && s.fc.blocks.contains(drone_bf_link::ArmingBlocks::ANGLE));
    }
}

/// La reprise entière, sans relancer Betaflight : batterie éjectée à 3 m, le drone tombe. Le
/// pilote désarme, va le retourner, remet la batterie, réarme et redécolle.
#[test]
#[ignore = "vrai Betaflight"]
fn after_a_field_repair_the_same_betaflight_takes_off_again() {
    let mut f = Flight::start_with("reprise", ARM_LINE, DVec3::ZERO, Level::Realistic);
    let gas = f.climb_and_hover(3.0);
    f.session.wear_part(Part::Strap, 0, 1.0);
    assert!(f.wait(5.0, |s, _| s.poses[7].position.z < 0.3));
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(20.0, |s, _| s.still && !s.fc.armed));
    let fallen = *f.session.snapshot();
    // Sans réparation, rien ne repart : la batterie n'est plus là.
    f.set(Some(sticks(4, 2000, gas + 150)));
    let dead = f.record(1.5);
    let dead_top = dead.iter().map(|s| s.position.z).fold(0.0, f64::max);
    let dead_spin = dead.iter().map(|s| s.omega[0]).fold(0.0, f64::max);
    f.set(Some(sticks(4, 1000, 1000)));
    assert!(f.wait(20.0, |s, _| s.still && !s.maybe_armed));
    if tilt_of(f.session.snapshot()) > 25.0 {
        assert!(f.session.upright());
        // Le temps que Betaflight recale son estimation : jusque-là, toute réparation est refusée.
        assert!(f.wait(10.0, |s, _| s.still && !s.maybe_armed && tilt_of(s) < 5.0));
    }
    let turned = *f.session.snapshot();
    println!(
        "REPRISE entière, avant réparation : état {:?}, penché de {:.0}° puis {:.0}°, bras {:.2?}, \
         moteurs {:.2?}, châssis {:.2}, éléments {:.2}, sangle {:.2}, immobile {}, peut-être armé {}",
        fallen.verdict,
        tilt_of(&fallen),
        tilt_of(&turned),
        fallen.arms,
        fallen.motors,
        fallen.frame,
        fallen.cells,
        fallen.strap,
        turned.still,
        turned.maybe_armed
    );
    assert!(f.session.mend());
    // Interrupteur levé avant la fin du recalage de Betaflight : il devrait repasser en bas.
    assert!(f.wait(10.0, |s, _| s.verdict == Verdict::Fit
        && s.phase == Phase::Flying));
    let mended = *f.session.snapshot();
    f.set(Some(sticks(4, 2000, 1000)));
    f.wait(8.0, |s, _| s.fc.armed);
    let armed = *f.session.snapshot();
    f.set(Some(sticks(4, 2000, gas + 150)));
    let again = f.record(2.5);
    let top = again.iter().map(|s| s.position.z).fold(0.0, f64::max);
    let lean = again.iter().map(|s| s.tilt).fold(0.0, f64::max);
    println!(
        "REPRISE entière : tombé de 3 m, penché de {:.0}°, état {:?}, bras {:.2?}, moteurs {:.2?}, \
         châssis {:.2}, pales {:.2?} ; gaz sans réparer : {dead_top:.2} m, {dead_spin:.0} rad/s ; \
         retourné et réparé : état {:?}, penché de {:.0}°, {:.1} V ; réarmé {} (refus « {} ») ; \
         redécollage : {top:.1} m en 2,5 s, inclinaison max {:.0}°",
        tilt_of(&fallen),
        fallen.verdict,
        fallen.arms,
        fallen.motors,
        fallen.frame,
        fallen.blades,
        mended.verdict,
        tilt_of(&mended),
        mended.battery_v,
        armed.fc.armed,
        reasons(&armed),
        lean.to_degrees()
    );
    assert_eq!(fallen.verdict, Verdict::Field);
    assert!(dead_top < 0.5 && dead_spin < 50.0);
    assert!(armed.fc.armed, "{}", reasons(&armed));
    assert!(top > 1.0, "{top} m");
}

/// USB branché, batterie débranchée : Betaflight commande, rien ne tourne. Hors de l'établi, les mêmes
/// manches font décoller.
#[test]
#[ignore = "vrai Betaflight"]
fn on_the_bench_an_armed_drone_never_turns_a_motor() {
    let mut f = Flight::start_plugged("etabli", true);
    let ready = |s: &Snapshot, _: &[EventKind]| s.fc.seq > 0 && s.fc.blocks.is_empty();
    for round in 0..2 {
        assert!(f.wait(20.0, ready), "{round} : {:?}", f.seen);
        let before = f.session.snapshot().poses[7].position;
        f.set(Some(sticks(4, 2000, 1000)));
        assert!(f.wait(3.0, |s, _| s.fc.armed), "{round}");
        f.set(Some(sticks(4, 2000, 1800)));
        let turned = |s: &Snapshot, _: &[EventKind]| {
            s.motor_cmd != [0.0; 4] || s.poses[7].position.distance(before) > 0.01
        };
        assert!(!f.wait(1.5, turned), "{round} : {:?}", f.session.snapshot());
        let s = *f.session.snapshot();
        assert!(s.fc.armed && s.asked.iter().all(|m| *m > 0.3), "{s:?}");
        // Régler, enregistrer : l'établi reste un établi après la relance.
        f.set(Some(sticks(4, 1000, 1000)));
        assert!(f.wait(3.0, |s, _| !s.fc.armed));
        f.save(&[&format!("set roll_expo = {}", 30 + round)]);
        // Jusque-là, l'état lu date d'avant la relance.
        assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    }
    assert!(f.wait(20.0, ready), "{:?}", f.seen);
    assert_eq!(ask("roll_expo").as_deref(), Some("31"));
}

/// Tué pendant l'écriture : la version d'avant reprend, sans question.
#[test]
#[ignore = "vrai Betaflight"]
fn a_save_cut_short_gives_back_the_settings_before() {
    let mut f = Flight::start_plugged("etabli-coupure", true);
    let ready = |s: &Snapshot, _: &[EventKind]| s.fc.seq > 0;
    assert!(f.wait(20.0, ready), "{:?}", f.seen);
    f.save(&["set roll_expo = 33"]);
    assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    f.seen.clear();
    f.signal("-STOP");
    let file = f.workdir.join("sitl/eeprom.bin");
    let half = std::fs::read(&file).unwrap()[..9000].to_vec();
    std::fs::write(&file, half).unwrap();
    f.signal("-KILL");
    let crashed = |_: &Snapshot, seen: &[EventKind]| {
        matches!(seen.last(), Some(EventKind::FlightControllerCrashed(_)))
    };
    assert!(f.wait(5.0, crashed), "{:?}", f.seen);
    let restored = EventKind::FlightControllerSaved(Saved::Restored);
    assert!(f.seen.contains(&restored), "{:?}", f.seen);
    f.seen.clear();
    f.session.relaunch();
    assert!(f.wait(20.0, phase(Phase::Flying)), "{:?}", f.seen);
    assert_eq!(ask("roll_expo").as_deref(), Some("33"));
}

/// Certains onglets du logiciel enregistrent sans redémarrer. Redémarrer sans enregistrer ne garde
/// rien, et ne passe pas pour une sauvegarde.
#[test]
#[ignore = "vrai Betaflight"]
fn a_save_without_a_restart_is_kept() {
    let mut f = Flight::start_plugged("etabli-sans-relance", true);
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    let store = EepromStore::new(&f.workdir.join("sitl"));
    let count = || store.versions().unwrap().len();
    let told = |kept: Saved| {
        move |_: &Snapshot, seen: &[EventKind]| {
            seen.contains(&EventKind::FlightControllerSaved(kept))
        }
    };
    let any = |_: &Snapshot, seen: &[EventKind]| {
        seen.iter()
            .any(|e| matches!(e, EventKind::FlightControllerSaved(_)))
    };
    let open = || MspClient::connect(CONFIGURATOR_PORT, Duration::from_secs(1)).unwrap();
    let before = count();
    assert!(!f.wait(2.5, any), "rien d'enregistré : {:?}", f.seen);
    let mut app = open();
    app.cli("set roll_expo = 41").unwrap();
    app.save().unwrap();
    assert!(f.wait(5.0, told(Saved::Kept)), "{:?}", f.seen);
    assert_eq!(count(), before + 1);
    // Le même contenu, enregistré de nouveau : c'est aussi une sauvegarde, sans version de plus.
    f.seen.clear();
    app.save().unwrap();
    assert!(f.wait(5.0, told(Saved::Kept)), "{:?}", f.seen);
    assert_eq!(count(), before + 1);
    f.seen.clear();
    app.cli("set roll_expo = 42").unwrap();
    let _ = app.reboot();
    assert!(f.wait(5.0, any), "{:?}", f.seen);
    assert!(told(Saved::Unchanged)(f.session.snapshot(), &f.seen));
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    // Enregistré juste avant de débrancher.
    let mut app = open();
    assert_eq!(app.setting("roll_expo").unwrap(), "41");
    app.cli("set roll_expo = 43").unwrap();
    app.save().unwrap();
    drop(f);
    let versions = store.versions().unwrap();
    assert_eq!(versions.len(), before + 2);
    assert_eq!(versions[0].note.unwrap().1, VersionReason::Configurator);
}

/// Un seul logiciel à la fois : le second n'entre pas, et le premier garde sa place.
#[test]
#[ignore = "vrai Betaflight"]
fn a_second_app_never_enters() {
    let mut f = Flight::start_plugged("etabli-second", true);
    assert!(f.wait(20.0, |s, _| s.fc.seq > 0), "{:?}", f.seen);
    assert_eq!(f.session.snapshot().app, Some(false));
    let open = || MspClient::connect(CONFIGURATOR_PORT, Duration::from_secs(1));
    let mut first = open().unwrap();
    first.setting("roll_expo").unwrap();
    assert!(f.wait(1.0, |s, _| s.app == Some(true)));
    let second = open().and_then(|mut c| c.setting("roll_expo"));
    assert!(second.is_err(), "{second:?}");
    first.setting("roll_expo").unwrap();
    assert_eq!(f.session.snapshot().app, Some(true));
    drop(first);
    assert!(f.wait(2.0, |s, _| s.app == Some(false)));
    assert!(ask("roll_expo").is_some());
}
