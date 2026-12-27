//! Boucle de simulation à 1 kHz, session de vol et journal.
//!
//! - [`Sim`] calcule un pas de 1 ms sans thread ni horloge : ses entrées suffisent à tout rejouer.
//! - [`Recorder`] écrit ces entrées, [`Replay`] les rejoue à l'identique.
//! - [`catalog`] transforme un identifiant en contenu contrôlé, avant le vol.
//! - [`Session`] l'exécute en temps réel avec Betaflight.

pub mod catalog;
mod gates;
mod journal;
mod pose;
mod session;
mod sim;
mod stats;
mod watch;

pub use drone_damage::{Change, Level, MAX_CHANGES, Part};
pub use journal::{Header, Recorder, Replay, ReplayError, Writer};
pub use pose::{HISTORY, PoseSample, interpolate};
pub use session::{Event, EventKind, RcSource, RcView, Session, SessionConfig, Snapshot};
pub use sim::{
    CHECKPOINT_WORDS, Checkpoint, DamageRefused, EnvironmentRefused, Phase, Pose, Sim, SimCommand,
    SimConfig, TickInput, TickOutput,
};
pub use stats::Stats;
pub use watch::FcReport;
pub use weather::Weather;

/// Indice de la voie d'armement (AUX1).
pub const ARM_CHANNEL: usize = 4;
