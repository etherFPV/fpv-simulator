//! Tracé d'un parcours et contrôle de jouabilité, pour un drone donné.
//!
//! Le contrôle lit la géométrie de collision générée et la fiche du drone. Il vaut pour la Terre,
//! sans vent. Calcul pur : ni fichier, ni horloge, ni thread ; même entrée, même rapport.

mod drone;
mod judge;
mod line;
mod module;
mod rules;
mod space;

pub use drone::{Drone, DroneRefused};
pub use judge::{Checked, check};
pub use line::{Line, Pass, Point};
pub use module::{ALLOWED_M, Gap, GapRefused, WhyRefused, module_gap};
pub use rules::{Class, RULES};
pub use space::{Hit, Kind, Space};
