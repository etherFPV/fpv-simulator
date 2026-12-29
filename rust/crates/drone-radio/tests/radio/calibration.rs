use crate::support::{dualsense, radio};
use drone_radio::{
    Calibration, CalibrationError, DeviceChoice, choose_device, default_calibration,
};
use std::fs;
use std::path::PathBuf;

/// Dossier temporaire propre à un test, supprimé à la fin.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("drone-radio-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn saved_calibrations_are_read_back_per_device() {
    let dir = TempDir::new("aller-retour");
    let (pad, tx) = (dualsense(), radio());
    assert_eq!(Calibration::load(&dir.0, &pad).unwrap(), None);
    let (pad_cal, tx_cal) = (
        default_calibration(&pad).unwrap(),
        default_calibration(&tx).unwrap(),
    );
    pad_cal.save(&dir.0).unwrap();
    tx_cal.save(&dir.0).unwrap();
    assert_eq!(Calibration::load(&dir.0, &pad).unwrap(), Some(pad_cal));
    assert_eq!(Calibration::load(&dir.0, &tx).unwrap(), Some(tx_cal));
}

#[test]
fn damaged_files_are_refused() {
    let good = default_calibration(&dualsense()).unwrap().to_toml();
    assert!(Calibration::from_toml(&good).is_ok());
    let damages = [
        ("center = 128", "center = 0"),          // centre collé au bord
        ("center = 128", "center = nan"),        // pas un entier
        ("max = 255", "max = -5"),               // bornes à l'envers
        ("axis = 3", "axis = 0"),                // deux commandes sur un axe
        ("axis = 3", "axis = 64"),               // code impossible
        ("button = 307", "button = 9999"),       // code impossible
        ("version = 1", "version = 2"),          // format inconnu
        ("version = 1", "version = 1\nfoo = 1"), // champ inconnu
        ("inverted = true", ""),                 // champ absent
    ];
    for (from, to) in damages {
        assert!(good.contains(from), "exemple sans « {from} »");
        let bad = good.replacen(from, to, 1);
        assert!(Calibration::from_toml(&bad).is_err(), "accepté : {to}");
    }
    let half = &good[..good.len() / 2];
    assert!(Calibration::from_toml(half).is_err());
}

#[test]
fn aux_channels_must_be_free_and_known() {
    let mut base = default_calibration(&dualsense()).unwrap();
    base.aux.clear();
    let base = base.to_toml();
    let aux = |n: u8| {
        format!("\n[[aux]]\nnumber = {n}\nsource = {{ kind = \"toggle\", button = 308 }}\n")
    };
    assert!(Calibration::from_toml(&format!("{base}{}", aux(2))).is_ok());
    // AUX1 est l'armement, AUX13 n'existe pas, une voie ne sert qu'une fois.
    for bad in [aux(1), aux(13), aux(2) + &aux(2)] {
        assert!(Calibration::from_toml(&format!("{base}{bad}")).is_err());
    }
}

#[test]
fn calibration_of_another_device_is_refused() {
    let dir = TempDir::new("autre");
    let mut device = radio();
    default_calibration(&device).unwrap().save(&dir.0).unwrap();
    // Même radio, mais son nouveau firmware n'annonce plus la même plage.
    device.axes[0].max = 1023;
    assert!(matches!(
        Calibration::load(&dir.0, &device),
        Err(CalibrationError::DeviceMismatch(_))
    ));
}

/// Options ouvre la pause : le même appui ne doit pas aussi armer.
#[test]
fn the_pause_button_never_flies() {
    let dir = TempDir::new("options");
    let pad = dualsense();
    let mut cal = default_calibration(&pad).unwrap();
    cal.arm = drone_radio::Switch::Toggle { button: 0x13b };
    cal.save(&dir.0).unwrap();
    assert!(matches!(
        Calibration::load(&dir.0, &pad),
        Err(CalibrationError::Invalid(_))
    ));
}

#[test]
fn device_without_four_axes_has_no_default() {
    let mut device = radio();
    device.axes.truncate(3);
    assert!(default_calibration(&device).is_err());
}

