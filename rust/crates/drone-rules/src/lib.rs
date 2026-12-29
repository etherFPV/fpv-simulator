//! Règles des modes de jeu : course, vol libre, leçons, poursuite et duel. Calcul pur, appelé après chaque pas de 1 ms :
//! ni horloge, ni fichier, ni thread, ni allocation dans [`Game::step`]. Mètres, secondes, ENU ;
//! temps de jeu en nanosecondes.
mod attempt;
mod chase;
mod contest;
mod duel;
mod game;
mod lead;
mod lesson;
mod measure;
mod mode;
mod race;
mod zone;

pub use attempt::{LessonEvent, LessonView, Outcome, Return};
pub use chase::{BadChase, ChaseEnd, ChaseLevel, ChaseSetup, ChaseView, Spot};
pub use contest::{Contest, LAST_CALL_NS, Standing};
pub use duel::{
    Cone, Duel, DuelDrone, DuelEnd, DuelEvent, DuelEvents, DuelMode, DuelView, Idle, RELOAD_NS,
    REPAIR_NS, SEATS, SeatView, Stand, TOUCHES,
};
pub use game::{
    Body, Device, Events, Flight, Game, GameError, GameEvent, GameView, Pilot, Reasons, Request,
    SMALL_M, TAKEOFF_NS, Tick, Timed,
};
pub use lead::{Dot, Lead, Motion, Route};
pub use lesson::{
    Advice, Condition, FlightMode, Lesson, LessonStep, LessonZone, Measure, Shape, Text,
};
pub use mode::{Best, Kind, Mode, ModeError};
pub use zone::{Place, Zone};
