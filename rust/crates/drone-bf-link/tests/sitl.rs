//! Essais avec le vrai Betaflight, chacun dans un réseau isolé : `scripts/verifier.sh complet`.
mod rig;
use drone_bf_link::*;
use rig::*;
use std::fs;
use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

const REQUIRED: Required = Required {
    yaw_motors_reversed: false,
};

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    let gap = (a - b).rem_euclid(360.0);
    gap.min(360.0 - gap) <= tolerance
}

/// Mesuré à 60 °/s : 1 à 2° d'erreur pour 82 ms d'arrêt, 4,5° pour 160 ms.
const FREEZE: Duration = Duration::from_millis(50);

/// Attitude estimée par Betaflight, donc sens du gyro, de l'accéléromètre et du compas.
#[test]
#[ignore = "vrai Betaflight"]
fn estimated_attitude_follows_the_body() {
    // Une machine figée pendant une rotation ne prouve rien, ni en bien ni en mal : on recommence.
    for _ in 0..3 {
        let (readings, late) = turned_body();
        for (wanted, a) in &readings {
            println!("attendu {wanted:?}, estimé {a:?}");
        }
        if late > FREEZE {
            println!("machine figée {late:?} : essai à refaire");
            continue;
        }
        for ([roll, pitch, heading], a) in readings {
            assert!(close(a.roll_deg, roll, 3.0), "{a:?}");
            assert!(close(a.pitch_deg, pitch, 3.0), "{a:?}");
            assert!(close(a.heading_deg, heading, 3.0), "{a:?}");
        }
        return;
    }
    panic!("non mesurable : machine figée trois fois de suite");
}

/// Attitudes voulues et estimées, puis le plus long arrêt de la machine.
fn turned_body() -> (Vec<([f64; 3], Attitude)>, Duration) {
    let mut rig = Rig::start(&paths("attitude"), 90.0);
    rig.run(6.0, [0.0; 3]);
    let mut readings = vec![];
    let mut read = |rig: &mut Rig, wanted: [f64; 3]| {
        // La seconde lecture, trois secondes plus tard : un accéléromètre ou un compas inversé
        // ferait dériver.
        readings.push((wanted, msp(GAME_PORT).attitude().unwrap()));
        rig.run(3.0, [0.0; 3]);
        readings.push((wanted, msp(GAME_PORT).attitude().unwrap()));
    };
    read(&mut rig, [0.0, 0.0, 90.0]);
    // Virage à droite de 110°.
    rig.run(1.0, [0.0, 0.0, -110.0]);
    read(&mut rig, [0.0, 0.0, 200.0]);
    // Côté droit vers le bas.
    rig.run(0.5, [60.0, 0.0, 0.0]);
    read(&mut rig, [30.0, 0.0, 200.0]);
    rig.run(0.5, [-60.0, 0.0, 0.0]);
    // Nez vers le bas.
    rig.run(0.5, [0.0, 60.0, 0.0]);
    read(&mut rig, [0.0, 30.0, 200.0]);
    (readings, rig.late)
}

/// Les moteurs s'opposent à une rotation subie et suivent les manches.
#[test]
#[ignore = "vrai Betaflight"]
fn motors_answer_on_the_right_side() {
    let mut rig = Rig::start(&paths("axes"), 0.0);
    rig.arm();
    rig.channels[2] = 1400;
    rig.run(0.5, [0.0; 3]);
    let [right, front, clockwise] = [[0, 1], [1, 3], [0, 3]];
    // Moyenne des moteurs choisis moins moyenne des autres.
    let bias = |m: [f32; 4], side: [usize; 2]| {
        let on: f32 = side.iter().map(|i| m[*i]).sum();
        on - m.iter().sum::<f32>() / 2.0
    };
    // Rotation en FLU et moteurs qui doivent accélérer (+1) ou ralentir (-1).
    // Un moteur horaire pousse le drone dans le sens antihoraire.
    let cases = [
        ("roulis à droite", [60.0, 0.0, 0.0], right, 1.0),
        ("nez vers le bas", [0.0, 60.0, 0.0], front, 1.0),
        ("lacet antihoraire", [0.0, 0.0, 60.0], clockwise, -1.0),
    ];
    for (name, gyro, side, sign) in cases {
        rig.run(0.05, gyro);
        let b = bias(rig.motors, side) * sign;
        println!("{name} : {:?}", rig.motors);
        assert!(b > 0.02, "{name} : {:?}", rig.motors);
        rig.run(0.05, gyro.map(|w: f64| -w));
        rig.run(0.7, [0.0; 3]);
    }
    let sticks = [
        ("manche à droite", 0, right, -1.0),
        ("manche en avant", 1, front, -1.0),
        ("lacet à droite", 3, clockwise, -1.0),
    ];
    for (name, channel, side, sign) in sticks {
        rig.channels[channel] = 1600;
        rig.run(0.1, [0.0; 3]);
        println!("{name} : {:?}", rig.motors);
        assert!(
            bias(rig.motors, side) * sign > 0.02,
            "{name} : {:?}",
            rig.motors
        );
        rig.channels[channel] = MID;
        rig.run(0.7, [0.0; 3]);
    }
}

