//! Réglages du pilote face au vrai Betaflight, dans un réseau isolé : `scripts/verifier.sh complet`.
// Le banc sert à plusieurs essais, qui n'en prennent chacun qu'une partie.
#[allow(dead_code)]
mod rig;
use drone_bf_link::*;
use rig::*;
use std::cell::Cell;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;

const REQUIRED: Required = Required {
    yaw_motors_reversed: false,
};

fn eeprom(paths: &SitlPaths) -> Vec<u8> {
    fs::read(paths.workdir.join("eeprom.bin")).unwrap()
}

/// Dossier dont Betaflight publie, en plus, la mesure interne `debug`.
fn watched(name: &str, debug: &str) -> SitlPaths {
    let mut paths = paths(name);
    paths.settings += &format!("\nset debug_mode = {debug}\n");
    paths
}

/// Mesures internes de Betaflight, par le message MSP 254.
fn debug() -> [f64; 8] {
    let mut port = TcpStream::connect(("127.0.0.1", CONFIGURATOR_PORT)).unwrap();
    port.write_all(b"$M<\x00\xfe\xfe").unwrap();
    let mut reply = [0; 22];
    port.read_exact(&mut reply).unwrap();
    assert_eq!(reply[..5], *b"$M>\x10\xfe");
    std::array::from_fn(|i| f64::from(i16::from_le_bytes([reply[5 + 2 * i], reply[6 + 2 * i]])))
}

/// Chaque réglage de rates, à des valeurs toutes différentes et aux bornes de notre table :
/// relu tel quel après relance, et suivi par Betaflight comme la courbe le prévoit. Betaflight
/// publie la vitesse d'avant sa limite : `limits_…` éprouve la limite.
#[test]
#[ignore = "vrai Betaflight"]
fn rates_are_kept_and_followed_in_every_type() {
    let paths = watched("rates", "ANGLERATE");
    let mut state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    for kind in RatesType::ALL {
        let mut wanted = state.tuning.clone();
        wanted.rates = Rates::preset(kind, Preset::Sharp);
        let [rc_rate, srate, expo] = kind.limits();
        let [roll, pitch, yaw] = &mut wanted.rates.axes;
        (roll.rc_rate, roll.srate, roll.expo) = (rc_rate, srate, expo);
        (pitch.rc_rate, pitch.srate, pitch.expo) = (61, 72, 35);
        (yaw.expo, yaw.limit) = (80, 1500);
        state = state
            .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
            .unwrap();
        assert_eq!(state.tuning, wanted);

        let mut rig = Rig::start(&paths, 0.0);
        for stick in [-1.0, -0.5, 0.2, 0.8, 1.0] {
            let pulse = (1500.0 + 500.0 * stick) as u16;
            (rig.channels[0], rig.channels[1], rig.channels[3]) = (pulse, pulse, pulse);
            rig.run(0.6, [0.0; 3]);
            let found = debug();
            for (axis, found) in found[..3].iter().enumerate() {
                let expected = wanted.rates.deg_s(axis, stick);
                if expected.abs() >= f64::from(wanted.rates.axes[axis].limit) {
                    continue;
                }
                println!("{kind:?} axe {axis}, manche {stick} : {found}, prévu {expected:.1}");
                // Betaflight compte le lacet dans l'autre sens, comme `motors_answer…` le montre.
                let sign = if axis == 2 { -1.0 } else { 1.0 };
                assert!((found - sign * expected).abs() <= 2.0);
            }
        }
    }
}

/// Au-delà de notre table, Betaflight rabote : la table dit donc vrai, et le refus est utile.
#[test]
#[ignore = "vrai Betaflight"]
fn betaflight_shaves_exactly_at_our_bounds() {
    for kind in RatesType::ALL {
        let mut paths = paths("bornes");
        paths.settings += &format!("\nset rates_type = {}\n", kind.name());
        paths.settings += "set roll_rc_rate = 255\nset roll_srate = 255\nset roll_expo = 100\n";
        let state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
        let roll = state.tuning.rates.axes[0];
        assert_eq!([roll.rc_rate, roll.srate, roll.expo], kind.limits());
    }
}

