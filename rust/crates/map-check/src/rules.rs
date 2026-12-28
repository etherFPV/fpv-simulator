//! Seuils du contrôle. Aucun n'est mesuré : tous viennent des documents de conception, qui les
//! donnent « à caler ».
use map_core::Profile;

/// Version des règles et des seuils, écrite dans chaque rapport.
pub const RULES: &str = "1.3.0";

/// Catégorie de drone, d'après sa taille réelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Jusqu'à 6 cm du centre au point le plus éloigné. Conception de l'intérieur, section 5.4.
    Whoop65,
    /// Jusqu'à 18 cm. Conception du générateur de cartes, section 7.
    FiveInch,
}

/// Longueurs en mètres, vitesses en m/s, accélérations ressenties en g.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub opening: f64,
    pub clearance: f64,
    pub in_passage: f64,
    pub ground: f64,
    /// Le plafond suit la marge au sol, au lieu de la marge aux obstacles.
    pub ceiling_as_ground: bool,
    pub felt: f64,
    pub felt_figure: f64,
    pub slowest: f64,
    pub slowest_figure: f64,
    /// Vitesse à ne pas dépasser, en plus de celles du document et du drone.
    pub fastest: f64,
    pub start_free: f64,
    /// Zone où la marge est réduite, avant et après un passage.
    pub zone: f64,
}

/// Le portique suivant doit se voir ce temps avant le passage ; au profil standard, un simple
/// avertissement s'il apparaît seulement entre les deux.
pub const SEEN_BEFORE_S: f64 = 1.0;
pub const SEEN_BEFORE_EXPERT_S: f64 = 0.6;
/// Cosinus du demi-angle du champ de vision, 120° au total.
pub const VIEW_COS: f64 = 0.5;
pub const DURATION_SHARE: f64 = 0.1;
pub const CABLE_M: f64 = 3.0;
/// Demi-tour complet du drone, départ et arrêt compris : 533 °/s, réglages publiés du 5 pouces de
/// référence, et 40 ms pour lancer puis arrêter la rotation, calculées avec les trois fiches.
/// Le même pour tous les drones [supposé].
pub const PIVOT_S: f64 = 0.38;
/// Écart de hauteur admis sur le sol du départ [supposé].
pub const FLAT_M: f64 = 0.05;

impl Class {
    /// `None` : trop grand pour les seuils connus.
    pub fn of(radius_m: f64) -> Option<Self> {
        match radius_m {
            r if r <= 0.06 => Some(Self::Whoop65),
            r if r <= 0.18 => Some(Self::FiveInch),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Whoop65 => "whoop65",
            Self::FiveInch => "5in",
        }
    }

    pub fn limits(self, profile: Profile) -> Limits {
        let expert = profile == Profile::Expert;
        let pick = |standard, hard| if expert { hard } else { standard };
        match self {
            Self::FiveInch => Limits {
                opening: pick(1.5, 0.9),
                clearance: pick(0.8, 0.4),
                in_passage: pick(0.3, 0.2),
                ground: pick(0.3, 0.2),
                ceiling_as_ground: false,
                felt: pick(2.0, 5.0),
                felt_figure: pick(3.0, 5.0),
                slowest: 5.0,
                slowest_figure: 3.0,
                fastest: f64::INFINITY,
                start_free: 2.0,
                zone: 1.0,
            },
            Self::Whoop65 => Limits {
                opening: pick(0.40, 0.25),
                clearance: pick(0.15, 0.08),
                in_passage: pick(0.10, 0.05),
                ground: pick(0.10, 0.05),
                ceiling_as_ground: true,
                felt: pick(2.0, 3.0),
                felt_figure: pick(2.0, 3.0),
                slowest: 1.0,
                slowest_figure: 1.0,
                fastest: pick(5.0, 8.0),
                start_free: 0.3,
                zone: 0.25,
            },
        }
    }
}
