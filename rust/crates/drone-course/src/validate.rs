use std::collections::HashSet;

use crate::{Course, CourseError, Gate, GateKind, MAX_GATES, MAX_PASSES, SCHEMA};

type Result = std::result::Result<(), CourseError>;

fn check(ok: bool, field: impl Into<String>, reason: &'static str) -> Result {
    if ok {
        return Ok(());
    }
    Err(CourseError::Invalid {
        field: field.into(),
        reason,
    })
}

/// Au-delà, aucune mesure n'a de sens.
const MAX_M: f64 = 1e6;

// Dans tous ces contrôles, un NaN rend la comparaison fausse : il est refusé.

fn azimuth(value: f64, field: String) -> Result {
    let ok = (-360.0..=360.0).contains(&value);
    check(ok, field, "doit être entre -360 et 360")
}

fn point(value: &[f64; 3], field: String) -> Result {
    let ok = value.iter().all(|v| v.abs() <= MAX_M);
    let reason = "contient une valeur non finie, ou de plus de 1 000 km";
    check(ok, field, reason)
}

fn length(value: f64, field: String) -> Result {
    let ok = value > 0.0 && value <= MAX_M;
    check(ok, field, "doit être positif, et de 1 000 km au plus")
}

pub fn validate(course: &Course) -> Result {
    if course.schema != SCHEMA {
        return Err(CourseError::UnknownSchema(course.schema));
    }
    let count = |count, max, field| check(count <= max, field, "contient trop d'éléments");
    count(course.gates.len(), MAX_GATES, "gates")?;
    count(course.passes.len(), MAX_PASSES, "passes")?;
    point(&course.start.position_m, "start.position_m".into())?;
    azimuth(course.start.azimuth_deg, "start.azimuth_deg".into())?;

    let mut ids = HashSet::new();
    for (i, g) in course.gates.iter().enumerate() {
        gate(g, &format!("gates[{i}]"))?;
        check(
            ids.insert(g.id.as_str()),
            format!("gates[{i}].id"),
            "est déjà utilisé",
        )?;
    }
    for (i, p) in course.passes.iter().enumerate() {
        check(
            ids.contains(p.gate.as_str()),
            format!("passes[{i}].gate"),
            "désigne un portique absent",
        )?;
    }
    // Sans passage, seul zéro a un sens.
    check(
        course.finish < course.passes.len().max(1),
        "finish",
        "désigne un passage absent",
    )?;
    check(
        course.default_laps >= 1 || course.passes.is_empty(),
        "default_laps",
        "vaut 0, vol libre, mais il y a des passages",
    )
}

fn gate(g: &Gate, at: &str) -> Result {
    check(!g.id.is_empty(), format!("{at}.id"), "est vide")?;
    point(&g.center_m, format!("{at}.center_m"))?;
    azimuth(g.azimuth_deg, format!("{at}.azimuth_deg"))?;
    check(
        (-90.0..=90.0).contains(&g.tilt_deg),
        format!("{at}.tilt_deg"),
        "doit être entre -90 et 90",
    )?;
    check(
        g.kind == GateKind::Gate || g.tilt_deg == 0.0,
        format!("{at}.tilt_deg"),
        "doit valoir 0 pour un drapeau ou une haie",
    )?;
    length(g.width_m, format!("{at}.width_m"))?;
    length(g.height_m, format!("{at}.height_m"))?;
    check(
        g.side.is_some() == (g.kind == GateKind::Flag),
        format!("{at}.side"),
        "est obligatoire pour un drapeau et interdit sinon",
    )
}
