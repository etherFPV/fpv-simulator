use serde::{Deserialize, Serialize};

/// Provenance, de la plus sûre à la plus faible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Src {
    PublieMesure,
    Fabricant,
    Calcule,
    ACaler,
    Suppose,
}

impl Src {
    /// Provenance d'un calcul : la plus faible de ses entrées, et « calculé » au mieux.
    pub fn combine(inputs: impl IntoIterator<Item = Self>) -> Self {
        inputs.into_iter().fold(Self::Calcule, Self::max)
    }

    /// Nom écrit dans les fiches.
    pub fn name(self) -> &'static str {
        match self {
            Self::PublieMesure => "publie_mesure",
            Self::Fabricant => "fabricant",
            Self::Calcule => "calcule",
            Self::ACaler => "a_caler",
            Self::Suppose => "suppose",
        }
    }
}

/// Valeur avec sa provenance. `sigma` : écart-type relatif.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Quantity {
    pub v: f64,
    pub src: Src,
    pub sigma: f64,
}

impl Quantity {
    /// Somme de valeurs aux erreurs indépendantes.
    pub fn sum(terms: impl IntoIterator<Item = Self>) -> Self {
        let (mut v, mut variance, mut src) = (0.0, 0.0, Src::Calcule);
        for t in terms {
            v += t.v;
            variance += (t.v * t.sigma).powi(2);
            src = Src::combine([src, t.src]);
        }
        let sigma = if v == 0.0 { 0.0 } else { variance.sqrt() / v };
        Self { v, src, sigma }
    }
}

/// Valeur écrite dans une fiche.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    pub v: f64,
    pub src: Src,
    pub sigma: f64,
    /// Clé de `sources` dans une pièce ; texte libre dans une fiche de drone.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Value {
    pub fn quantity(&self) -> Quantity {
        Quantity {
            v: self.v,
            src: self.src,
            sigma: self.sigma,
        }
    }

    /// Raison d'un refus. `min` et `max` sont admis.
    pub(crate) fn check(&self, min: f64, max: f64) -> Result<(), String> {
        if !(min..=max).contains(&self.v) {
            return Err(format!("{} hors de [{min} ; {max}]", self.v));
        }
        if !(0.0..=10.0).contains(&self.sigma) {
            return Err(format!("sigma {} hors de [0 ; 10]", self.sigma));
        }
        if self.source.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err("ref vide".into());
        }
        if self.source.is_none() && self.src <= Src::Fabricant {
            return Err(format!("« {} » demande une source, ref", self.src.name()));
        }
        Ok(())
    }
}
