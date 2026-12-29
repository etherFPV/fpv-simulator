//! Voies du drone : la radio choisie, ou la seule branchée, ou celles données par l'appelant.
use crate::controls::pick;
use crate::types::{
    DS_INPUT_CALLER, DS_INPUT_NONE, DS_INPUT_RADIO, DS_INPUT_TEST_RADIO, DS_RADIO_CALIBRATED,
    DS_RADIO_DEFAULT, DS_RADIO_PROBLEM,
};
use drone_radio::{Calibration, DeviceInfo, RadioThread, default_calibration, list_devices};
use drone_runtime::{Device, RcSource, RcView};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{JoinHandle, park_timeout};
use std::time::Duration;

const SEARCH_EVERY: Duration = Duration::from_secs(1);

pub struct Radio {
    pub thread: RadioThread,
    pub name: String,
    pub gamepad: bool,
    /// Mode de manches d'une manette ; 0 sinon.
    pub stick_mode: u8,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    radio: Mutex<Option<Radio>>,
    source: AtomicU32,
    caller_connected: AtomicBool,
    /// 16 voies de 16 bits.
    caller: [AtomicU64; 4],
}

/// `DS_RADIO_*`, et le détail pour le journal.
type News = (u64, String);

/// Sur demande, cherche une radio jusqu'à en trouver une ; ensuite, `RadioThread` gère le débranchement.
pub struct Input {
    shared: Arc<Shared>,
    calibrations: Option<PathBuf>,
    /// Clé de l'appareil choisi par le joueur.
    wanted: Option<String>,
    search: Option<JoinHandle<()>>,
    tell: Sender<News>,
    news: Receiver<News>,
}

impl Input {
    pub fn new(calibrations: Option<PathBuf>) -> Self {
        let (tell, news) = channel();
        Self {
            shared: Arc::default(),
            calibrations,
            wanted: None,
            search: None,
            tell,
            news,
        }
    }

