//! Dynamique et capteurs du drone, en calcul pur : ni thread, ni horloge, ni entrée-sortie.
//!
//! Unités SI. Monde ENU (X est, Y nord, Z haut), corps FLU (X avant, Y gauche, Z haut),
//! quaternion corps vers monde. Mêmes entrées, mêmes sorties, au bit près sur une machine.
mod collide;
mod contact;
mod fault;
mod fields;
mod nearby;
mod part;
mod person;
mod piece;
mod sensors;
mod state;
mod step;
mod sweep;
#[cfg(test)]
mod test_util;
mod touch;
mod world;

pub use contact::{Impact, Touch, Touches, contact_points};
pub use drone_power::MachCurve;
pub use fault::{Faults, RotorFault, brake_rotor};
pub use fields::Fields;
pub use person::PERSON_ID;
pub use sensors::{SensorFrame, SensorNoise, Sensors};
pub use state::{Environment, Inputs, State};
pub use step::{StepReport, step, step_faulty, step_touching};
pub use world::{World, WorldError};

/// Durée d'un sous-pas ; quatre par paquet envoyé à Betaflight.
pub const SUBSTEP_S: f64 = 2.5e-4;

/// Version de la physique, écrite dans chaque journal de vol. À augmenter ici :
/// - **majeur** : une même fiche et les mêmes entrées donnent un autre vol ; les records ne sont
///   plus comparables ;
/// - **mineur** : ajout neutre par défaut.
///
/// Elle couvre aussi `drone-power`, `drone-damage` et l'ordre des calculs de `drone-runtime`.
/// Une fiche modifiée ne la change pas : elle a sa propre empreinte.
pub const PHYSICS_VERSION: &str = "2.0.0";