/// Une radio EdgeTX s'annonce comme une manette : prise pour telle, ses gaz partiraient du centre.
#[test]
fn a_radio_that_calls_itself_a_gamepad_stays_a_radio() {
    let known = radio();
    let mut unknown = radio();
    unknown.id.vendor = 0xfffd;
    let mut with_hat = radio();
    with_hat.axes.extend(dualsense().axes.split_off(6));
    for device in [known, unknown, with_hat] {
        assert!(!device.is_gamepad(), "{device:?}");
        let cal = default_calibration(&device).unwrap();
        assert!(!cal.throttle_from_center);
        assert_eq!((cal.roll.axis, cal.throttle.axis), (0, 2));
    }
    assert!(dualsense().is_gamepad());
    let mut buttons_for_cross = dualsense();
    buttons_for_cross.axes.truncate(6);
    buttons_for_cross.buttons.extend(0x220..0x224);
    assert!(buttons_for_cross.is_gamepad());
}

/// Un fichier d'avant ces ajouts, tel qu'il est chez le pilote.
#[test]
fn a_file_from_before_the_new_fields_is_still_read_and_unchanged() {
    let old = include_str!("ancien.toml");
    let cal = Calibration::from_toml(old).unwrap();
    assert_eq!(cal, default_calibration(&dualsense()).unwrap());
    assert_eq!(cal.to_toml(), old);
}

#[test]
fn the_replaced_calibration_stays_readable() {
    let dir = TempDir::new("precedent");
    let pad = dualsense();
    let first = default_calibration(&pad).unwrap();
    let path = first.save(&dir.0).unwrap();
    let previous = path.with_extension("precedent.toml");
    assert!(!previous.exists());
    let mut second = first.clone();
    second.deadzone_percent = 5;
    // Enregistrer deux fois la même chose ne doit pas perdre l'ancien.
    for _ in 0..2 {
        second.save(&dir.0).unwrap();
    }
    assert_eq!(
        Calibration::load(&dir.0, &pad).unwrap(),
        Some(second.clone())
    );
    let kept = Calibration::from_toml(&fs::read_to_string(previous).unwrap());
    assert_eq!(kept.unwrap(), first);

    // Un étalonnage refusé ne touche à rien.
    let mut bad = second.clone();
    bad.deadzone_percent = 21;
    assert!(bad.save(&dir.0).is_err());
    assert_eq!(Calibration::load(&dir.0, &pad).unwrap(), Some(second));
}

/// Le dernier étalonnage lisible reste à côté ; l'abîmé aussi, sous un autre nom.
#[test]
fn a_damaged_calibration_never_replaces_the_last_good_one() {
    let dir = TempDir::new("precedent-abime");
    let pad = dualsense();
    let first = default_calibration(&pad).unwrap();
    let path = first.save(&dir.0).unwrap();
    let mut second = first.clone();
    second.deadzone_percent = 5;
    second.save(&dir.0).unwrap();
    for (damaged, adjustment) in [("version = 1\n[roll", false), ("", true)] {
        fs::write(&path, damaged).unwrap();
        if adjustment {
            second.save_adjustment(&dir.0).unwrap();
        } else {
            second.save(&dir.0).unwrap();
        }
        let read = |end| fs::read_to_string(path.with_extension(end)).unwrap();
        let kept = Calibration::from_toml(&read("precedent.toml"));
        assert_eq!(kept.unwrap(), first);
        assert_eq!(read("abime.toml"), damaged);
    }
    assert_eq!(Calibration::load(&dir.0, &pad).unwrap(), Some(second));
}

