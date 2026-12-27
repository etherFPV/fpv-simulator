use crate::CalcError;
use crate::solid::{Matrix, Piece, balance};
use drone_params::BoxShape;
use drone_spec::{Assembly, Kind, Misc, MiscPart, Part, PartId, Quantity, Src};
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

/// Masse par modèle de pièce. Quatre moteurs identiques ont la même erreur : elle s'ajoute,
/// elle ne se compense pas.
fn by_part(a: &Assembly) -> Result<BTreeMap<&PartId, Quantity>, CalcError> {
    let mut same: BTreeMap<&PartId, Quantity> = BTreeMap::new();
    for (_, part) in a.placed() {
        let m = part_mass(part)?;
        same.entry(&part.id).and_modify(|q| q.v += m.v).or_insert(m);
    }
    Ok(same)
}

/// « Câbles et divers » d'un modèle : masse publiée moins somme des pièces. À calculer une
/// fois, à la création du drone, puis à garder dans sa fiche.
pub fn misc(a: &Assembly) -> Result<Option<Misc>, CalcError> {
    let Some(published) = &a.sheet().published_mass else {
        return Ok(None);
    };
    let same = by_part(a)?;
    let parts: f64 = same.values().map(|q| q.v).sum();
    if parts > published.v {
        return Err(CalcError {
            what: "masse publiée".into(),
            reason: format!(
                "{:.4} kg, moins que la somme des pièces, {parts:.4} kg",
                published.v
            ),
        });
    }
    let line = |(id, q): (&PartId, Quantity)| MiscPart {
        part: id.clone(),
        error_kg: q.v * q.sigma,
    };
    Ok(Some(Misc {
        mass_kg: published.v - parts,
        parts: same.into_iter().map(line).collect(),
    }))
}

fn norm(errors: impl IntoIterator<Item = f64>) -> f64 {
    errors.into_iter().map(|e| e * e).sum::<f64>().sqrt()
}

/// Masse totale, et « câbles et divers » qu'elle comprend.
fn total(a: &Assembly) -> Result<(Quantity, Option<Quantity>), CalcError> {
    let same = by_part(a)?;
    let sheet = a.sheet();
    let (Some(misc), Some(published)) = (&sheet.misc, &sheet.published_mass) else {
        return Ok((Quantity::sum(same.into_values()), None));
    };
    let published = published.v * published.sigma;
    let line = Quantity {
        v: misc.mass_kg,
        src: Src::Suppose,
        sigma: norm(misc.parts.iter().map(|p| p.error_kg).chain([published]))
            / misc.mass_kg.max(f64::MIN_POSITIVE),
    };
    // Total = masse publiée + pièces montées − pièces d'origine : une pièce restée en place ne
    // compte plus, seules les pièces changées ajoutent leur erreur.
    let mut errors: BTreeMap<&PartId, f64> = BTreeMap::new();
    for (id, q) in &same {
        errors.insert(id, q.v * q.sigma);
    }
    for p in &misc.parts {
        *errors.entry(&p.part).or_default() -= p.error_kg;
    }
    let v = same.values().map(|q| q.v).sum::<f64>() + misc.mass_kg;
    let total = Quantity {
        v,
        src: Src::Suppose,
        sigma: norm(errors.into_values().chain([published])) / v,
    };
    Ok((total, Some(line)))
}

/// Masse, centre de gravité et inertie. « Câbles et divers » est réparti sur le châssis.
pub fn mass(a: &Assembly) -> Result<MassProps, CalcError> {
    let (total, misc) = total(a)?;
    let mut pieces = vec![];
    for (placed, part) in a.placed() {
        let extra = match part.kind {
            Kind::Frame => misc.map_or(0.0, |m| m.v),
            _ => 0.0,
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
