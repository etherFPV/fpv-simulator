//! Petites opérations sur un document, appliquées toutes ou aucune.
use crate::document::{Document, Element, Finish, Layer, Override, PassDoc, Profile, StartDoc};
use crate::{Code, ENGINE, MapError};
use schemars::{JsonSchema, Schema, schema_for};
use serde::Deserialize;
use serde_json::{Map, Value, json};

type Fields = Map<String, Value>;

/// Opération d'un lot, choisie par son champ `op`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditOp {
    /// Ajoute un élément du parcours. Il ne compte qu'une fois cité par `passes_set`.
    ElementAdd {
        element: Element,
    },
    /// Change des champs d'un élément, sauf `id` et `locked`. `null` retire un champ facultatif.
    ElementSet {
        id: String,
        set: Fields,
    },
    /// Retire un élément, qui ne doit plus être cité dans les passages à la fin du lot.
    ElementRemove {
        id: String,
    },
    /// Verrouille ou déverrouille : un élément verrouillé ne se change ni ne se retire.
    ElementLock {
        id: String,
        locked: bool,
    },
    /// Remplace la liste des passages. `finish` : rang du passage d'arrivée, 0 pour le premier.
    PassesSet {
        passes: Vec<PassDoc>,
        #[serde(default)]
        finish: Finish,
    },
    /// Change les réglages du parcours donnés, et eux seuls.
    CourseSet {
        /// Zéro : carte de vol libre, sans passage.
        laps: Option<u32>,
        target_lap_s: Option<f64>,
        v_max_mps: Option<f64>,
        start: Option<StartDoc>,
    },
    /// Ajoute une couche, à la fin ou après la couche `after`.
    LayerAdd {
        layer: Layer,
        after: Option<String>,
    },
    /// Change des paramètres d'une couche. Un autre `gen` repart de ses valeurs par défaut.
    LayerSet {
        id: String,
        #[serde(rename = "gen")]
        generator: Option<String>,
        #[serde(default)]
        params: Fields,
    },
    /// Retire une couche. Le terrain se remplace par `layer_set`.
    LayerRemove {
        id: String,
    },
    /// Ajoute ou remplace une retouche du décor. Ne pas donner `expect` : il est rempli tout seul.
    OverrideSet {
        #[serde(rename = "override")]
        retouch: Override,
    },
    /// Accepte l'état actuel de l'objet d'une retouche en conflit.
    OverrideRebase {
        id: String,
    },
    OverrideRemove {
        id: String,
    },
    /// `expert` assouplit les seuils du contrôle.
    ProfileSet {
        profile: Profile,
    },
    /// Change tous les tirages au sort du décor.
    SeedSet {
        seed: u64,
    },
    /// Nom affiché et taille de la carte.
    MapSet {
        name: Option<String>,
        size_m: Option<[f64; 2]>,
    },
    /// Passe la carte au générateur installé. Le décor peut changer.
    EngineUpdate {},
    /// Reprend le contenu d'une ancienne révision. Seule dans son lot.
    RevertTo {
        rev: u32,
    },
}

/// Schéma JSON d'une opération.
pub fn op_schema() -> Schema {
    schema_for!(EditOp)
}

/// Applique le lot, dans l'ordre. En cas d'échec, rend tous les problèmes ; `document` est alors
/// à jeter.
pub fn apply(document: &mut Document, ops: Vec<EditOp>) -> Result<(), Vec<MapError>> {
    let mut problems = vec![];
    for (i, op) in ops.into_iter().enumerate() {
        problems.extend(one(document, op, &format!("ops[{i}]")).err());
    }
    if problems.is_empty() {
        problems = document.problems();
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(problems)
}

/// Un élément verrouillé ne change pas et ne disparaît pas. `unlock` : `new` peut le déverrouiller,
/// et alors le changer.
pub fn check_locks(old: &Document, new: &Document, unlock: bool) -> Vec<MapError> {
    let locked = old.course.elements.iter().filter(|e| e.locked);
    let changed = locked.filter(|e| {
        let there = new.course.elements.iter().find(|n| n.id == e.id);
        there.is_none_or(|n| n != *e && (n.locked || !unlock))
    });
    changed.map(|e| refused(&e.id)).collect()
}

fn refused(id: &str) -> MapError {
    let message = "est verrouillé : demander à l'utilisateur avant de le déverrouiller";
    MapError::new(Code::Locked, format!("elements/{id}"), message)
}

fn bad(path: &str, message: impl Into<String>) -> MapError {
    MapError::new(Code::InvalidOp, path, message)
}

/// Rang de `id` dans une liste.
fn rank<T>(list: &[T], id: &str, of: fn(&T) -> &str, path: &str) -> Result<usize, MapError> {
    list.iter().position(|x| of(x) == id).ok_or_else(|| {
        let message = format!("{id:?} n'existe pas");
        MapError::new(Code::NotFound, path, message)
    })
}

fn element<'a>(d: &'a mut Document, id: &str, path: &str) -> Result<&'a mut Element, MapError> {
    let list = &mut d.course.elements;
    let k = rank(list, id, |e| &e.id, path)?;
    Ok(&mut list[k])
}