#[test]
fn several_adjustments_keep_the_calibration_from_before_the_first() {
    let dir = TempDir::new("reglages-a-la-main");
    let pad = dualsense();
    let mut cal = default_calibration(&pad).unwrap();
    cal.roll.min += 3;
    let first = cal.clone();
    let path = cal.save(&dir.0).unwrap();
    let kept = || {
        let text = fs::read_to_string(path.with_extension("precedent.toml")).unwrap();
        Calibration::from_toml(&text).unwrap()
    };
    cal.pitch.inverted = !cal.pitch.inverted;
    cal.save_adjustment(&dir.0).unwrap();
    cal.deadzone_percent = 4;
    cal.save_adjustment(&dir.0).unwrap();
    assert_eq!(kept(), first);
    assert_eq!(Calibration::load(&dir.0, &pad).unwrap(), Some(cal.clone()));

    // Un nouvel étalonnage garde celui qu'il remplace, changements à la main compris.
    let mut again = first.clone();
    again.roll.min += 1;
    again.save(&dir.0).unwrap();
    assert_eq!(kept(), cal);
    // Le premier changement qui le suit garde ce nouvel étalonnage.
    let mut turned = again.clone();
    turned.yaw.inverted = !turned.yaw.inverted;
    turned.save_adjustment(&dir.0).unwrap();
    assert_eq!(kept(), again);
}

/// Le sens choisi reste au tangage : passé aux gaz, il armerait plein gaz au repos.
#[test]
fn changing_the_stick_mode_moves_the_axes_and_nothing_else() {
    let dir = TempDir::new("mode-de-manches");
    let mut cal = default_calibration(&dualsense()).unwrap();
    (cal.pitch.inverted, cal.throttle.min) = (false, 9);
    let first = cal.clone();
    let path = cal.save(&dir.0).unwrap();
    assert!(cal.set_stick_mode(1));
    assert!(!cal.pitch.inverted && cal.throttle.inverted);
    assert_eq!((cal.pitch.min, cal.throttle.min), (9, 0), "bornes de l'axe");
    cal.save_adjustment(&dir.0).unwrap();
    cal.set_stick_mode(3);
    cal.save_adjustment(&dir.0).unwrap();
    let kept = fs::read_to_string(path.with_extension("precedent.toml")).unwrap();
    assert_eq!(Calibration::from_toml(&kept).unwrap(), first);
    assert!(cal.set_stick_mode(2));
    assert_eq!(cal, first);

    for mode in [0, 5] {
        assert!(!cal.set_stick_mode(mode));
    }
    cal.roll.axis = 5;
    let odd = cal.clone();
    assert!(!cal.set_stick_mode(1) && cal == odd && cal.stick_mode().is_none());
}

#[test]
fn game_switches_and_dead_zone_are_checked() {
    let dir = TempDir::new("jeu");
    let tx = radio();
    let good = default_calibration(&tx).unwrap();
    for source in [good.arm, good.aux[0].source] {
        let mut bad = good.clone();
        bad.pause = Some(source);
        assert!(bad.validate().is_err(), "{source:?} sert déjà");
        (bad.pause, bad.respawn) = (None, Some(source));
        assert!(bad.validate().is_err(), "{source:?} sert déjà");
    }
    let mut dead = good.clone();
    dead.deadzone_percent = 5;
    dead.save(&dir.0).unwrap();
    assert!(Calibration::load(&dir.0, &tx).is_err(), "radio");
}

#[test]
fn the_device_is_never_changed_in_silence() {
    let (pad, tx) = (dualsense(), radio());
    let mut locked = radio();
    locked.problem = Some("accès refusé".into());
    let both = [pad.clone(), tx.clone()];
    let cases = [
        (&[][..], None, DeviceChoice::Nothing),
        (&both[..1], None, DeviceChoice::Ready(&pad)),
        (&both[..], None, DeviceChoice::Several),
        (&both[..], Some(&tx.id), DeviceChoice::Ready(&tx)),
        (&both[..1], Some(&tx.id), DeviceChoice::Absent),
        (&[], Some(&tx.id), DeviceChoice::Nothing),
    ];
    for (devices, wanted, expected) in cases {
        assert_eq!(choose_device(devices, wanted), expected);
    }
    let twins = [tx.clone(), pad.clone(), tx.clone()];
    assert_eq!(choose_device(&twins, Some(&tx.id)), DeviceChoice::Twins);
    assert_eq!(
        choose_device(&twins, Some(&pad.id)),
        DeviceChoice::Ready(&pad)
    );
    let locked = [locked];
    assert_eq!(
        choose_device(&locked, None),
        DeviceChoice::Unreadable(&locked[0])
    );
}
