use crate::{Code, MapError, check};
use serde::{Deserialize, Serialize};

pub(crate) const SCHEMA: u32 = 1;

/// Carte décrite par son auteur. Un champ inconnu est refusé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub seed: u64,
    /// Version du générateur attendue : [`crate::ENGINE`].
    pub engine: String,
    /// Étendue vers l'est, puis vers le nord.
    pub size_m: [f64; 2],
    pub profile: Profile,
    pub layers: Vec<Layer>,
    pub course: Track,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Standard,
    Expert,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    #[serde(rename = "gen")]
    pub generator: Generator,
    #[serde(default)]
    pub params: Params,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Generator {
    #[serde(rename = "terrain.flat")]
    TerrainFlat,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// Altitude du sol.
    #[serde(default)]
    pub height_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub laps: u32,
    pub target_lap_s: f64,
    pub v_max_mps: f64,
    pub start: StartDoc,
    pub elements: Vec<Element>,
    pub passes: Vec<PassDoc>,
    /// Rang dans `passes`.
    pub finish: Finish,
}

pub type Finish = usize;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartDoc {
    pub xy_m: [f64; 2],
    pub yaw_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub id: String,
    pub kind: Kind,
    pub xy_m: [f64; 2],
    /// Hauteur du centre au-dessus du sol fini.
    pub center_height_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_height_m: Option<f64>,
    /// Sens de passage, depuis l'est, antihoraire vu de dessus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_deg: Option<f64>,
    /// Négatif vers le bas : -90 pour un plongeon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<drone_course::Side>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Gate,
    Flag,
    Hurdle,
    /// Guide le tracé, sans objet ni passage compté.
    Waypoint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassDoc {
    #[serde(rename = "use")]
    pub element: String,
    #[serde(default)]
    pub direction: PassDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PassDirection {
    #[default]
    Forward,
    Backward,
}

impl Document {
    /// Lit et contrôle un document.
    pub fn from_json(text: &str) -> Result<Self, MapError> {
        // La version d'abord : un schéma futur aura d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema_version: u32,
        }
        let json = |e: serde_json::Error| {
            MapError::new(Code::InvalidOp, "", format!("document illisible : {e}"))
        };
        let probe: Probe = serde_json::from_str(text).map_err(json)?;
        check::schema(probe.schema_version)?;
        let document: Self = serde_json::from_str(text).map_err(json)?;
        document.validate()?;
        Ok(document)
    }

    /// Écriture de référence : c'est elle qui est conservée et dont on prend l'empreinte.
    pub fn to_json(&self) -> Result<String, MapError> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self);
        let mut text = text.map_err(|e| MapError::new(Code::InvalidOp, "", e.to_string()))?;
        text.push('\n');
        Ok(text)
    }

    pub fn validate(&self) -> Result<(), MapError> {
        check::document(self)
    }
}
