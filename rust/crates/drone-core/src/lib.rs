//! Dynamique et capteurs du drone, en calcul pur : ni thread, ni horloge, ni entrée-sortie.
//!
//! Unités SI. Monde ENU (X est, Y nord, Z haut), corps FLU (X avant, Y gauche, Z haut),
//! quaternion corps vers monde. Mêmes entrées, mêmes sorties, au bit près sur une machine.
mod contact;
mod fields;
mod sensors;
mod state;
mod step;

pub use contact::{Impact, contact_points};
pub use drone_power::MachCurve;
pub use fields::Fields;
pub use sensors::{SensorFrame, SensorNoise, Sensors};
pub use state::{Environment, Inputs, State, World};
pub use step::{StepReport, step};

/// Durée d'un sous-pas ; quatre par paquet envoyé à Betaflight.
pub const SUBSTEP_S: f64 = 2.5e-4;
