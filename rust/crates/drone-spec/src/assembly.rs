use crate::{CORNERS, Kind, Part, PartId, Placed, Result, Sheet, SpecError};
use std::collections::BTreeMap;

/// Écart admis entre l'axe d'une hélice et celui de son moteur.
const AXIS_M: f64 = 1e-6;

/// Fiche et pièces réunies ; son empreinte couvre aussi le contenu des pièces.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    sheet: Sheet,
    parts: BTreeMap<PartId, Part>,
}

impl Assembly {
    pub fn new(mut sheet: Sheet, find: impl Fn(&PartId) -> Option<Part>) -> Result<Self> {
        sheet.check()?;
        // L'ordre d'écriture ne change ni le calcul ni l'empreinte.
        sheet.placed.sort_by(|a, b| a.slot.cmp(&b.slot));
        let mut parts = BTreeMap::new();
        for (i, p) in sheet.placed.iter().enumerate() {
            if i > 0 && sheet.placed[i - 1].slot == p.slot {
                return Err(SpecError::new(&p.slot, "slot", "emplacement répété"));
            }
            if slot_kind(&p.slot) != Some(p.part.kind()) {
                let reason = format!("« {} » ne va pas à cet emplacement", p.part);
                return Err(SpecError::new(&p.slot, "part", reason));
            }
            if !parts.contains_key(&p.part) {
                let part = find(&p.part).ok_or_else(|| {
                    let reason = format!("« {} » absente du catalogue", p.part);
                    SpecError::new(&p.slot, "part", reason)
                })?;
                parts.insert(p.part.clone(), part);
            }
        }
        let a = Self { sheet, parts };
        for slot in ["frame", "battery", "esc", "fc", "camera"] {
            a.need(slot)?;
        }
        let mut middle = [0.0; 2];
        for corner in CORNERS {
            let motor = a.need(&format!("motor.{corner}"))?.pos_m;
            middle = std::array::from_fn(|k| middle[k] + motor[k] / 4.0);
        }
        for corner in CORNERS {
            let slot = format!("motor.{corner}");
            let motor = a.need(&slot)?.pos_m;
            // Un côté inversé ferait un drone qui se retourne au décollage.
            let front = motor[0] > middle[0];
            let left = motor[1] > middle[1];
            let level = motor[0] == middle[0] || motor[1] == middle[1];
            if level || front != corner.starts_with("front") || left != corner.ends_with("left") {
                return Err(SpecError::new(
                    slot,
                    "pos_m",
                    "position contraire au nom du coin",
                ));
            }
            let slot = format!("prop.{corner}");
            let prop = a.need(&slot)?.pos_m;
            if (0..2).any(|k| (motor[k] - prop[k]).abs() > AXIS_M) {
                return Err(SpecError::new(slot, "pos_m", "hélice à côté de son moteur"));
            }
        }
        Ok(a)
    }

    fn need(&self, slot: &str) -> Result<&Placed> {
        let found = self.sheet.placed.iter().find(|p| p.slot == slot);
        found.ok_or_else(|| SpecError::new(slot, "slot", "emplacement vide"))
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Pièces posées, par ordre d'emplacement.
    pub fn placed(&self) -> impl Iterator<Item = (&Placed, &Part)> {
        self.sheet.placed.iter().map(|p| (p, &self.parts[&p.part]))
    }

    pub fn hash(&self) -> [u8; 32] {
        let all = (&self.sheet, self.parts.values().collect::<Vec<_>>());
        let bytes = serde_json::to_vec(&all).expect("structure toujours représentable en JSON");
        *blake3::hash(&bytes).as_bytes()
    }
}

/// Genre de pièce attendu. Seules les charges peuvent être plusieurs : `payload.<nom>`.
fn slot_kind(slot: &str) -> Option<Kind> {
    let (kind, place) = match slot.split_once('.') {
        Some((kind, place)) => (Kind::from_name(kind)?, Some(place)),
        None => (Kind::from_name(slot)?, None),
    };
    let fits = match (kind, place) {
        (Kind::Motor | Kind::Prop, place) => place.is_some_and(|p| CORNERS.contains(&p)),
        (Kind::Payload, Some(name)) => crate::check_id(name).is_ok(),
        (_, place) => place.is_none(),
    };
    fits.then_some(kind)
}
