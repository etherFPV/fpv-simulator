//! Document vu comme une liste de parties nommées, pour le lire par pages et le comparer.
use crate::Document;
use serde::Serialize;
use serde_json::{Value, json};

/// Passages par partie.
const PASSES: usize = 50;

/// Parties dans l'ordre du document : `name`, `layers/hangar`, `elements/g01`…
pub fn entries(d: &Document) -> Vec<(String, Value)> {
    fn to(value: &impl Serialize) -> Value {
        // Des types simples, à clés textuelles : l'écriture ne peut pas échouer.
        serde_json::to_value(value).unwrap_or_default()
    }
    let c = &d.course;
    let mut all: Vec<(String, Value)> = vec![
        ("name".into(), json!(d.name)),
        ("seed".into(), json!(d.seed)),
        ("engine".into(), json!(d.engine)),
        ("size_m".into(), json!(d.size_m)),
        ("profile".into(), to(&d.profile)),
    ];
    all.extend(d.layers.iter().map(|l| (format!("layers/{}", l.id), to(l))));
    all.extend([
        ("course/laps".into(), json!(c.laps)),
        ("course/target_lap_s".into(), json!(c.target_lap_s)),
        ("course/v_max_mps".into(), json!(c.v_max_mps)),
        ("course/start".into(), to(&c.start)),
    ]);
    let elements = c.elements.iter();
    all.extend(elements.map(|e| (format!("elements/{}", e.id), to(e))));
    for (k, part) in c.passes.chunks(PASSES).enumerate() {
        all.push((format!("passes/{}", k * PASSES), to(&part)));
    }
    all.push(("course/finish".into(), json!(c.finish)));
    let overrides = d.overrides.iter();
    all.extend(overrides.map(|o| (format!("overrides/{}", o.id), to(o))));
    all
}

/// Remplace un rang par l'identifiant : `course.elements[2].width_m` devient
/// `elements/g03.width_m`. Un auteur ne connaît pas les rangs.
pub fn named_path(d: &Document, path: &str) -> String {
    let find = || {
        let (list, rest) = path.split_once('[')?;
        let (rank, rest) = rest.split_once(']')?;
        let rank: usize = rank.parse().ok()?;
        let (name, id) = match list {
            "layers" => (list, &d.layers.get(rank)?.id),
            "overrides" => (list, &d.overrides.get(rank)?.id),
            "course.elements" => ("elements", &d.course.elements.get(rank)?.id),
            _ => return None,
        };
        Some(format!("{name}/{id}{rest}"))
    };
    find().unwrap_or_else(|| path.into())
}
