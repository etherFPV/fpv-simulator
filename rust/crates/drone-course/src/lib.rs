//! Format `course.json` : départ, portiques et passages.
//!
//! Mètres, degrés, repère ENU (x est, y nord, z haut). Un azimut part de l'est
//! et tourne dans le sens antihoraire vu de dessus : 90 vise le nord.
//! Crate de calcul pur : ni fichier, ni horloge.

mod error;
mod gate;
mod validate;

pub use error::CourseError;
pub use gate::{Crossing, Gate, GateKind, PlaneCrossing, Side};

use serde::{Deserialize, Serialize};

/// Seule version lue et écrite.
pub const SCHEMA: u32 = 1;
/// Limites d'une carte, pour qu'un fichier reçu d'ailleurs ne bloque pas le jeu.
pub const MAX_GATES: usize = 1_000;
pub const MAX_PASSES: usize = 10_000;

/// Parcours d'une carte. Une carte de vol libre n'a ni portique ni passage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    /// Vaut toujours [`SCHEMA`].
    pub schema: u32,
    pub start: Start,
    pub gates: Vec<Gate>,
    /// Passages d'un tour, dans l'ordre. Un même objet peut servir plusieurs fois.
    pub passes: Vec<Pass>,
    /// Rang, dans `passes`, de la ligne de chronométrage. Zéro sans passage.
    pub finish: usize,
    /// Nombre de tours proposé ; celui du mode de jeu prime. Zéro déclare une carte de vol libre,
    /// sans passage : elle ne convient ni à une course ni à un contre-la-montre.
    pub default_laps: u32,
}

/// Point de départ, et de réapparition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub position_m: [f64; 3],
    pub azimuth_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pass {
    /// Identifiant de l'objet à franchir.
    pub gate: String,
    pub direction: Direction,
}

/// Sens de passage, écrit `1` ou `-1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "i8", into = "i8")]
pub enum Direction {
    /// Dans le sens de l'azimut du portique.
    Forward,
    Backward,
}

impl TryFrom<i8> for Direction {
    type Error = &'static str;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Forward),
            -1 => Ok(Self::Backward),
            _ => Err("direction : 1 ou -1 attendu"),
        }
    }
}

impl From<Direction> for i8 {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Forward => 1,
            Direction::Backward => -1,
        }
    }
}

impl Course {
    pub fn is_free_flight(&self) -> bool {
        self.default_laps == 0
    }

    /// Lit et contrôle un parcours. Un champ inconnu est refusé.
    pub fn from_json(text: &str) -> Result<Self, CourseError> {
        // La version d'abord : un schéma futur aura sans doute d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema: u32,
        }
        let json_error = |e: serde_json::Error| CourseError::Json(e.to_string());
        let probe: Probe = serde_json::from_str(text).map_err(json_error)?;
        if probe.schema != SCHEMA {
            return Err(CourseError::UnknownSchema(probe.schema));
        }
        let course: Self = serde_json::from_str(text).map_err(json_error)?;
        course.validate()?;
        Ok(course)
    }

    /// Écrit le parcours, après contrôle : JSON n'a pas de NaN.
    pub fn to_json(&self) -> Result<String, CourseError> {
        self.validate()?;
        let mut text =
            serde_json::to_string_pretty(self).map_err(|e| CourseError::Json(e.to_string()))?;
        text.push('\n');
        Ok(text)
    }

    /// Contrôle valeurs et références.
    pub fn validate(&self) -> Result<(), CourseError> {
        validate::validate(self)
    }

    /// Portique ou drapeau portant cet identifiant.
    pub fn gate(&self, id: &str) -> Option<&Gate> {
        self.gates.iter().find(|g| g.id == id)
    }
}

/// Empreinte de carte, sur les octets exacts des deux fichiers.
///
/// BLAKE3 de : longueur du `.dscol` (`u64` petit-boutiste), `.dscol`,
/// `course.json`. La longueur empêche deux découpages d'avoir la même empreinte.
pub fn map_hash(dscol: &[u8], course: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&(dscol.len() as u64).to_le_bytes());
    hasher.update(dscol);
    hasher.update(course);
    hasher.finalize().into()
}