/// Vitesse maximale, limite et force du mode Angle, interrupteur déplacé, limite des gaz :
/// effet mesuré, armé.
#[test]
#[ignore = "vrai Betaflight"]
fn limits_angle_and_throttle_change_the_flight() {
    let mut paths = watched("angle", "ANGLE_MODE");
    // Le banc ignore les moteurs : Betaflight croirait à un décollage incontrôlé et désarmerait.
    paths.settings += "set runaway_takeoff_prevention = OFF\n";
    let first = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let mut wanted = first.tuning.clone();
    wanted.angle_limit = 35;
    wanted.angle_p_gain = 80;
    wanted.throttle_limit = ThrottleLimit::Scale;
    wanted.throttle_percent = 50;
    wanted.angle_switch = Some(AngleSwitch {
        aux: 3,
        min_us: 1300,
        max_us: 1700,
    });
    let scaled = first
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
        .unwrap();
    assert_eq!(scaled.tuning, wanted);
    let (_, angle, force, [low, high]) = fly(&paths, 6, MID);
    println!("{angle}° à {force} °/s, gaz {low} et {high}");

    let mut clip = wanted.clone();
    clip.throttle_limit = ThrottleLimit::Clip;
    // Ici seulement : Betaflight réduit aussi l'angle avec la vitesse maximale.
    clip.rates.axes.iter_mut().for_each(|a| a.limit = 200);
    let clipped = scaled
        .apply(&Network::Shared, &paths, &REQUIRED, &clip, &never)
        .unwrap();
    let (pushes, _, _, [clip_low, clip_high]) = fly(&paths, 6, MID);
    println!("gaz coupés {clip_low} et {clip_high}");
    // Tournant déjà à 400 °/s, le drone freine s'il est limité à 200, et pousse sinon.
    println!("poussée limitée : {pushes:?}");
    assert!(pushes.iter().all(|p| *p < -0.01));

    let back = clipped.apply(&Network::Shared, &paths, &REQUIRED, &first.tuning, &never);
    assert_eq!(back.unwrap().tuning, first.tuning);
    let (pushes, old_angle, old_force, [old_low, old_high]) = fly(&paths, 5, HIGH);
    println!("poussée d'origine : {pushes:?}");
    assert!(pushes.iter().all(|p| *p > 0.01));
    println!("d'origine : {old_angle}° à {old_force} °/s, gaz {old_low} et {old_high}");

    assert!((angle - 35.0).abs() < 1.0 && (old_angle - 60.0).abs() < 1.0);
    // Force proportionnelle à l'angle demandé et au réglage.
    let ratio = (force / angle) / (old_force / old_angle);
    assert!((ratio - 80.0 / 50.0).abs() < 0.05, "{ratio}");
    // À mi-course, seule la réduction agit ; à fond, les deux limitent.
    assert!(low < old_low - 0.1 && (clip_low - old_low).abs() < 0.05);
    assert!(high < old_high - 0.3 && clip_high < old_high - 0.3);
}

/// Manche à fond en Acro, le drone tournant déjà à 400 °/s dans ce sens : ce que les moteurs
/// ajoutent (positif) ou retirent, en roulis, tangage et lacet.
fn push(rig: &mut Rig) -> [f32; 3] {
    rig.channels[2] = 1400;
    // Voie, rotation en FLU, moteurs qui accélèrent.
    let axes = [
        (0, [400.0, 0.0, 0.0], [2, 3]),
        (1, [0.0, 400.0, 0.0], [0, 2]),
        (3, [0.0, 0.0, -400.0], [1, 2]),
    ];
    axes.map(|(channel, gyro, faster)| {
        rig.channels[channel] = HIGH;
        rig.run(0.15, gyro);
        let m = rig.motors;
        rig.channels[channel] = MID;
        rig.run(0.15, gyro.map(|w: f64| -w));
        rig.run(0.7, [0.0; 3]);
        faster.iter().map(|i| m[*i]).sum::<f32>() - m.iter().sum::<f32>() / 2.0
    })
}

