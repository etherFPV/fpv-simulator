use crate::support::{dualsense, radio};
use drone_radio::{Calibration, CalibrationError, default_calibration};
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
