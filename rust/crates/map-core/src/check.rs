use crate::document::SCHEMA;
use crate::{Code, Document, Element, Kind, MapError};
use std::collections::HashMap;
use std::ops::RangeInclusive;

type Result = std::result::Result<(), MapError>;

const MAX_LAYERS: usize = 100;
const MAX_ELEMENTS: usize = 1_000;
const MAX_PASSES: usize = 10_000;

pub fn schema(version: u32) -> Result {
    ensure(version == SCHEMA, "schema_version", || {
        format!("vaut {version}, seul le schéma {SCHEMA} est lu")
    })
}

fn ensure(ok: bool, path: &str, message: impl FnOnce() -> String) -> Result {
    if ok {
        return Ok(());
    }
    Err(MapError::new(Code::InvalidOp, path, message()))
}

/// Un NaN n'est dans aucun intervalle : il est refusé.
fn within(value: f64, range: RangeInclusive<f64>, path: &str) -> Result {
    ensure(range.contains(&value), path, || {
        format!(
            "vaut {value}, attendu entre {} et {}",
            range.start(),
            range.end()
        )
    })
}

fn at_most(count: usize, max: usize, path: &str) -> Result {
    if count <= max {
        return Ok(());
    }
    let message = format!("compte {count} éléments, {max} au plus");
    Err(MapError::new(Code::LimitExceeded, path, message))
}

/// Sans `/` : ce signe sépare les parties d'une clé d'objet.
fn id(value: &str, path: &str) -> Result {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    ensure(
        (1..=48).contains(&value.len()) && value.bytes().all(allowed),
        path,
        || "doit avoir 1 à 48 lettres sans accent, chiffres, _ ou -".into(),
    )
}

fn inside(xy: [f64; 2], size: [f64; 2], path: &str) -> Result {
    within(xy[0], 0.0..=size[0], &format!("{path}[0]"))?;
    within(xy[1], 0.0..=size[1], &format!("{path}[1]"))
}

pub fn document(d: &Document) -> Result {
    schema(d.schema_version)?;
    id(&d.id, "id")?;
    let readable = (1..=64).contains(&d.name.chars().count()) && !d.name.contains(char::is_control);
    ensure(readable, "name", || {
        "doit avoir 1 à 64 caractères affichables".into()
    })?;
    within(d.size_m[0], 10.0..=1_000.0, "size_m[0]")?;
    within(d.size_m[1], 10.0..=1_000.0, "size_m[1]")?;

    at_most(d.layers.len(), MAX_LAYERS, "layers")?;
    ensure(d.layers.len() == 1, "layers", || {
        "doit contenir un terrain, et un seul".into()
    })?;
    for (i, layer) in d.layers.iter().enumerate() {
        id(&layer.id, &format!("layers[{i}].id"))?;
        let height = format!("layers[{i}].params.height_m");
        within(layer.params.height_m, -100.0..=1_000.0, &height)?;
    }

    let c = &d.course;
    ensure((1..=100).contains(&c.laps), "course.laps", || {
        "doit être entre 1 et 100".into()
    })?;
    within(c.target_lap_s, 1.0..=3_600.0, "course.target_lap_s")?;
    within(c.v_max_mps, 1.0..=100.0, "course.v_max_mps")?;
    inside(c.start.xy_m, d.size_m, "course.start.xy_m")?;
    within(c.start.yaw_deg, -360.0..=360.0, "course.start.yaw_deg")?;

    at_most(c.elements.len(), MAX_ELEMENTS, "course.elements")?;
    let mut kinds = HashMap::new();
    for (i, e) in c.elements.iter().enumerate() {
        let path = format!("course.elements[{i}]");
        element(e, d.size_m, &path)?;
        let new = kinds.insert(e.id.as_str(), e.kind).is_none();
        ensure(new, &format!("{path}.id"), || {
            format!("{} est déjà utilisé", e.id)
        })?;
    }

    at_most(c.passes.len(), MAX_PASSES, "course.passes")?;
    for (i, p) in c.passes.iter().enumerate() {
        ensure(
            kinds.contains_key(p.element.as_str()),
            &format!("course.passes[{i}].use"),
            || format!("cite {:?}, qui n'existe pas", p.element),
        )?;
    }
    let finish = c.passes.get(c.finish);
    ensure(
        finish.is_some() || (c.passes.is_empty() && c.finish == 0),
        "course.finish",
        || "désigne un passage absent".into(),
    )?;
    let counted = finish.is_none_or(|p| kinds[p.element.as_str()] != Kind::Waypoint);
    ensure(counted, "course.finish", || {
        "ne peut pas être un point de contournement".into()
    })
}

fn element(e: &Element, size: [f64; 2], path: &str) -> Result {
    let at = |field: &str| format!("{path}.{field}");
    id(&e.id, &at("id"))?;
    inside(e.xy_m, size, &at("xy_m"))?;
    within(e.center_height_m, 0.0..=200.0, &at("center_height_m"))?;

    let solid = e.kind != Kind::Waypoint;
    for (field, value, range) in [
        ("width_m", e.width_m, 0.05..=50.0),
        ("opening_height_m", e.opening_height_m, 0.05..=50.0),
        ("yaw_deg", e.yaw_deg, -360.0..=360.0),
    ] {
        ensure(value.is_some() == solid, &at(field), || {
            if solid {
                "est obligatoire"
            } else {
                "n'a pas de sens pour un waypoint"
            }
            .into()
        })?;
        value.map_or(Ok(()), |v| within(v, range, &at(field)))?;
    }
    let pitch = e.pitch_deg.unwrap_or(0.0);
    within(pitch, -90.0..=90.0, &at("pitch_deg"))?;
    ensure(
        pitch == 0.0 || e.kind == Kind::Gate,
        &at("pitch_deg"),
        || "est réservé aux portiques".into(),
    )?;
    ensure(
        e.side.is_some() == (e.kind == Kind::Flag),
        &at("side"),
        || "est obligatoire pour un drapeau et interdit sinon".into(),
    )
}