/// Un vol : poussées en Acro ; en mode Angle, angle visé et vitesse demandée avec le roulis à
/// fond ; gaz moyens à 40 % et à fond, manches au centre.
fn fly(paths: &SitlPaths, channel: usize, pulse: u16) -> ([f32; 3], f64, f64, [f32; 2]) {
    let mut rig = Rig::start(paths, 0.0);
    rig.arm();
    rig.channels[channel] = pulse;
    rig.run(0.3, [0.0; 3]);
    let modes = msp(GAME_PORT).status().unwrap().active_modes;
    assert!(modes.contains(&mode::ANGLE), "{modes:?}");
    let throttle = [1400, HIGH].map(|pulse| {
        rig.channels[2] = pulse;
        rig.run(0.5, [0.0; 3]);
        rig.motors.iter().sum::<f32>() / 4.0
    });
    rig.channels[0] = HIGH;
    rig.run(1.0, [0.0; 3]);
    let [angle, force, ..] = debug();
    // Désarmer efface ce que Betaflight a accumulé.
    (rig.channels[0], rig.channels[2]) = (MID, LOW);
    (rig.channels[4], rig.channels[channel]) = (LOW, LOW);
    rig.run(0.3, [0.0; 3]);
    rig.channels[4] = HIGH;
    rig.run(0.3, [0.0; 3]);
    let pushes = push(&mut rig);
    (pushes, angle / 10.0, force / 10.0, throttle)
}

/// Une ligne refusée, un arrêt à n'importe quel moment, un fichier changé entre-temps : le
/// fichier du pilote reste celui d'avant, au bit près.
#[test]
#[ignore = "vrai Betaflight"]
fn a_failed_change_leaves_the_settings_untouched() {
    let paths = paths("intact");
    let state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let before = eeprom(&paths);
    let mut wanted = state.tuning.clone();
    wanted.angle_limit = 45;

    let mut bad = wanted.clone();
    bad.rates.axes[0].srate = 201;
    let e = state
        .apply(&Network::Shared, &paths, &REQUIRED, &bad, &never)
        .unwrap_err();
    assert!(matches!(e, LinkError::Tuning(_)), "{e}");

    // Contrôle des réglages requis raté sur la copie.
    let reversed = Required {
        yaw_motors_reversed: true,
    };
    let e = state
        .apply(&Network::Shared, &paths, &reversed, &wanted, &never)
        .unwrap_err();
    println!("{e}");
    assert!(matches!(e, LinkError::Required(_)), "{e}");
    assert!(eeprom(&paths) == before);

    // Arrêt pendant l'écriture des lignes, puis pendant la relance.
    let copy = paths.workdir.join("configuration");
    for log in ["config.log", "betaflight.log"] {
        let _ = fs::remove_dir_all(&copy);
        let stop = || copy.join(log).exists();
        let e = state
            .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &stop)
            .unwrap_err();
        assert!(matches!(e, LinkError::Cancelled), "{log} : {e}");
        assert!(eeprom(&paths) == before, "{log}");
    }

    // Pendant toute l'application : un jeu tué net à cet instant laisserait le même fichier.
    let looks = Cell::new(0);
    let watch = || {
        looks.set(looks.get() + 1);
        assert!(eeprom(&paths) == before);
        false
    };
    let applied = state
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &watch)
        .unwrap();
    assert!(looks.get() > 50, "{} regards", looks.get());
    assert_eq!(applied.tuning.angle_limit, 45);
    assert!(eeprom(&paths) != before);

    // L'ancienne version est gardée, la nouvelle dit pourquoi.
    let versions = EepromStore::new(&paths.workdir).versions().unwrap();
    assert!(fs::read(&versions[1].path).unwrap() == before);
    assert_eq!(versions[0].note.unwrap().1, VersionReason::Tuning);
    let text = fs::read_to_string(versions[0].path.with_extension("txt")).unwrap();
    assert!(text.contains("set angle_limit = 45"));

    // `state` date d'avant : l'appliquer effacerait un changement que l'écran n'a pas vu.
    let now = eeprom(&paths);
    let e = state
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
        .unwrap_err();
    assert!(matches!(e, LinkError::SettingsChanged), "{e}");
    assert!(eeprom(&paths) == now);
    assert_eq!(
        TuningState::read(&Network::Shared, &paths, &never).unwrap(),
        applied
    );
}

