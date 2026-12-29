//! Boucle de simulation à 1 kHz, session de vol et journal.
//!
//! - [`Sim`] calcule un pas de 1 ms sans thread ni horloge : ses entrées suffisent à tout rejouer.
//! - [`Recorder`] écrit ces entrées, [`Replay`] les rejoue à l'identique.
//! - [`catalog`] transforme un identifiant en contenu contrôlé, avant le vol.
//! - [`GameSetup`] choisit un mode de jeu ou une leçon ; ses règles suivent chaque pas sans toucher au vol.
//! - [`chase`] prépare une poursuite depuis le tracé d'une carte.
//! - [`ProfileSetup`] dit où garder les records ; un thread à part les écrit.
//! - [`Umpire`] juge chaque pas d'une partie à plusieurs, dans la boucle.
//! - [`Session`] l'exécute en temps réel avec Betaflight.

pub mod catalog;
pub mod chase;
mod game;
mod gates;
mod journal;
mod planet;
mod pose;
mod records;
mod session;
mod sim;
mod stats;
mod watch;

pub use drone_damage::{Change, Level, MAX_CHANGES, Part, Verdict};
pub use drone_profile::{Best, Ghost, Labels, ProfileError, Record, Tries};
pub use drone_rules::{
    ChaseEnd, ChaseLevel, ChaseSetup, ChaseView, Device, Flight, FlightMode, GameError, GameEvent,
    GameView, Kind, Lesson, LessonEvent, LessonStep, LessonView, Mode, Outcome, Pilot, Place,
    Reasons, SMALL_M, Shape, Text, Timed, Zone,
};
pub use game::{GameSetup, Play, body};
pub use journal::{Header, Recorder, Replay, ReplayError, Writer};
pub use planet::{WrongWorld, check_air, environment};
pub use pose::{HISTORY, PoseSample, interpolate};
pub use records::{
    BestTimes, Choice, Note, ProfileSetup, RecordNews, RecordView, Saving, best_times,
    has_other_map, progress,
};
pub use session::{
    Event, EventKind, Orders, RcSource, RcView, Session, SessionConfig, Snapshot, Start, Umpire,
};
pub use sim::{
    CHECKPOINT_WORDS, Checkpoint, DamageRefused, EnvironmentRefused, MAX_LASER, Phase, Pose, Sim,
    SimCommand, SimConfig, TickInput, TickOutput,
};
pub use stats::Stats;
pub use watch::FcReport;
pub use weather::Weather;

/// Indice de la voie d'armement (AUX1).
pub const ARM_CHANNEL: usize = 4;
