//! Règles des modes de jeu : course et vol libre. Calcul pur, appelé après chaque pas de 1 ms :
//! ni horloge, ni fichier, ni thread, ni allocation dans [`Game::step`]. Mètres, secondes, ENU ;
//! temps de jeu en nanosecondes.
mod game;
mod mode;
mod race;
mod zone;

pub use game::{
    Body, Device, Events, Flight, Game, GameError, GameEvent, GameView, Pilot, Reasons, Request,
    Tick, Timed,
};
pub use mode::{Best, Kind, Mode, ModeError};
pub use zone::{Place, Zone};
