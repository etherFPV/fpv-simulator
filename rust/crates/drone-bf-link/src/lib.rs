//! Liaison avec Betaflight SITL, programme séparé (GPL-3.0) : jamais lié ni copié ici.
//!
//! - [`SitlProcess`] : lancer, surveiller, relancer et arrêter le programme.
//! - [`SitlLink`] : échanges UDP à 1 kHz, sans attente ni allocation.
//! - [`Network`] : ports de Betaflight sur la machine, ou dans un réseau à part ; un relais y rend
//!   alors 5761 à cet ordinateur.
//! - [`MspClient`] : état, blocages d'armement et réglages, hors du thread de simulation.
//! - [`TuningState`] : lire et appliquer les réglages du pilote, sans vol en cours.
//!
//! Protocole : section 9 de la conception du noyau de vol.

mod eeprom;
mod error;
mod link;
mod msp;
mod orphan;
mod packets;
mod priority;
mod process;
mod quiet_start;
mod rates;
mod relay;
mod required;
mod space;
mod status;
mod tuning;
mod web;

pub use eeprom::{
    EepromDefect, EepromStore, EepromVersion, KEPT_VERSIONS, Prepared, Saved, VersionReason,
};
pub use error::{LinkError, MspError};
pub use link::{LinkStats, SitlLink};
pub use msp::{CONFIGURATOR_PORT, GAME_PORT, MspClient};
pub use priority::{Priority, priority_of, raise_current_thread};
pub use process::{SitlPaths, SitlProcess, SitlState};
pub use rates::{AxisRates, Preset, Rates, RatesType};
pub use required::{Required, SettingProblem};
pub use space::{Network, Space, exposed_ports, isolate, spawn};
pub use status::{ArmingBlocks, Attitude, FcStatus, ModeRange, mode};
pub use tuning::{AngleSwitch, ThrottleLimit, Tuning, TuningError, TuningState};

/// Mesures simulées, en repère corps FLU et monde ENU, unités SI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fdm {
    /// Temps simulé. S'il recule, Betaflight ignore le paquet.
    pub time_s: f64,
    /// Vitesse de rotation, rad/s, corps.
    pub gyro: [f64; 3],
    /// Force spécifique, m/s², corps : (0, 0, +9,80665) au repos.
    pub specific_force: [f64; 3],
    /// Quaternion corps vers monde, w en premier.
    pub attitude_wxyz: [f64; 4],
    /// Vitesse, m/s, monde.
    pub velocity: [f64; 3],
    /// Position, m, monde.
    pub position: [f64; 3],
}

impl Fdm {
    pub fn is_finite(&self) -> bool {
        let vectors = [self.gyro, self.specific_force, self.velocity, self.position];
        let mut values = vectors.iter().flatten().chain(&self.attitude_wxyz);
        self.time_s.is_finite() && values.all(|v| v.is_finite())
    }
}

/// Contrôleur de vol vu par la boucle de simulation. Remplaçable par un faux dans les tests.
pub trait FlightController {
    fn send_fdm(&mut self, fdm: &Fdm);
    /// Voies en µs, ordre AETR puis auxiliaires.
    fn send_rc(&mut self, time_s: f64, channels_us: &[u16; 16]);
    /// Dernière commande reçue depuis l'appel précédent, sans attendre. De 0 à 1, ordre :
    /// arrière droit, avant droit, arrière gauche, avant gauche.
    fn poll_motors(&mut self) -> Option<[f32; 4]>;
}
