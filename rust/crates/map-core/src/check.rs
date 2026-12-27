use crate::document::{LayerContent, Op, Override, SCHEMA};
use crate::interior::{MIN_ROOM_M, rooms_fit};
use crate::layout::mm;
use crate::overrides::layer_of;
use crate::terrain::{APRON_M, Rect, footprint};
use crate::{Code, Document, Element, Kind, MapError};
use drone_course::{MAX_GATES, MAX_PASSES};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;

type Result = std::result::Result<(), MapError>;

const MAX_LAYERS: usize = 100;
const MAX_OVERRIDES: usize = 10_000;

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
    within(d.size_m[0], 4.0..=1_000.0, "size_m[0]")?;
    within(d.size_m[1], 4.0..=1_000.0, "size_m[1]")?;

    at_most(d.layers.len(), MAX_LAYERS, "layers")?;
    let mut names = HashSet::new();
    for (i, layer) in d.layers.iter().enumerate() {
        let path = format!("layers[{i}]");
        id(&layer.id, &format!("{path}.id"))?;
        let free = layer.id != "course" && names.insert(layer.id.as_str());
        ensure(free, &format!("{path}.id"), || {
            format!("{} est déjà utilisé ou réservé", layer.id)
        })?;
        let terrain = matches!(
            layer.content,
            LayerContent::Flat(_) | LayerContent::Noise(_)
        );
        ensure(terrain == (i == 0), &path, || {
            "la première couche est le terrain, et lui seul".into()
        })?;
        content(&layer.content, d.size_m, &format!("{path}.params"))?;
    }
    ensure(!d.layers.is_empty(), "layers", || {
        "doit commencer par un terrain".into()
    })?;
    buildings_apart(d)?;
    at_most(d.overrides.len(), MAX_OVERRIDES, "overrides")?;
    let mut names = HashSet::new();
    for (i, o) in d.overrides.iter().enumerate() {
        let path = format!("overrides[{i}]");
        id(&o.id, &format!("{path}.id"))?;
        ensure(names.insert(o.id.as_str()), &format!("{path}.id"), || {
            format!("{} est déjà utilisé", o.id)
        })?;
        retouch(o, &d.layers[0].id, &path)?;
    }

    let c = &d.course;
    ensure(c.laps <= 100, "course.laps", || {
        "doit être entre 1 et 100, ou 0 pour le vol libre".into()
    })?;
    ensure(c.laps > 0 || c.passes.is_empty(), "course.laps", || {
        "vaut 0, vol libre, mais il y a des passages : ôter les passages, ou donner un nombre de tours".into()
    })?;
    within(c.target_lap_s, 1.0..=3_600.0, "course.target_lap_s")?;
    within(c.v_max_mps, 1.0..=100.0, "course.v_max_mps")?;
    inside(c.start.xy_m, d.size_m, "course.start.xy_m")?;
    within(c.start.yaw_deg, -360.0..=360.0, "course.start.yaw_deg")?;

    at_most(c.elements.len(), MAX_GATES, "course.elements")?;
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

fn content(content: &LayerContent, size: [f64; 2], path: &str) -> Result {
    let at = |field: &str| format!("{path}.{field}");
    let height = |h| within(h, -100.0..=1_000.0, &at("height_m"));
    match content {
        LayerContent::Flat(p) => height(p.height_m),
        LayerContent::Noise(p) => {
            height(p.height_m)?;
            within(p.amp_m, 0.0..=30.0, &at("amp_m"))?;
            // Plus serré, la maille de 2 m ne suivrait plus la forme.
            within(p.scale_m, 20.0..=500.0, &at("scale_m"))
        }
        LayerContent::Bando(p) => {
            for (k, bays) in p.bays.into_iter().enumerate() {
                let count = at(&format!("bays[{k}]"));
                within(bays.into(), 1.0..=30.0, &count)?;
            }
            within(p.floors.into(), 1.0..=10.0, &at("floors"))?;
            within(p.bay_m, 4.0..=10.0, &at("bay_m"))?;
            within(p.floor_height_m, 3.0..=8.0, &at("floor_height_m"))?;
            within(p.yaw_deg, -360.0..=360.0, &at("yaw_deg"))?;
            within(p.openings, 0.0..=1.0, &at("openings"))?;
            within(p.holes, 0.0..=1.0, &at("holes"))?;
            within(p.partitions, 0.0..=1.0, &at("partitions"))?;
            within(p.props, 0.0..=1.0, &at("props"))?;
            if let Some(stairs) = p.stairs {
                ensure((0..2).all(|k| stairs[k] < p.bays[k]), &at("stairs"), || {
                    "désigne une travée absente".into()
                })?;
            }
            building_inside(content, size, &at("xy_m"))
        }
        LayerContent::Interior(p) => {
            within(p.size_m[0], 4.0..=60.0, &at("size_m[0]"))?;
            within(p.size_m[1], 4.0..=60.0, &at("size_m[1]"))?;
            within(p.ceiling_m, 2.2..=8.0, &at("ceiling_m"))?;
            within(p.yaw_deg, -360.0..=360.0, &at("yaw_deg"))?;
            within(p.furniture, 0.0..=1.0, &at("furniture"))?;
            ensure(p.rooms.len() == 1, &at("rooms"), || {
                "doit contenir un seul niveau pour l'instant".into()
            })?;
            ensure((1..=2).contains(&p.rooms[0].len()), &at("rooms[0]"), || {
                "doit contenir 1 ou 2 pièces pour l'instant".into()
            })?;
            ensure(rooms_fit(p), &at("rooms"), || {
                format!("pièce trop petite : {MIN_ROOM_M} m de côté au moins")
            })?;
            building_inside(content, size, &at("xy_m"))
        }
        LayerContent::Cable(p) => {
            ensure((2..=100).contains(&p.points.len()), &at("points"), || {
                "doit contenir 2 à 100 ancrages".into()
            })?;
            for (i, &[x, y, h]) in p.points.iter().enumerate() {
                let point = at(&format!("points[{i}]"));
                inside([x, y], size, &point)?;
                within(h, 0.1..=200.0, &format!("{point}[2]"))?;
                if i > 0 {
                    let [a, b, _] = p.points[i - 1];
                    let far = (x - a).abs().max((y - b).abs()) >= 0.5;
                    ensure(far, &point, || "est à moins de 0,5 m du précédent".into())?;
                }
            }
            within(p.sag_m, 0.0..=20.0, &at("sag_m"))?;
            within(p.radius_m, 0.003..=0.1, &at("radius_m"))
        }
    }
}

