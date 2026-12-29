//! Outils proposés aux agents. Chaque appel tourne dans son propre programme : voir `mcp`.
use crate::drones::{self, DRONES};
use crate::workspace::{MAX_WHY, Refusal, Result, Workspace, judged, must_pass};
use base64::prelude::{BASE64_STANDARD, Engine};
use drone_params::DroneParams;
use map_core::{
    BandoParams, CableParams, Document, EditOp, Element, FlatParams, ForestParams, InteriorParams,
    Layer, LayerContent, NoiseParams, Op, Override, Profile, Quality, entries, ranges,
};
use map_format::{Package, Report};
use mcp_stdio::IMAGE;
use schemars::{JsonSchema, Schema, schema_for};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Caractères d'une page. Claude Code met dans un fichier une réponse de plus de 50 000, et la
/// réponse porte deux fois le même contenu.
const PAGE: usize = 20_000;
const MAX_OPS: usize = 100;
/// Supposés : bien plus qu'un auteur n'en demande, assez peu pour un disque.
const MAX_MAPS: usize = 1_000;
const MAX_REVISIONS: u32 = 10_000;
/// Une planche a une taille fixe en points ; ceci borne son poids.
const MAX_IMAGE: usize = 3 * 1024 * 1024;

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub schema: fn() -> Schema,
    /// Prend l'une des deux places de calcul du dossier de travail.
    pub heavy: bool,
    run: fn(&Workspace, Value) -> Result<Value>,
}

pub const TOOLS: [Tool; 9] = [
    Tool {
        name: "map_catalog",
        description: "Liste ce qui existe : cartes, gabarits, couches de décor, champs du parcours, retouches, et un exemple complet. Donne bornes, valeurs par défaut et schémas.",
        read_only: true,
        schema: || schema_for!(Catalog),
        heavy: false,
        run: |w, a| catalog(w, args(a)?),
    },
    Tool {
        name: "map_create",
        description: "Crée une carte depuis un gabarit, ou en copie une révision (`from_ref`), pour travailler sans gêner un autre auteur.",
        read_only: false,
        schema: || schema_for!(Create),
        heavy: false,
        run: |w, a| create(w, args(a)?),
    },
    Tool {
        name: "map_get",
        description: "Lit une révision : résumé, document, objets du décor, historique, ou différences avec `against_ref`. Réponse par pages.",
        read_only: true,
        schema: || schema_for!(Get),
        heavy: false,
        run: |w, a| get(w, args(a)?),
    },
    Tool {
        name: "map_edit",
        description: "Applique un lot d'opérations, toutes ou aucune, et crée une révision. Refusé si `base_rev` n'est plus la dernière. `dry_run` essaie sans écrire.",
        read_only: false,
        schema: || schema_for!(Edit),
        heavy: false,
        run: |w, a| edit(w, args(a)?),
    },
    Tool {
        name: "map_generate",
        description: "Construit le décor et le parcours : dit si la carte se construit, avec ses mesures et ses retouches en conflit. Ne dit pas si elle est jouable.",
        read_only: false,
        schema: || schema_for!(OneRef),
        heavy: true,
        run: |w, a| generate(w, args(a)?),
    },
    Tool {
        name: "map_validate",
        description: "Contrôle si le parcours est jouable par un drone donné : marges, virages, visibilité, départ. Rend `passed`, le verdict exact à répéter, la durée estimée du tour et les problèmes, erreurs d'abord. `laps: 0` sans passage : carte de vol libre, sans parcours contrôlé.",
        read_only: true,
        schema: || schema_for!(WithDrone),
        heavy: true,
        run: |w, a| validate(w, args(a)?),
    },
    Tool {
        name: "map_render",
        description: "Dessine la carte : plan, coupe, vue inclinée et vue du pilote, avec le tracé et les problèmes numérotés. Pour juger : seul map_validate fait foi.",
        read_only: true,
        schema: || schema_for!(WithDrone),
        heavy: true,
        run: |w, a| render(w, args(a)?),
    },
    Tool {
        name: "map_publish",
        description: "Contrôle la dernière révision et rend la commande à donner à l'utilisateur. Ne publie rien.",
        read_only: true,
        schema: || schema_for!(Publish),
        heavy: true,
        run: |w, a| publish(w, args(a)?),
    },
    Tool {
        name: "map_discard",
        description: "Met une carte à la corbeille, ou l'en reprend avec `restore`. Rien n'est effacé. Demander d'abord à l'utilisateur.",
        read_only: false,
        schema: || schema_for!(Discard),
        heavy: false,
        run: |w, a| discard(w, args(a)?),
    },
];

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

