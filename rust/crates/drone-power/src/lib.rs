//! Équations moteur, hélice et batterie, en calcul pur.
//!
//! Partagées par le simulateur et l'atelier de drones : les deux donnent les mêmes chiffres.
mod battery;
mod rotor;

pub use battery::{BatteryAlert, BatteryState, Bus, solve_bus};
pub use rotor::{Air, Loads, MachCurve, advance_omega, esc_current, loads};
