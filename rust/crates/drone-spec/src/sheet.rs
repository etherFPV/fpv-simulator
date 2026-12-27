use crate::{PartId, Result, SpecError, Value};
use serde::{Deserialize, Serialize};

/// Ordre de Betaflight, avec le côté de chaque moteur (avant, gauche).
pub const CORNERS: [&str; 4] = ["rear_right", "front_right", "rear_left", "front_left"];
/// Longueur du nom montré au joueur.
const MAX_NAME: usize = 64;
/// Une boîte de collision par pièce, 32 au plus dans `physics.toml`.
const MAX_PLACED: usize = 32;

/// Pièce posée. Rotations en degrés autour de x, puis y, puis z, axes fixes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placed {
    pub slot: String,
    pub part: PartId,
    pub pos_m: [f64; 3],
    pub rot_deg: [f64; 3],
}

/// Fiche de drone : les pièces et leur place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub schema: u32,
    pub name: String,
    /// Modèle d'origine.
    pub from: Option<String>,
    pub placed: Vec<Placed>,
    /// Masse publiée du modèle d'origine, batterie comprise. Ne change pas avec les pièces.
    pub published_mass: Option<Value>,
    /// « Câbles et divers » : masse publiée moins les pièces d'origine, gardée ensuite.
    pub misc_kg: f64,
    pub yaw_motors_reversed: bool,
}

impl Sheet {
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        let s: Self =
            serde_json::from_slice(bytes).map_err(|e| SpecError::new("drone", "JSON", e))?;
        s.check()?;
        Ok(s)
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("structure toujours représentable en JSON")
    }

    pub(crate) fn check(&self) -> Result<()> {
        let bad = |field: &str, reason: String| Err(SpecError::new("drone", field, reason));
        if self.schema != 1 {
            return bad("schema", format!("version {} inconnue", self.schema));
        }
        if self.name.trim().is_empty() || !content_id::is_line(&self.name, MAX_NAME) {
            let reason = format!("une ligne de 1 à {MAX_NAME} caractères attendue");
            return bad("name", reason);
        }
        if let Some(Err(e)) = self.from.as_deref().map(check_id) {
            return bad("from", e);
        }
        if let Some(m) = &self.published_mass {
            if let Err(e) = m.check(0.005, 50.0) {
                return bad("published_mass", e);
            }
            if m.source
                .as_ref()
                .is_some_and(|s| !content_id::is_line(s, 300))
            {
                return bad("published_mass", "ref : une ligne attendue".into());
            }
        }
        if !(0.0..=50.0).contains(&self.misc_kg) {
            return bad("misc_kg", format!("{} hors de [0 ; 50]", self.misc_kg));
        }
        if self.misc_kg > 0.0 && self.published_mass.is_none() {
            return bad("misc_kg", "sans masse publiée, rien ne le justifie".into());
        }
        if self.placed.len() > MAX_PLACED {
            return bad("placed", format!("plus de {MAX_PLACED} pièces"));
        }
        for p in &self.placed {
            let bad = |field: &str| Err(SpecError::new(&p.slot, field, "hors limites"));
            if !p.pos_m.iter().all(|v| v.abs() <= 1.0) {
                return bad("pos_m");
            }
            if !p.rot_deg.iter().all(|v| v.abs() <= 360.0) {
                return bad("rot_deg");
            }
        }
        Ok(())
    }
}

/// Nom de pièce ou de drone : comme `content-id`, et sans point.
pub fn check_id(text: &str) -> std::result::Result<(), String> {
    if text.contains('.') || content_id::check_part(text).is_err() {
        let rule = "1 à 64 caractères parmi a-z, 0-9, « - » et « _ », sans commencer par un signe";
        return Err(format!("« {text} » : {rule}"));
    }
    Ok(())
}
