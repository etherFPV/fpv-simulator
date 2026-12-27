//! Météo : vent moyen, turbulence, rafales et air, en calcul pur. Ni thread, ni horloge, ni
//! entrée-sortie, ni allocation en vol. Unités SI, repère ENU.
mod air;
mod field;
mod mean;
mod scenario;

pub use air::{AirSample, air};
pub use scenario::{Scenario, ScenarioError, Sun, wind_vector};

/// Vent météo le plus fort, en m/s [supposé]. Le noyau de vol accepte le double.
pub const MAX_WIND_MPS: f64 = 25.0;
