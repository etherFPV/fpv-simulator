//! Document de carte et génération du décor et du parcours.
//!
//! Mètres, degrés, repère ENU ; l'origine est le coin sud-ouest de la carte. Calcul pur : ni
//! fichier, ni horloge. Le même document donne toujours les mêmes octets, d'où `libm` à
//! version figée pour les sinus.

mod build;
mod check;
mod document;
mod error;
mod objects;
mod shape;

pub use build::{Build, Quality, build};
pub use document::{
    Document, Element, Finish, Generator, Kind, Layer, Params, PassDirection, PassDoc, Profile,
    StartDoc, Track,
};
pub use error::{Code, MapError};

/// Version du générateur, écrite dans chaque document. À augmenter dès qu'un même document
/// donne d'autres octets : l'essai `reference_map_never_changes` le signale.
pub const ENGINE: &str = "1.0.0";