fn building_inside(content: &LayerContent, size: [f64; 2], path: &str) -> Result {
    for corner in footprint(content).iter().flat_map(Rect::corners) {
        // Au millimètre : une maison tournée d'un quart de tour peut remplir sa carte.
        inside(corner.map(mm), size.map(mm), path).map_err(|e| {
            let message = format!("le bâtiment sort de la carte : un angle {}", e.message);
            MapError::new(Code::InvalidOp, path, message)
        })?;
    }
    Ok(())
}

/// Chaque bâtiment a son propre sol plat, qui le dépasse un peu.
fn buildings_apart(d: &Document) -> Result {
    let mut seen: Vec<(&str, Rect)> = vec![];
    for (i, layer) in d.layers.iter().enumerate() {
        let Some(rect) = footprint(&layer.content) else {
            continue;
        };
        for (other, there) in &seen {
            ensure(
                !rect.closer_than(there, 2.0 * APRON_M),
                &format!("layers[{i}].params.xy_m"),
                || format!("à moins de {} m du bâtiment {other}", 2.0 * APRON_M),
            )?;
        }
        seen.push((&layer.id, rect));
    }
    Ok(())
}

fn retouch(o: &Override, terrain: &str, path: &str) -> Result {
    let at = |field: &str| format!("{path}.{field}");
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_-/".contains(&b);
    let layer = layer_of(&o.target);
    ensure(
        o.target.len() <= 96
            && o.target.bytes().all(allowed)
            && o.target.contains('/')
            && o.target.split('/').all(|part| !part.is_empty()),
        &at("target"),
        || "clé d'objet attendue, comme hangar/e0/t1_0/sud".into(),
    )?;
    ensure(layer != "course" && layer != terrain, &at("target"), || {
        "seul le décor se retouche : ni le parcours, ni le terrain".into()
    })?;
    let piece = matches!(o.op, Op::Replace | Op::Add);
    ensure(o.size_m.is_some() == piece, &at("size_m"), || {
        "est obligatoire pour replace et add, interdit sinon".into()
    })?;
    ensure(piece || o.opening.is_none(), &at("opening"), || {
        "est réservé à replace et add".into()
    })?;
    let placed = matches!(o.op, Op::Move | Op::Add);
    ensure(
        placed || o.offset_m.is_none() && o.yaw_deg.is_none(),
        path,
        || "offset_m et yaw_deg sont réservés à move et add".into(),
    )?;
    ensure(
        !placed || o.offset_m.is_some() || o.op == Op::Move && o.yaw_deg.is_some(),
        &at("offset_m"),
        || "est obligatoire".into(),
    )?;
    ensure(o.op != Op::Add || o.expect.is_none(), &at("expect"), || {
        "n'a pas de sens pour un ajout".into()
    })?;
    for x in o.offset_m.into_iter().flatten() {
        within(x, -1_000.0..=1_000.0, &at("offset_m"))?;
    }
    within(o.yaw_deg.unwrap_or(0.0), -360.0..=360.0, &at("yaw_deg"))?;
    let Some(size) = o.size_m else {
        return Ok(());
    };
    for x in size {
        within(x, 0.05..=100.0, &at("size_m"))?;
    }
    if let Some(hole) = &o.opening {
        // La limite du contrôle expert.
        within(hole.width_m, 0.9..=size[0] - 0.1, &at("opening.width_m"))?;
        within(hole.height_m, 0.9..=size[2], &at("opening.height_m"))?;
        within(
            hole.bottom_m,
            0.0..=size[2] - hole.height_m,
            &at("opening.bottom_m"),
        )?;
    }
    Ok(())
}
