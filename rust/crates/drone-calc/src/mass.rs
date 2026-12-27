use crate::CalcError;
use crate::solid::{Matrix, Piece, balance};
use drone_params::BoxShape;
use drone_spec::{Assembly, Kind, Part, PartId, Quantity, Src};
use std::collections::BTreeMap;

/// Écart dû aux volumes simples, pleins et homogènes. [Supposé]
const SHAPE_SIGMA: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassProps {
    pub mass: Quantity,
    /// « Câbles et divers », compris dans `mass`.
    pub misc: Option<Quantity>,
    pub cg_m: [f64; 3],
    /// Autour du centre de gravité.
    pub inertia_kg_m2: Matrix,
    pub inertia_src: Src,
    pub inertia_sigma: f64,
}

/// Masse d'une pièce : celle de sa fiche, sinon une règle pour la batterie, sinon un refus.
pub fn part_mass(p: &Part) -> Result<Quantity, CalcError> {
    let get = |name| p.params.get(name).map(|v| v.quantity());
    if let Some(m) = get("mass_kg") {
        return Ok(m);
    }
    match (p.kind, get("cells"), get("capacity_ah")) {
        (Kind::Battery, Some(n), Some(c)) => Ok(Quantity {
            // Conception, section 6, en grammes.
            v: (-1.4 + 2.6 * n.v + 23.1 * n.v * c.v) / 1000.0,
            src: Src::combine([n.src, c.src]),
            sigma: 0.15,
        }),
        _ => Err(CalcError {
            what: p.id.to_string(),
            reason: "mass_kg absente, et aucune règle ne la remplace".into(),
        }),
    }
}

/// Somme des pièces, sans « câbles et divers ».
fn parts_mass(a: &Assembly) -> Result<Quantity, CalcError> {
    // Quatre moteurs identiques ont la même erreur : elle s'ajoute, elle ne se compense pas.
    let mut same: BTreeMap<&PartId, Quantity> = BTreeMap::new();
    for (_, part) in a.placed() {
        let m = part_mass(part)?;
        same.entry(&part.id).and_modify(|q| q.v += m.v).or_insert(m);
    }
    Ok(Quantity::sum(same.into_values()))
}

/// « Câbles et divers » d'un modèle : masse publiée moins somme des pièces. À calculer une
/// fois, à la création du drone, puis à garder dans sa fiche.
pub fn misc(a: &Assembly) -> Result<f64, CalcError> {
    let Some(published) = &a.sheet().published_mass else {
        return Ok(0.0);
    };
    let parts = parts_mass(a)?.v;
    if parts > published.v {
        return Err(CalcError {
            what: "masse publiée".into(),
            reason: format!(
                "{:.4} kg, moins que la somme des pièces, {parts:.4} kg",
                published.v
            ),
        });
    }
    Ok(published.v - parts)
}

/// Masse, centre de gravité et inertie. « Câbles et divers » est réparti sur le châssis.
pub fn mass(a: &Assembly) -> Result<MassProps, CalcError> {
    let sheet = a.sheet();
    let mut total = parts_mass(a)?;
    let mut misc = None;
    if let Some(published) = sheet
        .published_mass
        .as_ref()
        .filter(|_| sheet.misc_kg > 0.0)
    {
        let error = (published.v * published.sigma).hypot(total.v * total.sigma);
        let q = Quantity {
            v: sheet.misc_kg,
            src: Src::Suppose,
            sigma: error / sheet.misc_kg,
        };
        total = Quantity::sum([total, q]);
        misc = Some(q);
    }
    let mut pieces = vec![];
    for (placed, part) in a.placed() {
        let extra = if part.kind == Kind::Frame {
            sheet.misc_kg
        } else {
            0.0
        };
        pieces.push(Piece {
            mass_kg: part_mass(part)?.v + extra,
            shape: part.shape,
            pos_m: placed.pos_m,
            rot_deg: placed.rot_deg,
        });
    }
    let (cg_m, inertia_kg_m2) = balance(&pieces);
    Ok(MassProps {
        mass: total,
        misc,
        cg_m,
        inertia_kg_m2,
        inertia_src: Src::combine([total.src]),
        inertia_sigma: SHAPE_SIGMA.hypot(total.sigma),
    })
}

/// Boîtes de collision, vues du centre de gravité : une par pièce qui dépasse des autres.
/// Les hélices n'en ont pas : le noyau leur donne un cylindre.
pub fn boxes(a: &Assembly, cg_m: [f64; 3]) -> Vec<BoxShape> {
    let mut all: Vec<BoxShape> = vec![];
    for (placed, part) in a.placed().filter(|(_, p)| p.kind != Kind::Prop) {
        let piece = Piece {
            mass_kg: 0.0,
            shape: part.shape,
            pos_m: placed.pos_m,
            rot_deg: placed.rot_deg,
        };
        let new = BoxShape {
            pos_m: std::array::from_fn(|k| placed.pos_m[k] - cg_m[k]),
            half_m: piece.half_extent(),
        };
        if !all.iter().any(|b| inside(&new, b)) {
            all.retain(|b| !inside(b, &new));
            all.push(new);
        }
    }
    all
}

fn inside(small: &BoxShape, big: &BoxShape) -> bool {
    (0..3).all(|k| (small.pos_m[k] - big.pos_m[k]).abs() + small.half_m[k] <= big.half_m[k] + 1e-12)
}
