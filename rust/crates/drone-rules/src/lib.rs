//! Règles des modes de jeu : course, vol libre et leçons. Calcul pur, appelé après chaque pas de 1 ms :
//! ni horloge, ni fichier, ni thread, ni allocation dans [`Game::step`]. Mètres, secondes, ENU ;
//! temps de jeu en nanosecondes.
mod attempt;
mod contest;
mod game;
mod lesson;
mod measure;
mod mode;
mod race;
mod zone;

pub use attempt::{LessonEvent, LessonView, Outcome};
pub use contest::{Contest, LAST_CALL_NS, Standing};
pub use game::{
    Body, Device, Events, Flight, Game, GameError, GameEvent, GameView, Pilot, Reasons, Request,
    TAKEOFF_NS, Tick, Timed,
};
pub use lesson::{
    Advice, Condition, FlightMode, Lesson, LessonStep, LessonZone, Measure, Shape, Text,
};
pub use mode::{Best, Kind, Mode, ModeError};
pub use zone::{Place, Zone};