/// Betaflight refuse une ligne : rien n'est remplacé. Un faux Betaflight, car nos bornes
/// arrêtent avant lui toute ligne qu'il refuserait.
#[test]
#[ignore = "vrai Betaflight"]
fn a_line_refused_by_betaflight_changes_nothing() {
    let paths = paths("ligne");
    let state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let before = eeprom(&paths);
    let mut wanted = state.tuning.clone();
    wanted.angle_limit = 45;
    let fake = SitlPaths {
        elf: script(&paths.workdir, "echo '###ERROR IN set: INVALID VALUE###'"),
        ..paths.clone()
    };
    let e = state
        .apply(&Network::Shared, &fake, &REQUIRED, &wanted, &never)
        .unwrap_err();
    assert!(matches!(e, LinkError::ConfigRejected { ref lines, .. } if lines.len() == 1));
    assert!(eeprom(&paths) == before);
}

/// Un autre programme change le fichier pendant la relance : son changement n'est pas écrasé.
#[test]
#[ignore = "vrai Betaflight"]
fn a_file_changed_during_the_check_is_not_overwritten() {
    let paths = paths("croise");
    let state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let mut wanted = state.tuning.clone();
    wanted.angle_limit = 45;
    let other = state
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
        .unwrap();
    let foreign = fs::read(&EepromStore::new(&paths.workdir).versions().unwrap()[1].path).unwrap();
    wanted.angle_limit = 50;
    let relaunch = paths.workdir.join("configuration/betaflight.log");
    let _ = fs::remove_file(&relaunch);
    let meddle = || {
        if relaunch.exists() {
            fs::write(paths.workdir.join("eeprom.bin"), &foreign).unwrap();
        }
        false
    };
    let e = other
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &meddle)
        .unwrap_err();
    assert!(matches!(e, LinkError::SettingsChanged), "{e}");
    assert!(eeprom(&paths) == foreign);
}

/// « Réglages d'origine » marche toujours, même quand Betaflight refuserait le fichier en place.
#[test]
#[ignore = "vrai Betaflight"]
fn original_settings_come_back_even_from_a_damaged_file() {
    let paths = paths("origine");
    let first = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let mut wanted = first.tuning.clone();
    wanted.angle_limit = 45;
    first
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
        .unwrap();
    let changed = eeprom(&paths);

    let e = TuningState::reset(&Network::Shared, &paths, &REQUIRED, &|| true).unwrap_err();
    assert!(matches!(e, LinkError::Cancelled), "{e}");
    assert!(eeprom(&paths) == changed, "annulé : rien n'a changé");

    let back = TuningState::reset(&Network::Shared, &paths, &REQUIRED, &never).unwrap();
    assert_eq!(back.tuning, first.tuning);
    let versions = EepromStore::new(&paths.workdir).versions().unwrap();
    assert_eq!(versions[0].note.unwrap().1, VersionReason::Reset);
    assert!(fs::read(&versions[1].path).unwrap() == changed);

    let file = paths.workdir.join("eeprom.bin");
    fs::write(&file, "abîmé").unwrap();
    assert!(TuningState::read(&Network::Shared, &paths, &never).is_err());
    let back = TuningState::reset(&Network::Shared, &paths, &REQUIRED, &never).unwrap();
    assert_eq!(back.tuning, first.tuning);
    let aside = fs::read(paths.workdir.join("eeprom-abimee.bin")).unwrap();
    assert!(aside == "abîmé".as_bytes());
}

/// Betaflight démarre mal après le changement : le fichier du pilote est toujours celui d'avant, et
/// aucune version ne prétend le contraire.
#[test]
#[ignore = "vrai Betaflight"]
fn a_change_betaflight_cannot_read_back_never_happened() {
    let paths = paths("relecture");
    let first = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let mut wanted = first.tuning.clone();
    wanted.angle_limit = 45;
    let now = first
        .apply(&Network::Shared, &paths, &REQUIRED, &wanted, &never)
        .unwrap();
    let before = eeprom(&paths);
    let store = EepromStore::new(&paths.workdir);
    let versions = store.versions().unwrap();
    // Le vrai Betaflight pour écrire, plus personne pour relire.
    let real = paths.elf.display();
    let body = format!("[ \"$1\" = --config ] && exec '{real}' \"$@\"\nexit 1");
    let mute = SitlPaths {
        elf: script(&paths.workdir, &body),
        ..paths.clone()
    };
    let reversed = Required {
        yaw_motors_reversed: true,
    };
    for (name, e) in [
        (
            "reprise",
            TuningState::restore(&Network::Shared, &mute, &REQUIRED, &versions[1], &never),
        ),
        (
            "réparation",
            TuningState::repair(&Network::Shared, &mute, &reversed, &never),
        ),
        (
            "origine",
            TuningState::reset(&Network::Shared, &mute, &REQUIRED, &never),
        ),
    ] {
        let e = e.unwrap_err();
        assert!(matches!(e, LinkError::Crashed { .. }), "{name} : {e}");
        assert!(eeprom(&paths) == before, "{name}");
        assert_eq!(store.versions().unwrap(), versions, "{name}");
    }
    // Témoin : avec le vrai, la reprise marche.
    let back =
        TuningState::restore(&Network::Shared, &paths, &REQUIRED, &versions[1], &never).unwrap();
    assert_eq!(back.tuning, first.tuning);
    assert_ne!(back.tuning, now.tuning);
    assert_eq!(
        TuningState::read(&Network::Shared, &paths, &never).unwrap(),
        back
    );
}