#[test]
#[ignore = "vrai Betaflight"]
fn arming_blocks_are_shown_then_arming_works() {
    let mut rig = Rig::start(&paths("armement"), 0.0);
    rig.run(1.0, [0.0; 3]);
    let mut game = msp(GAME_PORT);
    let mut configurator = msp(CONFIGURATOR_PORT);
    let early = game.status().unwrap();
    println!(
        "au début : {:?}",
        early.blocks.reasons().collect::<Vec<_>>()
    );
    assert!(early.blocks.contains(ArmingBlocks::BOOT_GRACE_TIME));

    rig.channels[2] = MID;
    rig.run(5.0, [0.0; 3]);
    let blocked = game.status().unwrap().blocks;
    assert_eq!(blocked, ArmingBlocks::THROTTLE);
    rig.channels[2] = LOW;
    rig.run(0.2, [0.0; 3]);
    assert!(game.status().unwrap().blocks.is_empty());

    // Mode Angle et armement, vus par les deux ports à la fois.
    (rig.channels[4], rig.channels[5]) = (HIGH, HIGH);
    rig.run(0.3, [0.0; 3]);
    for port in [&mut game, &mut configurator] {
        let s = port.status().unwrap();
        assert!(s.armed() && s.active_modes.contains(&mode::ANGLE), "{s:?}");
    }
    let arm = game
        .mode_ranges()
        .unwrap()
        .into_iter()
        .find(|r| r.mode == mode::ARM);
    assert_eq!(arm.unwrap().channel, 4);
}

/// Axe des gaz inversé : pleins gaz manche en bas. Betaflight refuse d'armer, et corriger les gaz
/// interrupteur levé n'arme pas non plus.
#[test]
#[ignore = "vrai Betaflight"]
fn reversed_throttle_never_arms() {
    let mut rig = Rig::start(&paths("gaz-inverses"), 0.0);
    rig.channels[2] = HIGH;
    rig.run(6.0, [0.0; 3]);
    let mut game = msp(GAME_PORT);
    rig.channels[4] = HIGH;
    rig.run(0.5, [0.0; 3]);
    let s = game.status().unwrap();
    assert!(
        !s.armed() && s.blocks.contains(ArmingBlocks::THROTTLE),
        "{s:?}"
    );
    assert!(rig.motors.iter().all(|m| *m < 0.01), "{:?}", rig.motors);

    rig.channels[2] = LOW;
    rig.run(0.5, [0.0; 3]);
    let s = game.status().unwrap();
    assert!(
        !s.armed() && s.blocks.contains(ArmingBlocks::ARM_SWITCH),
        "{s:?}"
    );
    // Témoin : gaz en bas et interrupteur rebaissé, rien d'autre n'empêchait d'armer.
    rig.channels[4] = LOW;
    rig.run(0.3, [0.0; 3]);
    rig.channels[4] = HIGH;
    rig.run(0.3, [0.0; 3]);
    assert!(game.status().unwrap().armed());
}

/// Premier lancement, sauvegarde, relance après code 0, réglage manquant, réparation.
#[test]
#[ignore = "vrai Betaflight"]
fn settings_life() {
    let paths = paths("reglages");
    let mut process = SitlProcess::launch(&paths, &never).unwrap();
    println!("priorité de Betaflight : {:?}", process.priority());
    let mut game = msp(GAME_PORT);
    assert_eq!(REQUIRED.problems(&mut game).unwrap(), []);
    assert_eq!(game.last_reset().unwrap(), "EMPTY");
    let text = game.cli("diff all").unwrap();
    println!("diff all : {} octets", text.len());
    assert!(text.contains("aux 0 0 0 1700 2100"));
    process.eeprom().record_text(&text).unwrap();

    assert_eq!(game.set_setting("min_command", "1010").unwrap(), "1010");
    game.set_setting("roll_expo", "33").unwrap();
    game.save().unwrap();
    game.reboot().unwrap();
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while process.state() == SitlState::Running && std::time::Instant::now() < limit {}
    assert_eq!(process.state(), SitlState::Saved);
    process.relaunch(&never).unwrap();
    assert_eq!(process.state(), SitlState::Running);
    let mut game = msp(GAME_PORT);
    let problems = REQUIRED.problems(&mut game).unwrap();
    println!("{}", problems[0]);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].name, "min_command");
    assert_eq!(process.eeprom().versions().unwrap().len(), 2);

    // Pire cas : le port du jeu lui-même est coupé.
    game.set_setting("msp_2_uart", "NONE").unwrap();
    game.save().unwrap();
    drop(process);
    let e = SitlProcess::launch(&paths, &never).err().unwrap();
    assert!(matches!(e, LinkError::MspPortClosed), "{e}");

    TuningState::repair(&Network::Shared, &paths, &REQUIRED, &never).unwrap();
    let process = SitlProcess::launch(&paths, &never).unwrap();
    let mut game = msp(GAME_PORT);
    assert_eq!(REQUIRED.problems(&mut game).unwrap(), []);
    assert_eq!(game.setting("roll_expo").unwrap(), "33");
    assert_eq!(process.eeprom().versions().unwrap().len(), 4);
}

