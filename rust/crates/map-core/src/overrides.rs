//! Retouches du décor, appliquées après leur couche.
use crate::document::{Op, Override};
use crate::forest::top_of;
use crate::layout::{Object, Placed, mm};
use crate::shape;
use std::collections::BTreeMap;

/// Retouche gardée mais non appliquée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub id: String,
    pub target: String,
    pub reason: &'static str,
}

/// Couche d'une clé d'objet.
pub fn layer_of(target: &str) -> &str {
    target.split('/').next().unwrap_or(target)
}

/// `list` : retouches de cette couche, dans l'ordre du document.
pub fn apply<'a>(placed: &mut Placed, list: impl Iterator<Item = &'a Override>) -> Vec<Conflict> {
    // L'empreinte attendue est celle de l'objet généré, avant toute retouche.
    let print = |(key, object): (&String, &Object)| (key.clone(), object.fingerprint());
    let original: BTreeMap<_, _> = placed.objects.iter().map(print).collect();
    let mut conflicts = vec![];
    for o in list {
        if let Err(reason) = one(placed, o, original.get(&o.target)) {
            conflicts.push(conflict(o, reason));
        }
    }
    conflicts
}

pub fn conflict(o: &Override, reason: &'static str) -> Conflict {
    Conflict {
        id: o.id.clone(),
        target: o.target.clone(),
        reason,
    }
}

fn one(placed: &mut Placed, o: &Override, original: Option<&String>) -> Result<(), &'static str> {
    let piece = || {
        let size = o.size_m.unwrap_or([1.0; 3]);
        shape::wall(size, o.opening.as_ref(), o.material.rank())
    };
    let offset = o.offset_m.unwrap_or_default();
    let yaw = o.yaw_deg.unwrap_or_default();
    if o.op == Op::Add {
        // Même retiré : une retouche de l'objet d'origine agirait sur la pièce ajoutée.
        if original.is_some() || placed.objects.contains_key(&o.target) {
            return Err("un objet porte déjà ce nom");
        }
        let object = Object::mesh(piece(), offset.map(mm), yaw).open(o.opening);
        placed.objects.insert(o.target.clone(), object);
        return Ok(());
    }
    if original.is_none() {
        return Err("cet objet n'existe plus");
    }
    if o.expect.as_ref() != original {
        return Err("cet objet a changé depuis la retouche");
    }
    let Some(object) = placed.objects.get_mut(&o.target) else {
        return Err("une autre retouche a retiré cet objet");
    };
    // La suite d'un tronc ne reste pas en l'air sans lui.
    let top = top_of(&o.target);
    match o.op {
        Op::Remove => {
            placed.objects.remove(&o.target);
            placed.objects.remove(&top);
        }
        Op::Move => {
            // Décalage dans les axes de la couche : il suit le bâtiment quand on le tourne.
            let shift = |object: &mut Object| {
                object.at = [0, 1, 2].map(|k| mm(object.at[k] + offset[k]));
                object.yaw_deg += yaw;
            };
            shift(object);
            if let Some(top) = placed.objects.get_mut(&top) {
                shift(top);
            }
        }
        Op::Replace | Op::Add => {
            *object = Object::mesh(piece(), object.at, object.yaw_deg).open(o.opening);
            placed.objects.remove(&top);
        }
    }
    Ok(())
}
