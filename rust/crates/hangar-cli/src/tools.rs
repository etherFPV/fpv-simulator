//! Outils proposés aux agents. Chaque appel tourne dans son propre programme : voir `mcp-stdio`.
use crate::Refusal;
use crate::catalog::models;
use crate::workspace::{Change, MAX_WHY, Programs, Report, Workspace, gap};
use drone_spec::{Kind, Sheet};
use schemars::{JsonSchema, Schema, schema_for};
use serde::Deserialize;
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, Refusal>;

/// Caractères d'une page : la réponse porte deux fois le même contenu.
const PAGE: usize = 20_000;
const MAX_CHANGES: usize = 100;

/// Dossier de travail, et programmes de vol donnés au lancement du serveur.
pub struct Bench {
    pub workspace: Workspace,
    pub programs: Programs,
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub schema: fn() -> Schema,
    run: fn(&Bench, Value) -> Result<Value>,
}

pub const TOOLS: [Tool; 7] = [
    Tool {
        name: "drone_catalog",
        description: "Liste les pièces avec leurs valeurs et leur provenance, les modèles, ou les drones de ce dossier. `fits` essaie chaque pièce sur un emplacement d'un drone et dit ce qui la refuse. Réponse par pages.",
        read_only: true,
        schema: || schema_for!(Catalog),
        run: |b, a| catalog(&b.workspace, args(a)?),
    },
    Tool {
        name: "drone_create",
        description: "Crée un drone depuis un modèle (`model`), ou en copie une révision (`from_ref`), pour travailler sans gêner un autre auteur.",
        read_only: false,
        schema: || schema_for!(Create),
        run: |b, a| create(&b.workspace, args(a)?),
    },
    Tool {
        name: "drone_get",
        description: "Lit une révision : rapport (masse, équilibre, poussée, autonomie, contrôles), fiche des pièces placées, provenance de chaque valeur, historique, ou écarts avec `against_ref`.",
        read_only: true,
        schema: || schema_for!(Get),
        run: |b, a| get(&b.workspace, args(a)?),
    },
    Tool {
        name: "drone_edit",
        description: "Change des pièces, leur position ou leur rotation, toutes ou aucune, et crée une révision. Refusé si `base_rev` n'est plus la dernière. `dry_run` essaie sans écrire. Rend le rapport et les écarts.",
        read_only: false,
        schema: || schema_for!(Edit),
        run: |b, a| edit(&b.workspace, args(a)?),
    },
    Tool {
        name: "drone_compare",
        description: "Compare deux montages, de `ref` vers `against_ref` : pièces, masse, équilibre, inertie, poussée, courant et autonomie.",
        read_only: true,
        schema: || schema_for!(Compare),
        run: |b, a| compare(&b.workspace, &args(a)?),
    },
    Tool {
        name: "drone_validate",
        description: "Fait voler la dernière révision avec le vrai Betaflight, sans affichage et sans réseau : une à deux minutes. Rend `passed` et les mesures. Vérifie la fabrication, pas le réalisme.",
        read_only: false,
        schema: || schema_for!(Validate),
        run: |b, a| validate(b, &args(a)?),
    },
    Tool {
        name: "drone_publish",
        description: "Contrôle que la dernière révision a réussi son vol et rend la commande à donner à l'utilisateur. Ne publie rien.",
        read_only: true,
        schema: || schema_for!(Publish),
        run: |b, a| publish(&b.workspace, &args(a)?),
    },
];

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