impl Tool {
    /// Réponse, ou refus, prête à être envoyée.
    pub fn call(
        &self,
        workspace: Result<Workspace>,
        arguments: Value,
    ) -> std::result::Result<Value, Value> {
        let run = |w: Workspace| {
            let _place = self.heavy.then(|| w.heavy_place()).transpose()?;
            (self.run)(&w, arguments)
        };
        workspace
            .and_then(run)
            .map(readable)
            .map_err(|e| readable(refusal(&e)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Catalog {
    kind: CatalogKind,
    /// Ne garde que les entrées dont le nom contient ce texte.
    query: Option<String>,
    cursor: Option<usize>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum CatalogKind {
    Maps,
    /// Cartes à la corbeille.
    Trash,
    Templates,
    Layers,
    /// Carte, parcours et éléments.
    Course,
    Overrides,
    /// Drones pour lesquels une carte se contrôle.
    Drones,
    /// Appels complets, à imiter.
    Example,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Create {
    /// Nom unique : a-z, 0-9, `-`, `_`, `.`, 64 caractères au plus. Ce sera le nom publié.
    map_id: String,
    /// Nom affiché, 64 caractères au plus.
    name: Option<String>,
    /// Voir `map_catalog`. `fpv.terrain` sans gabarit ni copie.
    template: Option<Template>,
    /// Révision à copier, comme `bando-01@3`.
    from_ref: Option<String>,
    /// Est, puis nord. Avec un gabarit seulement.
    size_m: Option<[f64; 2]>,
    seed: Option<u64>,
    /// Pourquoi, en une ligne.
    reason: String,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
enum Template {
    #[serde(rename = "fpv.terrain")]
    Terrain,
    #[serde(rename = "fpv.bando")]
    Bando,
    #[serde(rename = "fpv.interieur")]
    Interior,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Get {
    /// `carte`, `carte@head` ou `carte@3`.
    #[serde(rename = "ref")]
    reference: String,
    view: View,
    /// Pour `diff` : révision de comparaison.
    against_ref: Option<String>,
    /// Pour `objects`.
    filter: Option<Filter>,
    /// `next_cursor` de la page d'avant. Garder alors le même `ref`, avec son numéro.
    cursor: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum View {
    Summary,
    Document,
    Objects,
    History,
    Diff,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Filter {
    /// Début de clé : une couche, ou un étage comme `hangar/e1`.
    prefix: Option<String>,
    /// Coins sud-ouest et nord-est.
    box_m: Option<[[f64; 2]; 2]>,
    /// Seulement les murs percés.
    #[serde(default)]
    passages: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    map_id: String,
    /// Dernière révision connue.
    base_rev: u32,
    /// 100 opérations au plus.
    #[schemars(with = "Vec<EditOp>")]
    ops: Vec<Value>,
    /// Pourquoi, en une ligne de 200 caractères au plus.
    reason: String,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OneRef {
    /// `carte`, `carte@head` ou `carte@3`.
    #[serde(rename = "ref")]
    reference: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WithDrone {
    /// `carte`, `carte@head` ou `carte@3`.
    #[serde(rename = "ref")]
    reference: String,
    /// Drone du catalogue, comme `whoop-65-1s`. Par défaut, le 5 pouces.
    drone: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Publish {
    map_id: String,
    base_rev: u32,
    /// Trois nombres, comme `1.0.0`.
    version: String,
    /// Celui de `map_validate`. Par défaut, le 5 pouces.
    drone: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Discard {
    map_id: String,
    /// Dernière révision connue ; pour `restore`, celle que donne `map_catalog`, sorte `trash`.
    base_rev: u32,
    /// Reprend une carte jetée sous ce nom : la dernière, sauf avec `number`.
    #[serde(default)]
    restore: bool,
    /// Pour `restore` : numéro donné par `map_catalog`, sorte `trash`.
    number: Option<u32>,
}

fn invalid(path: &str, message: impl Into<String>) -> Refusal {
    Refusal::new("INVALID_OP", message).at(path)
}

fn args<T: for<'a> Deserialize<'a>>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| invalid("arguments", e.to_string()))
}

/// Carte et révision, ou la dernière.
fn reference(text: &str) -> Result<(&str, Option<u32>)> {
    let Some((id, rev)) = text.split_once('@') else {
        return Ok((text, None));
    };
    if rev == "head" {
        return Ok((id, None));
    }
    let number = rev.parse().map_err(|_| {
        let message = "révision attendue : un paquet publié ne contient plus son document";
        Refusal {
            allowed: Some("carte@head ou carte@3".into()),
            ..invalid("ref", message)
        }
    })?;
    Ok((id, Some(number)))
}

/// Une page d'éléments, et où reprendre.
fn page(items: Vec<Value>, cursor: Option<usize>) -> Value {
    let (total, start) = (items.len(), cursor.unwrap_or(0));
    let mut size = 0;
    let fits = |v: &Value| {
        let first = size == 0;
        size += v.to_string().chars().count();
        first || size <= PAGE
    };
    let shown: Vec<_> = items.into_iter().skip(start).take_while(fits).collect();
    let next = start + shown.len();
    let mut page = json!({ "total": total, "items": shown });
    if next < total {
        page["next_cursor"] = json!(next);
    }
    page
}

/// Ajoute les champs de `more` à un objet.
fn with(mut value: Value, more: Value) -> Value {
    if let (Some(into), Value::Object(more)) = (value.as_object_mut(), more) {
        into.extend(more);
    }
    value
}

/// Partie d'un document. Un texte d'auteur est mis à part.
fn part((path, value): (String, Value)) -> Value {
    let field = if path == "name" { "free_text" } else { "value" };
    json!({ "path": path, field: value })
}

fn schema_of(schema: Schema) -> Value {
    let mut value = schema.to_value();
    if let Some(fields) = value.as_object_mut() {
        fields.remove("$schema");
    }
    value
}

fn bounds(subject: &str) -> Value {
    let list = ranges(subject).iter();
    list.map(|r| (r.field.to_owned(), json!([r.min, r.max])))
        .collect::<Map<_, _>>()
        .into()
}

fn catalog(w: &Workspace, a: Catalog) -> Result<Value> {
    let layer = |content: LayerContent, schema: Schema, what: &str| {
        let name = content.generator();
        let layer = json!(Layer {
            id: "x".into(),
            content
        });
        let mut ranges = bounds(name);
        if name == "building.bando" {
            ranges["windows"] = bounds("building.bando.windows");
        }
        json!({ "name": name, "description": what, "ranges": ranges,
            "defaults": layer["params"], "schema": schema_of(schema) })
    };
    let items = match a.kind {
        CatalogKind::Maps => {
            let maps = w.list()?.into_iter();
            // Une carte illisible se dit, sans cacher les autres.
            maps.map(|(id, rev)| match rev {
                Ok(rev) => json!({ "name": id, "rev": rev }),
                Err(e) => json!({ "name": id, "error": refusal(&e) }),
            })
            .collect()
        }
        CatalogKind::Trash => {
            let maps = w.discarded()?.into_iter();
            maps.map(|d| json!({ "name": d.id, "number": d.number, "rev": d.rev }))
                .collect()
        }
        CatalogKind::Drones => DRONES
            .iter()
            .map(|(name, _)| json!({ "name": name, "by_default": *name == DRONES[0].0 }))
            .collect(),
        CatalogKind::Templates => vec![
            json!({ "name": "fpv.terrain", "description": "terrain plat de 80 m sur 60 m, vide" }),
            json!({ "name": "fpv.bando", "description": "terrain et bâtiment abandonné de deux étages, au milieu" }),
            json!({ "name": "fpv.interieur", "description": "maison fermée de deux pièces, au milieu" }),
        ],
        CatalogKind::Layers => vec![
            layer(
                LayerContent::Flat(FlatParams::default()),
                schema_for!(FlatParams),
                "sol plat",
            ),
            layer(
                LayerContent::Noise(NoiseParams::default()),
                schema_for!(NoiseParams),
                "sol à bosses",
            ),
            layer(
                LayerContent::Bando(BandoParams::default()),
                schema_for!(BandoParams),
                "bâtiment abandonné",
            ),
            layer(
                LayerContent::Interior(InteriorParams::default()),
                schema_for!(InteriorParams),
                "maison fermée",
            ),
            layer(
                LayerContent::Cable(CableParams::default()),
                schema_for!(CableParams),
                "câble tendu",
            ),
            layer(
                LayerContent::Forest(ForestParams::default()),
                schema_for!(ForestParams),
                "forêt : troncs autour du parcours, qui reste dégagé",
            ),
        ],
        CatalogKind::Course => vec![
            json!({ "name": "map", "ranges": bounds("map") }),
            json!({ "name": "course", "ranges": bounds("course") }),
            json!({ "name": "element", "ranges": bounds("element"),
                "schema": schema_of(schema_for!(Element)) }),
        ],
        CatalogKind::Overrides => vec![json!({ "name": "override",
            "description": "`remove` retire ; `move` décale (offset_m, yaw_deg) ; `replace` met une pièce à la place (size_m, opening, material) ; `add` pose une pièce neuve, dont offset_m part de l'origine de la couche. Cible : une clé de la vue objects. Ne pas donner `expect`.",
            "ranges": bounds("override"), "schema": schema_of(schema_for!(Override)) })],
        CatalogKind::Example => vec![example()],
    };
    let query = a.query.unwrap_or_default();
    let named = |v: &Value| v["name"].as_str().is_some_and(|n| n.contains(&query));
    Ok(page(items.into_iter().filter(named).collect(), a.cursor))
}

/// Contrôlé par un essai : il doit réussir tel quel.
fn example() -> Value {
    let gate = |id: &str, x: u32, y: u32, yaw: i32| {
        json!({ "op": "element_add", "element": { "id": id, "kind": "gate", "xy_m": [x, y],
            "center_height_m": 0.762, "width_m": 1.524, "opening_height_m": 1.524, "yaw_deg": yaw } })
    };
    json!({ "name": "example",
        "map_create": { "map_id": "exemple", "template": "fpv.terrain", "size_m": [80, 60],
            "reason": "essai" },
        "map_edit": { "map_id": "exemple", "base_rev": 1, "reason": "trois portiques", "ops": [
            gate("g01", 30, 10, 0),
            gate("g02", 65, 30, 90),
            gate("g03", 30, 50, 180),
            { "op": "passes_set", "passes": [{ "use": "g01" }, { "use": "g02" }, { "use": "g03" }] },
            { "op": "course_set", "laps": 3, "target_lap_s": 11, "v_max_mps": 15 }] } })
}

fn too_many() -> Refusal {
    let message = "trop de cartes dans ce dossier : en mettre à la corbeille par map_discard, avec l'accord de l'utilisateur";
    Refusal {
        allowed: Some(format!("{MAX_MAPS} cartes")),
        ..Refusal::new("LIMIT_EXCEEDED", message)
    }
}

fn discard(w: &Workspace, a: Discard) -> Result<Value> {
    if !a.restore && a.number.is_some() {
        return Err(invalid("number", "ne sert qu'avec restore"));
    }
    if a.restore && w.list()?.len() >= MAX_MAPS {
        return Err(too_many());
    }
    if a.restore {
        w.restore(&a.map_id, a.number, a.base_rev)?;
    } else {
        w.discard(&a.map_id, a.base_rev)?;
    }
    Ok(json!({ "map_id": a.map_id, "rev": a.base_rev, "in_trash": !a.restore }))
}

fn create(w: &Workspace, a: Create) -> Result<Value> {
    if w.list()?.len() >= MAX_MAPS {
        return Err(too_many());
    }
    let mut document = match (&a.from_ref, a.template) {
        (Some(_), Some(_)) => {
            return Err(invalid(
                "template",
                "donner template ou from_ref, pas les deux",
            ));
        }
        (Some(from), None) => {
            if a.size_m.is_some() {
                return Err(invalid(
                    "size_m",
                    "se change par map_edit, map_set, sur une copie",
                ));
            }
            let (id, rev) = reference(from)?;
            w.get(id, rev)?.1
        }
        (None, template) => from_template(template.unwrap_or(Template::Terrain), a.size_m),
    };
    document.name = a.name.unwrap_or_else(|| a.map_id.clone());
    document.id = a.map_id.clone();
    if let Some(seed) = a.seed {
        document.seed = seed;
    }
    let rev = w.create_from(document, &a.reason)?;
    summary(w, &a.map_id, Some(rev))
}

fn from_template(template: Template, size_m: Option<[f64; 2]>) -> Document {
    let mut d = crate::workspace::empty("nouvelle");
    d.size_m = size_m.unwrap_or(d.size_m);
    // Au milieu ; le contrôle du document dit si la carte est trop petite.
    let corner = |size: [f64; 2]| [0, 1].map(|k| ((d.size_m[k] - size[k]) / 2.0).round());
    let content = match template {
        Template::Terrain => return d,
        Template::Bando => {
            let p = BandoParams::default();
            let xy_m = corner(p.bays.map(|n| f64::from(n) * p.bay_m));
            LayerContent::Bando(BandoParams { xy_m, ..p })
        }
        Template::Interior => {
            let p = InteriorParams::default();
            let xy_m = corner(p.size_m);
            LayerContent::Interior(InteriorParams { xy_m, ..p })
        }
    };
    d.layers.push(Layer {
        id: "batiment".into(),
        content,
    });
    d
}

fn summary(w: &Workspace, id: &str, rev: Option<u32>) -> Result<Value> {
    let (rev, d) = w.get(id, rev)?;
    let c = &d.course;
    let layers = d.layers.iter();
    let layers: Vec<_> = layers
        .map(|l| json!({ "id": l.id, "gen": l.content.generator() }))
        .collect();
    let locked: Vec<_> = c
        .elements
        .iter()
        .filter(|e| e.locked)
        .map(|e| &e.id)
        .collect();
    Ok(
        json!({ "ref": format!("{id}@{rev}"), "map_id": id, "rev": rev, "free_text": { "name": d.name },
        "size_m": d.size_m, "seed": d.seed, "engine": d.engine, "profile": d.profile, "layers": layers,
        "course": { "elements": c.elements.len(), "passes": c.passes.len(), "laps": c.laps,
            "target_lap_s": c.target_lap_s, "v_max_mps": c.v_max_mps, "start": c.start },
        "locked": locked, "overrides": d.overrides.len() }),
    )
}

/// Parties qui diffèrent, dans l'ordre des chemins.
fn differences(before: &Document, after: &Document) -> Vec<Value> {
    let mut pairs: BTreeMap<String, [Option<Value>; 2]> = BTreeMap::new();
    for (side, document) in [before, after].into_iter().enumerate() {
        for (path, value) in entries(document) {
            pairs.entry(path).or_default()[side] = Some(value);
        }
    }
    let changed = pairs.into_iter().filter(|(_, [a, b])| a != b);
    changed
        .map(|(path, [a, b])| part((path, json!({ "before": a, "after": b }))))
        .collect()
}

fn get(w: &Workspace, a: Get) -> Result<Value> {
    let (id, rev) = reference(&a.reference)?;
    if a.against_ref.is_some() != (a.view == View::Diff) {
        return Err(invalid(
            "against_ref",
            "obligatoire pour diff, et pour cette vue seulement",
        ));
    }
    if a.filter.is_some() && a.view != View::Objects {
        return Err(invalid("filter", "réservé à la vue objects"));
    }
    if a.view == View::Summary {
        return summary(w, id, rev);
    }
    let (rev, document) = w.get(id, rev)?;
    let items = match a.view {
        View::Summary | View::Document => entries(&document).into_iter().map(part).collect(),
        View::History => {
            let notes = w.history(id)?.into_iter().rev();
            notes
                .map(|n| {
                    // Le journal a pu être modifié à la main.
                    let why: String = n.why.chars().take(MAX_WHY).collect();
                    json!({ "rev": n.rev, "unix_s": n.unix_s, "free_text": why })
                })
                .collect()
        }
        View::Diff => {
            let against = a.against_ref.unwrap_or_default();
            let (other, base) = reference(&against)?;
            differences(&w.get(other, base)?.1, &document)
        }
        View::Objects => {
            let f = a.filter.unwrap_or_default();
            let prefix = f.prefix.unwrap_or_default();
            let kept = |o: &map_core::Listed| {
                let inside = |[low, high]: [[f64; 2]; 2]| {
                    (0..2).all(|k| (low[k]..=high[k]).contains(&o.center_m[k]))
                };
                o.key.starts_with(&prefix)
                    && f.box_m.is_none_or(inside)
                    && (!f.passages || o.passage.is_some())
            };
            let list = w.objects(id, Some(rev))?;
            list.iter().filter(|o| kept(o)).map(|o| json!(o)).collect()
        }
    };
    Ok(with(
        json!({ "ref": format!("{id}@{rev}") }),
        page(items, a.cursor),
    ))
}

fn edit(w: &Workspace, a: Edit) -> Result<Value> {
    if a.ops.is_empty() || a.ops.len() > MAX_OPS || a.base_rev >= MAX_REVISIONS {
        let message = "lot vide ou trop long, ou carte trop souvent modifiée : la copier";
        return Err(Refusal {
            allowed: Some(format!(
                "1 à {MAX_OPS} opérations, {MAX_REVISIONS} révisions"
            )),
            ..Refusal::new("LIMIT_EXCEEDED", message).at("ops")
        });
    }
    let mut ops = vec![];
    for (i, op) in a.ops.into_iter().enumerate() {
        let op = serde_json::from_value::<EditOp>(op);
        ops.push(op.map_err(|e| invalid(&format!("ops[{i}]"), e.to_string()))?);
    }
    let touched: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            EditOp::OverrideSet { retouch } if retouch.op != Op::Remove => {
                Some(retouch.target.clone())
            }
            _ => None,
        })
        .collect();
    let done = w.edit(&a.map_id, a.base_rev, ops, &a.reason, a.dry_run)?;

    let (before, after) = (&done.before, &done.after);
    let mut alerts = vec![];
    if before.profile == Profile::Standard && after.profile == Profile::Expert {
        alerts.push("profil expert : seuils assouplis, à dire à l'utilisateur".into());
    }
    for e in before.course.elements.iter().filter(|e| e.locked) {
        let what = match after.course.elements.iter().find(|n| n.id == e.id) {
            Some(n) if n == e => continue,
            Some(n)
                if *n
                    == (Element {
                        locked: false,
                        ..e.clone()
                    }) =>
            {
                "n'est plus verrouillé"
            }
            Some(_) => "a changé",
            None => "est retiré",
        };
        let id = &e.id;
        alerts.push(format!(
            "{id} {what}, alors qu'il était verrouillé : à dire à l'utilisateur"
        ));
    }
    let mut out = json!({ "map_id": a.map_id, "rev": done.rev, "dry_run": a.dry_run,
        "alerts": alerts, "changes": page(differences(before, after), None) });
    // La révision est écrite : un décor impossible se dit, sans faire croire à un échec.
    match done.decor {
        Some(Ok((list, build))) => {
            let placed = list.iter().filter(|o| touched.contains(&o.key));
            out["placed"] = page(placed.map(|o| json!(o)).collect(), None);
            out["conflicts"] = conflicts(&build.conflicts);
        }
        Some(Err(e)) => out["build_problem"] = refusal(&e.into()),
        None => {}
    }
    Ok(out)
}

fn conflicts(list: &[map_core::Conflict]) -> Value {
    let list = list.iter();
    page(
        list.map(|c| json!({ "override": c.id, "target": c.target, "reason": c.reason }))
            .collect(),
        None,
    )
}

fn generate(w: &Workspace, a: OneRef) -> Result<Value> {
    let (id, rev) = reference(&a.reference)?;
    let rev = w.get(id, rev)?.0;
    let made = w.generate(id, Some(rev), Quality::Final)?.build;
    let meshes = &made.scene.meshes;
    let placed = made.scene.instances.iter();
    let triangles: usize = placed
        .map(|i| meshes[i.mesh as usize].triangles.len())
        .sum();
    Ok(
        json!({ "ref": format!("{id}@{rev}"), "build_id": made.id, "objects": made.objects.len(),
        "triangles": triangles, "cable_segments": made.scene.capsules.len(),
        "gates": made.course.gates.len(), "counted_passes": made.course.passes.len(),
        "conflicts": conflicts(&made.conflicts), "validation": "not_validated" }),
    )
}

/// Drone demandé, ou le premier livré.
fn drone(asked: Option<&str>) -> Result<DroneParams> {
    let names = DRONES.map(|(name, _)| name);
    let id = asked.unwrap_or(names[0]);
    drones::known(id).unwrap_or_else(|| {
        Err(Refusal {
            allowed: Some(names.join(", ")),
            ..Refusal::new("NOT_FOUND", "drone inconnu").at("drone")
        })
    })
}

/// Ce que le contrôle permet de dire, et rien de plus.
fn verdict(report: &Report, asked: Option<&str>) -> Value {
    let what = if report.free_flight {
        "free_flight"
    } else {
        "course"
    };
    let d = &report.drone;
    let mut out = json!({ "passed": report.passed(), "verdict": report.verdict(),
        "validated_for": report.passed().then_some(what), "lap_s": null,
        "drone": { "id": d.id, "by_default": asked.is_none(), "class": d.class,
            "calibrated": d.calibrated },
        "profile": report.profile, "conditions": report.conditions, "rules": report.rules,
        "problem_count": report.problems.len() + report.omitted as usize });
    // Sans tracé, il n'y a pas de tour.
    if report.lap_s > 0.0 {
        out["lap_s"] = json!(report.lap_s);
        out["lap_m"] = json!(report.lap_m);
        out["lap_note"] = json!("durée estimée, non prouvée en vol : le dire à l'utilisateur");
    }
    out
}

fn validate(w: &Workspace, a: WithDrone) -> Result<Value> {
    let (id, rev) = reference(&a.reference)?;
    let asked = a.drone.as_deref();
    let (rev, _, build, checked) = w.check(id, rev, &drone(asked)?)?;
    let report = checked.report;
    // Une page suffit : les erreurs viennent d'abord, et les corriger change les suivantes.
    let mut problems = page(report.problems.iter().map(|p| json!(p)).collect(), None);
    let problems = problems["items"].take();
    Ok(with(
        json!({ "ref": format!("{id}@{rev}"), "build_id": build.id, "problems": problems }),
        verdict(&report, asked),
    ))
}

fn render(w: &Workspace, a: WithDrone) -> Result<Value> {
    let (id, rev) = reference(&a.reference)?;
    let asked = a.drone.as_deref();
    let (rev, build, report, image) = w.render(id, rev, &drone(asked)?)?;
    if image.len() > MAX_IMAGE {
        return Err(Refusal::new("LIMIT_EXCEEDED", "image trop lourde"));
    }
    Ok(with(
        json!({ "ref": format!("{id}@{rev}"), "build_id": build.id,
        "conflicts": conflicts(&build.conflicts),
        IMAGE: BASE64_STANDARD.encode(image) }),
        verdict(&report, asked),
    ))
}

fn publish(w: &Workspace, a: Publish) -> Result<Value> {
    let asked = a.drone.as_deref();
    let drone = drone(asked)?;
    let ready = w.ready(&a.map_id, Some(a.base_rev))?;
    let published = w.published(&a.map_id, &a.version)?;
    // Le contrôle fait partie du paquet : le même décor contrôlé pour un autre drone est un autre.
    let same = |p: &Package| {
        let checked = p.report.as_ref().map(|r| &r.drone.params_blake3);
        p.origin.build_id == ready.build.id && checked == Some(&drone.identity.params_blake3)
    };
    if published
        .as_ref()
        .is_some_and(|there| !there.as_ref().is_some_and(same))
    {
        let message = "existe déjà avec un autre contenu : choisir un autre numéro";
        return Err(Refusal::new("VERSION_EXISTS", message).at("version"));
    }
    let report = judged(&ready.document, &ready.build, &drone)?.report;
    must_pass(&report)?;
    let mut alerts = vec![];
    if !report.drone.calibrated {
        alerts.push("drone non calé sur de vrais vols : le contrôle est une estimation");
    }
    if ready.document.profile == Profile::Expert {
        alerts.push("profil expert : seuils assouplis");
    }
    if report.free_flight {
        alerts.push("carte de vol libre : elle ne contient pas de parcours");
    }
    if !report.problems.is_empty() {
        alerts.push("le contrôle laisse des avertissements : voir map_validate");
    }
    // Entre apostrophes : le chemin peut contenir une espace.
    let quoted = |path: &str| format!("'{}'", path.replace('\'', r"'\''"));
    let program = std::env::current_exe().map_err(|e| Refusal::new("IO", e.to_string()))?;
    let program = program.display().to_string();
    // Ce que Linux ajoute quand le programme a été recompilé depuis.
    let program = program.strip_suffix(" (deleted)").unwrap_or(&program);
    let command = format!(
        "{} publish {} {} --build {} --drone {} --workspace {}",
        quoted(program),
        a.map_id,
        a.version,
        ready.build.id,
        asked.unwrap_or(DRONES[0].0),
        quoted(&w.root().display().to_string())
    );
    Ok(with(
        json!({ "published": published.is_some(), "ref": format!("{}@{}", a.map_id, ready.rev),
        "build_id": ready.build.id, "alerts": alerts, "command_for_user": command }),
        verdict(&report, asked),
    ))
}

/// Quoi faire, par code.
fn fix(code: &str) -> &'static str {
    match code {
        "REV_CONFLICT" => {
            "relire la carte par map_get, puis refaire le lot sur sa dernière révision"
        }
        "LOCKED" => {
            "demander à l'utilisateur, puis element_lock avec locked: false dans le même lot"
        }
        "NOT_FOUND" => "chercher le bon nom par map_catalog ou map_get",
        "ENGINE_MISMATCH" => "map_edit avec engine_update ; le décor peut changer",
        "TOO_DENSE" => "écarter, simplifier ou retirer les objets cités",
        "ID_COLLISION" => "renommer l'un des deux objets",
        "OVERRIDE_CONFLICT" => "override_rebase pour accepter l'objet actuel, ou override_remove",
        "LIMIT_EXCEEDED" => "réduire la demande ou la carte",
        "VERSION_EXISTS" => "choisir un numéro de version plus grand",
        "BUSY" => "réessayer dans quelques secondes",
        "VALIDATION_FAILED" => "corriger d'après map_validate, avec le même drone",
        "IO" | "UNSAFE_FOLDER" | "INTERNAL" => "ne pas insister : prévenir l'utilisateur",
        _ => "corriger la partie citée, d'après map_catalog",
    }
}

pub fn refusal(e: &Refusal) -> Value {
    let one = |e: &Refusal| {
        let short = |text: &str| text.chars().take(500).collect::<String>();
        let mut v = json!({ "code": e.code, "path": short(&e.path), "message": short(&e.message),
            "fix": fix(e.code), "retryable": matches!(e.code, "BUSY" | "REV_CONFLICT") });
        if let Some(allowed) = &e.allowed {
            v["allowed"] = json!(allowed);
        }
        v
    };
    let mut v = one(e);
    if !e.others.is_empty() {
        v["others"] = e.others.iter().take(10).map(one).collect();
        v["other_count"] = json!(e.others.len());
    }
    v
}

/// Rend visible tout caractère caché, d'où qu'il vienne : une ancienne carte peut en contenir.
fn readable(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(content_id::visible(&s)),
        Value::Array(list) => list.into_iter().map(readable).collect(),
        Value::Object(fields) => fields.into_iter().map(|(k, v)| (k, readable(v))).collect(),
        other => other,
    }
}

const _: () = assert!(MAX_WHY == 200, "annoncé dans le schéma de map_edit");