/// Une version sans un réglage requis ne se reprend pas : le drone ne volerait plus juste.
#[test]
#[ignore = "vrai Betaflight"]
fn a_version_unfit_to_fly_is_never_restored() {
    let paths = paths("reprise-requise");
    TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let reversed = Required {
        yaw_motors_reversed: true,
    };
    TuningState::repair(&Network::Shared, &paths, &reversed, &never).unwrap();
    let store = EepromStore::new(&paths.workdir);
    let unfit = store.versions().unwrap()[0].clone();
    TuningState::repair(&Network::Shared, &paths, &REQUIRED, &never).unwrap();
    let (before, versions) = (eeprom(&paths), store.versions().unwrap());
    let e = TuningState::restore(&Network::Shared, &paths, &REQUIRED, &unfit, &never).unwrap_err();
    let LinkError::Required(problems) = e else {
        panic!("{e}")
    };
    assert_eq!(problems[0].name, "yaw_motors_reversed");
    assert!(eeprom(&paths) == before);
    assert_eq!(store.versions().unwrap(), versions);
    // Témoin : la même, là où elle convient.
    TuningState::restore(&Network::Shared, &paths, &reversed, &unfit, &never).unwrap();
}

/// Réparés, les réglages le restent même si leur version ne peut pas être gardée.
#[test]
#[ignore = "vrai Betaflight"]
fn a_repair_already_done_is_never_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let paths = paths("repare");
    TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let before = eeprom(&paths);
    let versions = paths.workdir.join("versions");
    let reversed = Required {
        yaw_motors_reversed: true,
    };
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();
    let repaired = TuningState::repair(&Network::Shared, &paths, &reversed, &never);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(repaired.is_ok(), "{repaired:?}");
    assert!(eeprom(&paths) != before);
}

/// Deux écrans appliquent ensemble : un seul gagne, et le fichier est entièrement le sien.
#[test]
#[ignore = "vrai Betaflight"]
fn two_changes_at_once_never_mix() {
    let paths = paths("ensemble");
    let state = TuningState::read(&Network::Shared, &paths, &never).unwrap();
    let start = std::sync::Barrier::new(2);
    let results = [45, 50].map(|limit| {
        let mut wanted = state.tuning.clone();
        (wanted.angle_limit, wanted.angle_p_gain) = (limit, limit);
        wanted
    });
    let results: Vec<_> = std::thread::scope(|scope| {
        let threads = results.map(|wanted| {
            let (state, paths, start) = (&state, &paths, &start);
            scope.spawn(move || {
                start.wait();
                state.apply(&Network::Shared, paths, &REQUIRED, &wanted, &never)
            })
        });
        threads.map(|t| t.join().unwrap()).into_iter().collect()
    });
    for r in &results {
        println!("{:?}", r.as_ref().map(|s| s.tuning.angle_limit));
    }
    let won: Vec<_> = results.iter().flatten().collect();
    assert_eq!(won.len(), 1);
    let refused = results.iter().find_map(|r| r.as_ref().err()).unwrap();
    assert!(matches!(refused, LinkError::SettingsBusy), "{refused}");
    assert_eq!(
        TuningState::read(&Network::Shared, &paths, &never).unwrap(),
        *won[0]
    );
}

fn script(dir: &Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("faux-betaflight");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}
