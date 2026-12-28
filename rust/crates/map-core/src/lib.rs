//! Document de carte et génération du décor et du parcours.
//!
//! Mètres, degrés, repère ENU ; l'origine est le coin sud-ouest de la carte. Calcul pur : ni
//! fichier, ni horloge. Le même document donne toujours les mêmes octets, d'où `libm` à
//! version figée pour les sinus.

mod bando;
mod build;
mod cable;
mod check;
pub mod curve;
mod document;
mod edit;
mod entries;
mod error;
mod forest;
mod furniture;
mod interior;
mod layout;
mod objects;
mod overrides;
mod ranges;
mod shape;
mod terrain;
mod tops;

pub use build::{Build, Listed, Passage, Quality, build, confirm_overrides, list_objects};
pub use document::{
    BandoParams, CableParams, Collapse, Corner, Document, Element, Finish, FlatParams,
    ForestParams, InteriorParams, Kind, Layer, LayerContent, NoiseParams, Op, Override,
    PassDirection, PassDoc, PieceMaterial, Profile, Room, Shaft, SolidBranches, StartDoc, Track,
    Walls, WindowSize,
};
pub use edit::{EditOp, apply, check_locks, op_schema};
pub use entries::{entries, named_path};
pub use error::{Code, MapError};
pub use layout::{NET, TREES};
pub use overrides::Conflict;
pub use ranges::{Range, ranges};
pub use shape::Opening;

/// Version du générateur, écrite dans chaque document. À augmenter dès qu'un même document
/// donne d'autres octets : l'essai `reference_map_never_changes` le signale.
pub const ENGINE: &str = "1.2.0";
