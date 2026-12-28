//! Rapport de contrôle d'un parcours, écrit dans `validation.json`.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Le parcours est refusé.
    Error,
    Warning,
}

/// Règle en cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// Retouche non appliquée : le décor contrôlé n'est pas celui que l'auteur a voulu.
    Override,
    /// Aucun passage à contrôler.
    Empty,
    /// Tracé trop long pour être contrôlé.
    Length,
    /// Ouverture trop petite.
    Opening,
    /// Marge aux obstacles, hors passage.
    Clearance,
    /// Marge dans un portique ou une ouverture.
    PassageClearance,
    GroundClearance,
    /// Portique qui en traverse un autre.
    Overlap,
    /// Portique traversé par le tracé en dehors de ses passages prévus : une faute en vol.
    Unplanned,
    /// Deux passages qui se suivent au même endroit.
    Spacing,
    /// Virage impossible sans trop ralentir.
    Turn,
    /// Portique caché par un obstacle.
    Hidden,
    /// Portique hors du champ de vision.
    OutOfView,
    /// Sol du départ ni plat ni présent.
    StartGround,
    /// Obstacle trop près du départ.
    StartSpace,
    /// Durée estimée loin de la durée demandée.
    Duration,
    /// Câble près du tracé.
    Cable,
    /// Tracé qui sort de la carte.
    OutsideMap,
    /// Retournement trop bref pour ce drone, sans la place de s'écarter.
    Pivot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    pub check: Check,
    pub level: Level,
    /// Clé de l'objet en cause, comme `course/g01` ou `hangar/e0/t1_0/sud`.
    pub object: String,
    pub position_m: [f64; 3],
    pub measured: f64,
    pub allowed: f64,
    /// Unité des deux valeurs.
    pub unit: String,
    pub message: String,
}

/// Drone pour lequel le parcours a été contrôlé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedDrone {
    pub id: String,
    /// Catégorie de seuils.
    pub class: String,
    pub params_blake3: String,
    pub radius_m: f64,
    /// Accélération ressentie la plus forte utilisée pour le tracé, en g.
    pub felt_max_g: f64,
    pub speed_max_mps: f64,
    /// Fiche calée sur de vrais vols.
    pub calibrated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// Version des règles et des seuils.
    pub rules: String,
    /// Empreinte de la carte contrôlée, comme dans le manifeste. Elle évite une erreur, pas une
    /// fraude : sans signature, un faux rapport complet reste possible.
    pub map_hash: String,
    pub profile: String,
    pub drone: CheckedDrone,
    /// Ce que le contrôle suppose : monde, vent.
    pub conditions: String,
    /// Carte de vol libre : seuls le départ et les portiques sont contrôlés, aucun parcours.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free_flight: bool,
    /// Longueur et durée d'un tour, estimées. Zéro en vol libre.
    pub lap_m: f64,
    pub lap_s: f64,
    /// Les erreurs d'abord.
    pub problems: Vec<Problem>,
    /// Problèmes non listés, faute de place.
    pub omitted: u32,
}

impl Report {
    /// Ce qu'on peut dire de la carte, sans promettre un parcours en vol libre.
    pub fn verdict(&self) -> &'static str {
        match (self.passed(), self.free_flight) {
            (true, false) => "parcours contrôlé",
            (false, false) => "parcours refusé",
            (true, true) => "carte contrôlée pour le vol libre",
            (false, true) => "carte refusée pour le vol libre",
        }
    }

    /// Vrai si la carte a passé tout le contrôle. Un oubli faute de place ne cache rien : les
    /// erreurs viennent d'abord.
    pub fn passed(&self) -> bool {
        self.problems.iter().all(|p| p.level != Level::Error)
    }
}
