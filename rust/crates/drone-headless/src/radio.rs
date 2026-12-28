//! Étalonnage guidé dans un terminal.
use drone_radio::{Calibration, CalibrationWizard, RadioThread, default_calibration, list_devices};
use std::io::stdin;
use std::path::PathBuf;
use std::sync::mpsc::{TryRecvError, channel};
use std::thread::{sleep, spawn};
use std::time::Duration;

fn folder() -> Result<PathBuf, String> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = || std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"));
    let base = config.or_else(home).ok_or("Dossier personnel inconnu")?;
    Ok(base.join("drone-simul"))
}

pub fn calibrate() -> Result<(), String> {
    let devices = list_devices().map_err(|e| e.to_string())?;
    let Some(device) = devices.first() else {
        return Err("Aucune radio ni manette : branchez-la en USB, mode joystick".into());
    };
    println!("Appareil : {}", device.id.name);
    if let Some(problem) = &device.problem {
        return Err(problem.clone());
    }
    let default = default_calibration(device).map_err(|e| e.to_string())?;
    let first = match Calibration::load(&folder()?, device) {
        Ok(saved) => saved.unwrap_or(default),
        Err(e) => {
            println!("Ancien réglage ignoré : {e}");
            default
        }
    };
    let mut wizard = CalibrationWizard::new(device, &first);
    let radio = RadioThread::spawn(first).map_err(|e| e.to_string())?;

    let (enter, entered) = channel();
    spawn(move || {
        let mut line = String::new();
        while stdin().read_line(&mut line).is_ok_and(|n| n > 0) && enter.send(()).is_ok() {}
    });
    println!("{}\n  puis Entrée", wizard.step().instruction());
    let mut connected = false;
    loop {
        sleep(Duration::from_millis(5));
        let status = radio.status();
        if status.connected {
            wizard.observe(&status.raw);
        } else if connected {
            wizard.device_lost();
            println!(
                "Débranchée : on recommence.\n{}",
                wizard.step().instruction()
            );
        }
        connected = status.connected;
        match entered.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Disconnected) => return Err("Étalonnage abandonné".into()),
            Ok(()) => {}
        }
        match wizard.confirm() {
            Err(e) => println!("{e}"),
            Ok(step) => println!("{}", step.instruction()),
        }
        if let Some(calibration) = wizard.calibration() {
            let path = calibration.save(&folder()?).map_err(|e| e.to_string())?;
            println!("✔ Enregistré dans {}", path.display());
            return Ok(());
        }
    }
}