impl Tool {
    /// Réponse, ou refus, prête à être envoyée.
    pub fn call(
        &self,
        bench: Result<Bench>,
        arguments: Value,
    ) -> std::result::Result<Value, Value> {
        bench
            .and_then(|b| (self.run)(&b, arguments))
            .map(readable)
            .map_err(|e| readable(refusal(&e)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Catalog {
    kind: CatalogKind,
    /// Genre de pièce : battery, camera, esc, fc, frame, motor, payload, prop, receiver.
    part_kind: Option<String>,
    /// Ne garde que les entrées dont le nom contient ce texte.
    query: Option<String>,
    /// Avec `parts` : essaie chaque pièce sur cet emplacement. Rien n'est écrit.
    fits: Option<Fits>,
    /// `next_cursor` de la page d'avant.
    cursor: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum CatalogKind {
    Parts,
    Models,
    Drones,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Fits {
    drone_id: String,
    /// Comme `battery`, ou `motor` pour les quatre.
    slot: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Create {
    /// Nom unique : a-z, 0-9, `-`, `_`, 64 caractères au plus.
    drone_id: String,
    /// Voir `drone_catalog`. Sans `from_ref`.
    model: Option<String>,
    /// Révision à copier, comme `essai@3`. Sans `model`.
    from_ref: Option<String>,
    /// Pourquoi, en une ligne de 200 caractères au plus.
    reason: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Get {
    /// `drone`, `drone@head` ou `drone@3`.
    #[serde(rename = "ref")]
    reference: String,
    view: View,
    /// Pour `diff` : révision d'arrivée.
    against_ref: Option<String>,
    /// `next_cursor` de la page d'avant. Garder alors le même `ref`, avec son numéro.
    cursor: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum View {
    Report,
    Sheet,
    Provenance,
    History,
    Diff,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    drone_id: String,
    /// Dernière révision connue.
    base_rev: u32,
    /// 100 changements au plus.
    changes: Vec<EditChange>,
    /// Pourquoi, en une ligne de 200 caractères au plus.
    reason: String,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EditChange {
    /// Emplacement de la fiche, comme `battery` ou `motor.front_left`. `motor` et `prop` : les
    /// quatre à la fois, sans position.
    slot: String,
    /// Pièce du catalogue, comme `battery/generic`.
    part: Option<String>,
    /// Avant, gauche, haut, en mètres depuis le châssis. De −1 à 1.
    pos_m: Option<[f64; 3]>,
    /// Rotation autour de ces trois axes, en degrés.
    rot_deg: Option<[f64; 3]>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Compare {
    /// `drone`, `drone@head` ou `drone@3`.
    #[serde(rename = "ref")]
    reference: String,
    against_ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Validate {
    drone_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Publish {
    drone_id: String,
    base_rev: u32,
    /// Trois nombres, comme `1.0.0`.
    version: String,
}

fn invalid(path: &str, message: impl Into<String>) -> Refusal {
    Refusal::coded("INVALID_OP", path, message)
}

fn args<T: for<'a> Deserialize<'a>>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| invalid("arguments", e.to_string()))
}

/// Drone et révision, ou la dernière.
fn reference(text: &str) -> Result<(&str, Option<u32>)> {
    match text.split_once('@') {
        None => Ok((text, None)),
        Some((id, "head")) => Ok((id, None)),
        Some((id, rev)) => {
            let bad = |_| invalid("ref", "révision attendue : drone@head ou drone@3");
            Ok((id, Some(rev.parse().map_err(bad)?)))
        }
    }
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
    let next = start.saturating_add(shown.len());
    let mut page = json!({ "total": total, "items": shown });
    if next < total {
        page["next_cursor"] = json!(next);
    }
    page
}

/// Rapport sans la provenance champ par champ, qui a sa vue, ni texte d'auteur mêlé.
fn told(r: &Report) -> Result<Value> {
    let mut v = serde_json::to_value(r)?;
    if let Some(report) = v.as_object_mut() {
        let name = report.remove("name");
        report.insert("free_text".into(), json!({ "name": name }));
    }
    if let Some(flight) = v["flight"].as_object_mut() {
        flight.remove("fields");
        flight.remove("constants");
    }
    Ok(v)
}

fn catalog(w: &Workspace, a: Catalog) -> Result<Value> {
    if a.kind != CatalogKind::Parts && (a.fits.is_some() || a.part_kind.is_some()) {
        return Err(invalid(
            "arguments",
            "part_kind et fits vont avec kind : parts",
        ));
    }
    let items = match a.kind {
        CatalogKind::Models => models().map(|m| json!({ "name": m })).collect(),
        CatalogKind::Drones => {
            let drones = w.list()?.into_iter();
            // Un drone illisible se dit, sans cacher les autres.
            drones
                .map(|d| json!({ "name": d.id, "rev": d.rev, "free_text": { "name": d.name, "error": d.error } }))
                .collect()
        }
        CatalogKind::Parts => parts(w, &a)?,
    };
    let query = a.query.unwrap_or_default();
    let named = |v: &Value| v["name"].as_str().is_some_and(|n| n.contains(&query));
    Ok(page(items.into_iter().filter(named).collect(), a.cursor))
}

fn parts(w: &Workspace, a: &Catalog) -> Result<Vec<Value>> {
    let named = |name: &String| {
        let known = Kind::ALL.map(Kind::name).join(", ");
        Kind::from_name(name).ok_or_else(|| invalid("part_kind", format!("un genre parmi {known}")))
    };
    let mut kind = a.part_kind.as_ref().map(named).transpose()?;
    let mut target = None;
    if let Some(f) = &a.fits {
        let (rev, sheet) = w.read(&f.drone_id, None)?;
        let group = format!("{}.", f.slot);
        let here = |p: &&drone_spec::Placed| p.slot == f.slot || p.slot.starts_with(&group);
        let placed = sheet.placed.iter().find(here);
        let placed = placed.ok_or_else(|| invalid("fits.slot", "emplacement absent"))?;
        // L'emplacement dit le genre : une batterie ne se monte pas à la place d'un moteur.
        let there = w.catalog.find(&placed.part).map(|p| p.kind);
        kind = kind.or(there);
        target = Some((f, rev));
    }
    let query = a.query.as_deref().unwrap_or_default();
    let wanted = w
        .catalog
        .entries()
        .filter(|e| kind.is_none_or(|k| k == e.part.kind) && e.part.id.as_str().contains(query));
    let line = |e: &crate::catalog::Entry| {
        let params = e.part.params.iter().map(|(name, v)| {
            (
                name.to_string(),
                json!({ "v": v.v, "src": v.src, "sigma": v.sigma }),
            )
        });
        let mut line = json!({ "name": e.part.id, "kind": e.part.kind.name(), "local": e.file.is_some(),
            "benches": e.part.bench.len(), "params": params.collect::<serde_json::Map<_, _>>() });
        if let Some((f, rev)) = &target {
            let change = Change {
                slot: f.slot.clone(),
                part: Some(e.part.id.to_string()),
                ..Change::default()
            };
            let tried = w.edit(&f.drone_id, *rev, &[change], "", true);
            line["fits"] = match tried {
                Err(e) => json!({ "ok": false, "reason": e.to_string() }),
                Ok(r) => match &r.flight {
                    None => json!({ "ok": false, "reason": r.no_flight }),
                    Some(flight) => json!({ "ok": flight.refusals.is_empty(),
                        "refusals": flight.refusals, "warnings": flight.warnings }),
                },
            };
        }
        line
    };
    Ok(wanted.map(line).collect())
}

fn create(w: &Workspace, a: Create) -> Result<Value> {
    let rev = match (&a.model, &a.from_ref) {
        (Some(model), None) => w.create(&a.drone_id, model, &a.reason)?,
        (None, Some(from)) => {
            let (from, rev) = reference(from)?;
            w.copy(&a.drone_id, from, rev, &a.reason)?
        }
        _ => return Err(invalid("arguments", "model ou from_ref, l'un des deux")),
    };
    told(&w.report(&a.drone_id, Some(rev))?)
}

fn get(w: &Workspace, a: Get) -> Result<Value> {
    if (a.view == View::Diff) != a.against_ref.is_some() {
        return Err(invalid("against_ref", "va avec view : diff"));
    }
    let (id, rev) = reference(&a.reference)?;
    let items = match a.view {
        View::Report => return told(&w.report(id, rev)?),
        View::Diff => {
            return compare(
                w,
                &Compare {
                    reference: a.reference,
                    against_ref: a.against_ref.unwrap_or_default(),
                },
            );
        }
        View::Sheet => {
            let (rev, sheet) = w.read(id, rev)?;
            return Ok(sheet_of(rev, &sheet));
        }
        View::Provenance => {
            let report = w.report(id, rev)?;
            let fields = report.flight.into_iter().flat_map(|f| f.fields);
            fields
                .map(|(name, p)| json!({ "field": name, "src": p.src, "sigma": p.sigma }))
                .collect()
        }
        View::History => {
            let short = |text: &str| text.chars().take(MAX_WHY).collect::<String>();
            let notes = w.history(id)?.into_iter().rev();
            notes
                .map(|n| json!({ "rev": n.rev, "unix_s": n.unix_s, "free_text": short(&n.why) }))
                .collect()
        }
    };
    Ok(page(items, a.cursor))
}

fn sheet_of(rev: u32, s: &Sheet) -> Value {
    json!({ "rev": rev, "from": s.from, "placed": s.placed, "misc": s.misc,
        "yaw_motors_reversed": s.yaw_motors_reversed,
        "free_text": { "name": s.name, "published_mass": s.published_mass } })
}

fn edit(w: &Workspace, a: Edit) -> Result<Value> {
    if a.changes.is_empty() || a.changes.len() > MAX_CHANGES {
        let message = format!("de 1 à {MAX_CHANGES} changements");
        return Err(Refusal::coded("LIMIT_EXCEEDED", "changes", message));
    }
    let changes: Vec<_> = a
        .changes
        .into_iter()
        .map(|c| Change {
            slot: c.slot,
            part: c.part,
            pos_m: c.pos_m,
            rot_deg: c.rot_deg,
        })
        .collect();
    let after = w.edit(&a.drone_id, a.base_rev, &changes, &a.reason, a.dry_run)?;
    let before = w.report(&a.drone_id, Some(a.base_rev))?;
    let rev = if a.dry_run { a.base_rev } else { after.rev };
    let mut out = json!({ "rev": rev, "dry_run": a.dry_run, "difference": gap(&before, &after) });
    out["report"] = told(&after)?;
    out["report"]["rev"] = json!(rev);
    Ok(out)
}

fn compare(w: &Workspace, a: &Compare) -> Result<Value> {
    let report = |text: &str| {
        let (id, rev) = reference(text)?;
        w.report(id, rev)
    };
    let (one, two) = (report(&a.reference)?, report(&a.against_ref)?);
    let short = |r: &Report| {
        let f = r.flight.as_ref();
        json!({ "ref": format!("{}@{}", r.id, r.rev), "level": r.level, "mass_kg": r.mass_kg,
            "thrust_to_weight": f.map(|f| f.thrust_to_weight),
            "max_current_a": f.map(|f| f.max_current_a),
            "hover_command": f.and_then(|f| f.hover_command),
            "endurance_s": f.map(|f| &f.endurance_s), "src": f.map(|f| f.src),
            "refusals": f.map(|f| &f.refusals), "no_flight": r.no_flight })
    };
    Ok(json!({ "a": short(&one), "b": short(&two), "difference": gap(&one, &two) }))
}

fn validate(b: &Bench, a: &Validate) -> Result<Value> {
    let flown = b.workspace.validate(&a.drone_id, &b.programs, &|| false)?;
    let passed = flown.reasons.is_empty();
    let verdict = if passed {
        "vol simulé réussi : fabrication vérifiée, pas le réalisme ; non calé"
    } else {
        "vol simulé raté"
    };
    Ok(
        json!({ "ref": format!("{}@{}", a.drone_id, flown.rev), "rev": flown.rev, "passed": passed,
        "verdict": verdict, "calibrated": false, "reasons": flown.reasons, "flight_log": flown.lines }),
    )
}

fn publish(w: &Workspace, a: &Publish) -> Result<Value> {
    let ready = w.ready(&a.drone_id, a.base_rev, &a.version)?;
    // Entre apostrophes : le chemin peut contenir une espace.
    let quoted = |path: &str| format!("'{}'", path.replace('\'', r"'\''"));
    let program = std::env::current_exe().map_err(|e| Refusal::coded("IO", "", e.to_string()))?;
    let program = program.display().to_string();
    // Ce que Linux ajoute quand le programme a été recompilé depuis.
    let program = program.strip_suffix(" (deleted)").unwrap_or(&program);
    let command = format!(
        "{} publish {} {} --base-rev {} --workspace {}",
        quoted(program),
        a.drone_id,
        a.version,
        a.base_rev,
        quoted(&w.root().display().to_string())
    );
    Ok(
        json!({ "published": ready.published, "ref": format!("{}@{}", a.drone_id, a.base_rev),
        "alerts": ["drone non calé sur de vrais vols"], "command_for_user": command }),
    )
}

/// Quoi faire, par code.
fn fix(code: &str) -> &'static str {
    match code {
        "REV_CONFLICT" => {
            "relire le drone par drone_get, puis recommencer sur sa dernière révision"
        }
        "NOT_FOUND" => "chercher le bon nom par drone_catalog",
        "CHECK_FAILED" => "corriger d'après `refusals` de drone_get, vue report",
        "VALIDATION_FAILED" => "drone_validate d'abord, sur cette révision",
        "VERSION_EXISTS" => "choisir un numéro de version plus grand",
        "LIMIT_EXCEEDED" => "réduire la demande",
        "BUSY" => "réessayer dans une à deux minutes",
        "NO_PROGRAM" => {
            "prévenir l'utilisateur : lancer le serveur depuis la racine du dépôt, ou avec --betaflight"
        }
        "NO_ISOLATION" => {
            "ne pas insister : dire à l'utilisateur que son système ne permet pas ce vol"
        }
        "IO" | "UNSAFE_FOLDER" | "INTERNAL" => "ne pas insister : prévenir l'utilisateur",
        _ => "corriger la partie citée, d'après drone_catalog et drone_get, vue sheet",
    }
}

pub fn refusal(e: &Refusal) -> Value {
    let (code, path) = match e {
        Refusal::Usage(_) => ("USAGE", ""),
        Refusal::Refused(_) => ("INVALID_OP", ""),
        Refusal::Coded { code, path, .. } => (*code, path.as_str()),
    };
    let short = |text: &str| text.chars().take(500).collect::<String>();
    json!({ "code": code, "path": short(path), "message": short(&e.to_string()), "fix": fix(code),
        "retryable": matches!(code, "BUSY" | "REV_CONFLICT") })
}

/// Rend visible tout caractère caché, d'où qu'il vienne : une ancienne fiche peut en contenir.
fn readable(value: Value) -> Value {
    match value {
        Value::String(s) => Value::String(content_id::visible(&s)),
        Value::Array(list) => list.into_iter().map(readable).collect(),
        Value::Object(fields) => fields.into_iter().map(|(k, v)| (k, readable(v))).collect(),
        other => other,
    }
}

const _: () = assert!(MAX_WHY == 200, "annoncé dans les schémas");