#[test]
#[ignore = "vrai Betaflight"]
fn unusable_settings_are_never_overwritten() {
    let paths = paths("abime");
    drop(SitlProcess::launch(&paths, &never).unwrap());
    let file = paths.workdir.join("eeprom.bin");
    let good = fs::read(&file).unwrap();

    let mut bad = good.clone();
    bad[40] ^= 1;
    fs::write(&file, &bad).unwrap();
    let e = SitlProcess::launch(&paths, &never).err().unwrap();
    println!("{e}");
    assert!(matches!(e, LinkError::Eeprom { .. }));
    assert!(fs::read(&file).unwrap() == bad);

    // Fichier sain, mais dont un groupe de réglages vient d'une autre version.
    let foreign = with_other_group_version(&good);
    fs::write(&file, &foreign).unwrap();
    let e = SitlProcess::launch(&paths, &never).err().unwrap();
    println!("{e}");
    assert!(matches!(e, LinkError::SettingsReset { .. }));
    assert!(fs::read(&file).unwrap() == foreign);
}

/// Change la version du premier groupe et refait la somme de contrôle.
fn with_other_group_version(good: &[u8]) -> Vec<u8> {
    let mut b = good.to_vec();
    b[6] = b[6].wrapping_add(1) & 0x0F;
    let mut at = 2;
    while b[at..at + 2] != [0, 0] {
        at += usize::from(u16::from_le_bytes([b[at], b[at + 1]]));
    }
    let mut crc = 0xFFFFu16;
    for byte in &b[..at + 2] {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    b[at + 2..at + 4].copy_from_slice(&(!crc).to_be_bytes());
    b
}

#[test]
#[ignore = "vrai Betaflight"]
fn rejected_configuration_leaves_no_settings() {
    let mut paths = paths("refus");
    paths.settings = "set min_command = 1000\nset reglage_inconnu = 3\n".into();
    let e = SitlProcess::launch(&paths, &never).err().unwrap();
    println!("{e}");
    assert!(matches!(e, LinkError::ConfigRejected { lines, .. } if lines.len() == 1));
    assert!(!paths.workdir.join("eeprom.bin").exists());
}

#[test]
#[ignore = "vrai Betaflight"]
fn crash_dead_thread_and_busy_port() {
    let paths = paths("arret");
    let mut process = SitlProcess::launch(&paths, &never).unwrap();
    // SAFETY: notre enfant, encore en marche.
    unsafe { libc::kill(process.pid(), libc::SIGSEGV) };
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while process.state() == SitlState::Running && std::time::Instant::now() < limit {}
    assert!(matches!(process.state(), SitlState::Crashed(why) if why.contains("11")));
    drop(process);

    // Le thread meurt sans libérer Betaflight : Linux l'arrête, le lancement suivant marche.
    let p = paths.clone();
    std::thread::spawn(move || std::mem::forget(SitlProcess::launch(&p, &never).unwrap()))
        .join()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(SitlProcess::launch(&paths, &never).unwrap());

    let _taken = UdpSocket::bind("0.0.0.0:9003").unwrap();
    let e = SitlProcess::launch(&paths, &never).err().unwrap();
    println!("{e}");
    assert!(matches!(e, LinkError::PortBusy { port: 9003, .. }));
}

/// Pendant la configuration, le lancement, le vol et la relance. La cadence, elle, se mesure au
/// calme : `scripts/verifier.sh mesures`.
#[test]
#[ignore = "vrai Betaflight"]
fn an_isolated_betaflight_never_shows_on_the_machine() {
    // Finie aussi si cet essai s'arrête en chemin : `done` est alors libéré.
    let (done, end) = std::sync::mpsc::channel::<()>();
    let looks = Arc::new(AtomicU32::new(0));
    let count = looks.clone();
    let watch = std::thread::spawn(move || {
        while end.recv_timeout(Duration::from_millis(2)) == Err(RecvTimeoutError::Timeout) {
            assert_eq!(exposed_ports().unwrap(), []);
            count.fetch_add(1, Relaxed);
        }
    });
    // Lent sur une machine chargée, le regard doit seulement avoir vu chaque étape.
    let mut before = 0;
    let mut seen = |step: &str| {
        let now = looks.load(Relaxed);
        assert!(now >= before + 5, "{step} : {} regards", now - before);
        before = now;
    };
    let network = Network::own().unwrap();
    let place = paths("isole");
    let mut rig = Rig::start_in(&network, &place, 0.0);
    seen("lancement");
    rig.run(2.0, [0.0; 3]);
    seen("vol");
    assert!(
        rig.link.stats().motors_received > 0,
        "{:?}",
        rig.link.stats()
    );
    drop(rig);
    let mut process = SitlProcess::launch_in(&network, &place, &never).unwrap();
    seen("second lancement");
    process.relaunch(&never).unwrap();
    seen("relance");
    drop(process);
    drop(done);
    watch.join().unwrap();

    // Le même regard voit bien un Betaflight ordinaire.
    let shown = SitlProcess::launch(&paths("visible"), &never).unwrap();
    assert_eq!(exposed_ports().unwrap(), [9003, 9004, 5761, 5762]);
    let hidden = SitlProcess::launch_in(&Network::own().unwrap(), &paths("cache"), &never);
    let e = hidden.err().unwrap();
    assert!(matches!(e, LinkError::PortBusy { port: 9003, .. }), "{e}");
    drop(shown);

    // En IPv6, dans une autre table.
    let other = UdpSocket::bind("[::1]:9004").unwrap();
    assert_eq!(exposed_ports().unwrap(), [9004]);
    drop(other);
    let _other = std::net::TcpListener::bind("[::1]:5761").unwrap();
    assert_eq!(exposed_ports().unwrap(), [5761]);
}

/// Un port ouvert sur la machine pendant que Betaflight démarre : vu avant de voler.
#[test]
#[ignore = "vrai Betaflight"]
fn an_isolated_start_looks_again_before_flying() {
    let network = Network::own().unwrap();
    let place = paths("isole-recontrole");
    // Réglages créés d'abord : le lancement suivant n'a plus qu'un démarrage.
    drop(SitlProcess::launch_in(&network, &place, &never).unwrap());
    let started = place.workdir.join("betaflight.log");
    fs::remove_file(&started).unwrap();
    let (done, end) = std::sync::mpsc::channel::<()>();
    let intruder = std::thread::spawn(move || {
        // Créé après le premier contrôle, juste avant Betaflight.
        while !started.exists() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _port = UdpSocket::bind("127.0.0.1:9004").unwrap();
        let _ = end.recv();
    });
    let e = SitlProcess::launch_in(&network, &place, &never).err();
    drop(done);
    intruder.join().unwrap();
    assert!(
        matches!(e, Some(LinkError::PortBusy { port: 9004, .. })),
        "{e:?}"
    );
}

/// Le même espace sert à deux vols : les ordres du premier ne passent pas pour ceux du second.
#[test]
#[ignore = "vrai Betaflight"]
fn a_reused_space_forgets_the_last_flight() {
    let network = Network::own().unwrap();
    let place = paths("isole-reprise");
    let mut rig = Rig::start_in(&network, &place, 0.0);
    rig.run(0.5, [0.0; 3]);
    // Le dernier paquet du vol reste dans la prise de l'espace.
    let fdm = rig.fdm;
    rig.link.send_fdm(&fdm);
    std::thread::sleep(Duration::from_millis(100));
    drop(rig);
    let mut link = SitlLink::new(&network).unwrap();
    assert_eq!(link.poll_motors(), None);
    assert_eq!(link.stats(), LinkStats::default());
}

/// Entrer dans un espace efface le lien avec le thread qui lance : il doit être remis.
#[test]
#[ignore = "vrai Betaflight"]
fn an_isolated_betaflight_dies_with_its_thread() {
    let paths = paths("isole-thread");
    let launch = move || {
        let network = Network::own().unwrap();
        let process = SitlProcess::launch_in(&network, &paths, &never).unwrap();
        let pid = process.pid();
        std::mem::forget(process);
        pid
    };
    let pid = std::thread::spawn(launch).join().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    assert!(state.is_empty() || state.contains(") Z "), "{state}");
}