fn set<T>(place: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *place = value;
    }
}

fn one(d: &mut Document, op: EditOp, path: &str) -> Result<(), MapError> {
    match op {
        EditOp::ElementAdd { element } => d.course.elements.push(element),
        EditOp::ElementSet { id, set } => {
            let e = element(d, &id, path)?;
            if e.locked {
                return Err(refused(&id));
            }
            if let Some(k) = ["id", "locked"].iter().find(|k| set.contains_key(**k)) {
                let path = format!("{path}.set.{k}");
                return Err(bad(&path, "ne se change pas ici : voir element_lock"));
            }
            let mut fields = json!(e);
            for (key, value) in set {
                // Un champ facultatif absent n'est pas écrit.
                fields[key] = value;
            }
            *e = serde_json::from_value(fields)
                .map_err(|e| bad(&format!("{path}.set"), e.to_string()))?;
        }
        EditOp::ElementRemove { id } => {
            if element(d, &id, path)?.locked {
                return Err(refused(&id));
            }
            d.course.elements.retain(|e| e.id != id);
        }
        EditOp::ElementLock { id, locked } => element(d, &id, path)?.locked = locked,
        EditOp::PassesSet { passes, finish } => {
            d.course.passes = passes;
            d.course.finish = finish;
        }
        EditOp::CourseSet {
            laps,
            target_lap_s,
            v_max_mps,
            start,
        } => {
            let c = &mut d.course;
            set(&mut c.laps, laps);
            set(&mut c.target_lap_s, target_lap_s);
            set(&mut c.v_max_mps, v_max_mps);
            set(&mut c.start, start);
        }
        EditOp::LayerAdd { layer, after } => {
            let place = match after {
                Some(id) => rank(&d.layers, &id, |l| &l.id, path)? + 1,
                None => d.layers.len(),
            };
            d.layers.insert(place, layer);
        }
        EditOp::LayerSet {
            id,
            generator,
            params,
        } => {
            let k = rank(&d.layers, &id, |l| &l.id, path)?;
            let mut layer = json!(d.layers[k]);
            if let Some(name) = generator.filter(|g| *g != d.layers[k].content.generator()) {
                layer["gen"] = json!(name);
                layer["params"] = json!({});
            }
            for (key, value) in params {
                layer["params"][key] = value;
            }
            d.layers[k] = serde_json::from_value(layer)
                .map_err(|e| bad(&format!("{path}.params"), e.to_string()))?;
        }
        EditOp::LayerRemove { id } => {
            let k = rank(&d.layers, &id, |l| &l.id, path)?;
            d.layers.remove(k);
        }
        EditOp::OverrideSet { retouch } => {
            if retouch.expect.is_some() {
                let path = format!("{path}.override.expect");
                return Err(bad(&path, "est rempli par le programme : ne pas le donner"));
            }
            match d.overrides.iter_mut().find(|o| o.id == retouch.id) {
                Some(old) => *old = retouch,
                None => d.overrides.push(retouch),
            }
        }
        EditOp::OverrideRebase { id } => {
            let k = rank(&d.overrides, &id, |o| &o.id, path)?;
            d.overrides[k].expect = None;
        }
        EditOp::OverrideRemove { id } => {
            let k = rank(&d.overrides, &id, |o| &o.id, path)?;
            d.overrides.remove(k);
        }
        EditOp::ProfileSet { profile } => d.profile = profile,
        EditOp::SeedSet { seed } => d.seed = seed,
        EditOp::MapSet { name, size_m } => {
            set(&mut d.name, name);
            set(&mut d.size_m, size_m);
        }
        EditOp::EngineUpdate {} => d.engine = ENGINE.into(),
        EditOp::RevertTo { .. } => {
            return Err(bad(path, "revert_to doit être seule dans son lot"));
        }
    }
    Ok(())
}