    pub fn news(&self) -> impl Iterator<Item = News> + '_ {
        self.news.try_iter()
    }

    pub fn radio(&self) -> MutexGuard<'_, Option<Radio>> {
        self.shared.radio.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Faux si la recherche a déjà commencé.
    pub fn choose(&mut self, wanted: Option<String>) -> bool {
        let early = self.search.is_none();
        if early {
            self.wanted = wanted;
        }
        early
    }

    /// Une radio n'est cherchée, donc réservée, qu'à la première demande.
    pub fn set_source(&mut self, source: u32) -> std::io::Result<()> {
        if source == DS_INPUT_RADIO && self.search.is_none() {
            let (shared, dir) = (self.shared.clone(), self.calibrations.clone());
            let (tell, wanted) = (self.tell.clone(), self.wanted.clone());
            let thread = std::thread::Builder::new()
                .name("radio-recherche".into())
                .spawn(move || search(&shared, dir, wanted.as_deref(), &tell))?;
            self.search = Some(thread);
        }
        self.shared.source.store(source, Relaxed);
        Ok(())
    }

    /// `None` : comme une radio débranchée.
    pub fn set_caller(&self, channels: Option<[u16; 16]>) {
        if let Some(c) = channels {
            for (word, four) in self.shared.caller.iter().zip(c.as_chunks::<4>().0) {
                let packed = four.iter().rev().fold(0, |w, x| w << 16 | u64::from(*x));
                word.store(packed, Relaxed);
            }
        }
        self.shared
            .caller_connected
            .store(channels.is_some(), Relaxed);
    }

    /// Lecteur pour la boucle de vol.
    pub fn reader(&self) -> Box<dyn RcSource> {
        Box::new(Reader {
            shared: self.shared.clone(),
            last: None,
            device: Device::Other,
        })
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.search.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

struct Reader {
    shared: Arc<Shared>,
    last: Option<[u16; 16]>,
    /// D'où viennent les dernières voies.
    device: Device,
}

/// `gamepad` : `None` sans appareil.
fn kind(gamepad: Option<bool>) -> Device {
    match gamepad {
        Some(true) => Device::Gamepad,
        Some(false) => Device::Radio,
        None => Device::Other,
    }
}

impl RcSource for Reader {
    fn channels(&mut self, _: &RcView) -> Option<[u16; 16]> {
        let s = &self.shared;
        let source = s.source.load(Relaxed);
        if source != DS_INPUT_RADIO {
            let test = source == DS_INPUT_TEST_RADIO;
            self.device = if test { Device::Radio } else { Device::Other };
        }
        if source == DS_INPUT_NONE {
            return None;
        }
        if matches!(source, DS_INPUT_CALLER | DS_INPUT_TEST_RADIO) {
            return s.caller_connected.load(Relaxed).then(|| {
                std::array::from_fn(|i| (s.caller[i / 4].load(Relaxed) >> (16 * (i % 4))) as u16)
            });
        }
        // Verrou tenu un instant par l'affichage : garder les voies du pas précédent.
        if let Ok(radio) = s.radio.try_lock() {
            self.device = kind(radio.as_ref().map(|r| r.gamepad));
            self.last = radio.as_ref().and_then(|r| r.thread.status().channels);
        }
        self.last
    }

    fn device(&self) -> Device {
        self.device
    }
}

fn search(
    shared: &Shared,
    calibrations: Option<PathBuf>,
    wanted: Option<&str>,
    tell: &Sender<News>,
) {
    let mut said = String::new();
    while !shared.stop.load(Relaxed) {
        match find(calibrations.as_ref(), wanted) {
            Ok(Some((radio, message))) => {
                *shared.radio.lock().unwrap_or_else(|e| e.into_inner()) = Some(radio);
                let _ = tell.send(message);
                return;
            }
            Ok(None) => {}
            Err(problem) if problem != said => {
                let _ = tell.send((DS_RADIO_PROBLEM, problem.clone()));
                said = problem;
            }
            Err(_) => {}
        }
        park_timeout(SEARCH_EVERY);
    }
}

fn find(
    calibrations: Option<&PathBuf>,
    wanted: Option<&str>,
) -> Result<Option<(Radio, News)>, String> {
    let devices = list_devices().map_err(|e| e.to_string())?;
    let Some(device) = pick(&devices, wanted)? else {
        return Ok(None);
    };
    let name = &device.id.name;
    let (calibration, message) = match saved(calibrations, device) {
        Ok(Some(c)) => {
            let text = format!("{name} : étalonnage chargé");
            (c, (DS_RADIO_CALIBRATED, text))
        }
        other => {
            let why = match other {
                Err(e) => format!(" ({e})"),
                _ => String::new(),
            };
            let c = default_calibration(device).map_err(|e| e.to_string())?;
            let text = format!("{name} : pas encore étalonnée{why}, réglage par défaut");
            (c, (DS_RADIO_DEFAULT, text))
        }
    };
    let gamepad = device.is_gamepad();
    let radio = Radio {
        stick_mode: calibration.stick_mode().filter(|_| gamepad).unwrap_or(0),
        thread: RadioThread::spawn(calibration).map_err(|e| e.to_string())?,
        name: name.clone(),
        gamepad,
    };
    Ok(Some((radio, message)))
}

fn saved(dir: Option<&PathBuf>, device: &DeviceInfo) -> Result<Option<Calibration>, String> {
    dir.map_or(Ok(None), |d| Calibration::load(d, device))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gamepad_is_not_a_radio() {
        let seen = [Some(true), Some(false), None].map(kind);
        assert_eq!(seen, [Device::Gamepad, Device::Radio, Device::Other]);
    }

    #[test]
    fn caller_channels_arrive_in_order_and_can_be_cut() {
        let mut input = Input::new(None);
        let shared = input.shared.clone();
        let read = || {
            let mut r = Reader {
                shared: shared.clone(),
                last: None,
                device: Device::Radio,
            };
            let state = drone_core::State::new(
                &drone_params::DroneParams::from_toml(include_str!(
                    "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
                ))
                .unwrap(),
                glam::DVec3::ZERO,
                glam::DQuat::IDENTITY,
            );
            let channels = r.channels(&RcView {
                step: 0,
                time_s: 0.0,
                phase: drone_runtime::Phase::Flying,
                state: &state,
                fc: &drone_runtime::FcReport::default(),
            });
            (channels, r.device())
        };
        let channels = std::array::from_fn(|i| 1000 + 50 * i as u16);
        input.set_caller(Some(channels));
        assert_eq!(read(), (None, Device::Other), "aucune source au départ");
        input.set_source(DS_INPUT_CALLER).unwrap();
        // Clavier ou vol d'essai : jamais classé, sauf demande expresse.
        assert_eq!(read(), (Some(channels), Device::Other));
        input.set_source(DS_INPUT_TEST_RADIO).unwrap();
        assert_eq!(read(), (Some(channels), Device::Radio));
        input.set_source(DS_INPUT_CALLER).unwrap();
        input.set_caller(None);
        assert_eq!(read(), (None, Device::Other));
    }
}
