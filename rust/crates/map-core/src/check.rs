use crate::document::{
    BandoParams, Layer, LayerContent, Op, Override, PieceMaterial, SCHEMA, SolidBranches,
};
use crate::interior::{MIN_ROOM_M, rooms_fit};
use crate::layout::mm;
use crate::overrides::layer_of;
use crate::ranges::{MIN_HOLE_M, MIN_WINDOW_M, ranges};
use crate::terrain::{APRON_M, Rect, footprint};
use crate::{Code, Document, Element, Kind, MapError, bando, forest};
use drone_course::{MAX_GATES, MAX_PASSES};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;

type Result = std::result::Result<(), MapError>;

const MAX_LAYERS: usize = 100;
const MAX_OVERRIDES: usize = 10_000;
/// Lampes ajoutées. Le jeu n'allume que les plus proches du drone. Supposé.
const MAX_LAMPS: usize = 64;
/// Mur gardé de chaque côté d'une fenêtre, et au-dessus.
const MIN_JAMB_M: f64 = 0.1;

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
    if range.contains(&value) {
        return Ok(());
    }
    let allowed = format!("entre {} et {}", range.start(), range.end());
    let message = format!("vaut {value}, attendu {allowed}");
    Err(MapError::new(Code::InvalidOp, path, message).allowing(allowed))
}

/// Contrôle `field`, par exemple `bays[0]`, selon la table [`ranges`].
fn bounded(subject: &str, field: &str, value: f64, parent: &str) -> Result {
    let name = field.split('[').next().unwrap_or(field);
    let range = ranges(subject).iter().find(|r| r.field == name);
    let range = range.expect("borne déclarée dans la table");
    within(value, range.min..=range.max, &format!("{parent}{field}"))
}

fn at_most(count: usize, max: usize, path: &str) -> Result {
    if count <= max {
        return Ok(());
    }
    let message = format!("compte {count} éléments, {max} au plus");
    let e = MapError::new(Code::LimitExceeded, path, message);
    Err(e.allowing(format!("{max} au plus")))
}

/// Identifiant dans une carte. Sans `/` : ce signe sépare les parties d'une clé d'objet.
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

/// Tous les problèmes : un au plus par couche, élément, passage ou retouche.
pub fn document(d: &Document) -> Vec<MapError> {
    if let Err(e) = schema(d.schema_version) {
        return vec![e];
    }
    let c = &d.course;
    let lamps = d.overrides.iter();
    let lamps = lamps.filter(|o| o.material == PieceMaterial::Lamp);
    // Trop long : refusé avant tout examen.
    let counts = [
        at_most(d.layers.len(), MAX_LAYERS, "layers"),
        at_most(d.overrides.len(), MAX_OVERRIDES, "overrides"),
        at_most(lamps.count(), MAX_LAMPS, "overrides[].material"),
        at_most(c.elements.len(), MAX_GATES, "course.elements"),
        at_most(c.passes.len(), MAX_PASSES, "course.passes"),
    ];
    let mut problems: Vec<_> = counts
        .into_iter()
        .filter_map(std::result::Result::err)
        .collect();
    if !problems.is_empty() {
        return problems;
    }
    let mut see = |r: Result| problems.extend(r.err());
    if let Err(e) = content_id::check_part(&d.id) {
        // Un nom ancien, avec une majuscule, reste lisible.
        let old = id(&d.id, "id");
        see(old.map_err(|_| MapError::new(Code::InvalidOp, "id", e.to_string())));
    }
    let readable = (1..=64).contains(&d.name.chars().count()) && !d.name.contains(char::is_control);
    see(ensure(readable, "name", || {
        "doit avoir 1 à 64 caractères affichables".into()
    }));
    // Rendu à un agent comme une valeur : pas de texte libre.
    let number = |p: &str| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let version = d.engine.split('.').count() == 3 && d.engine.split('.').all(number);
    see(ensure(version, "engine", || {
        "doit être un numéro comme 1.2.0".into()
    }));
    for (k, size) in d.size_m.into_iter().enumerate() {
        see(bounded("map", &format!("size_m[{k}]"), size, ""));
    }

    see(ensure(!d.layers.is_empty(), "layers", || {
        "doit commencer par un terrain".into()
    }));
    let mut names = HashSet::new();
    for (i, layer) in d.layers.iter().enumerate() {
        let free = layer.id != "course" && names.insert(layer.id.as_str());
        see(one_layer(d, i, layer, free));
    }
    see(buildings_apart(d));

    let terrain = d.layers.first().map_or("", |l| &l.id);
    let mut names = HashSet::new();
    for (i, o) in d.overrides.iter().enumerate() {
        let path = format!("overrides[{i}]");
        let new = names.insert(o.id.as_str());
        see(id(&o.id, &format!("{path}.id"))
            .and_then(|()| unique(new, &o.id, &path))
            .and_then(|()| retouch(o, terrain, &path)));
    }

    for (field, value) in [
        ("laps", c.laps.into()),
        ("target_lap_s", c.target_lap_s),
        ("v_max_mps", c.v_max_mps),
    ] {
        see(bounded("course", field, value, "course."));
    }
    see(ensure(
        c.laps > 0 || c.passes.is_empty(),
        "course.laps",
        || {
            "vaut 0, vol libre, mais il y a des passages : ôter les passages, ou donner un nombre de tours".into()
        },
    ));
    see(inside(c.start.xy_m, d.size_m, "course.start.xy_m"));
    see(bounded(
        "course",
        "yaw_deg",
        c.start.yaw_deg,
        "course.start.",
    ));

    let mut kinds = HashMap::new();
    for (i, e) in c.elements.iter().enumerate() {
        let path = format!("course.elements[{i}]");
        let new = kinds.insert(e.id.as_str(), e.kind).is_none();
        see(element(e, d.size_m, &path).and_then(|()| unique(new, &e.id, &path)));
    }

    for (i, p) in c.passes.iter().enumerate() {
        see(ensure(
            kinds.contains_key(p.element.as_str()),
            &format!("course.passes[{i}].use"),
            || format!("cite {:?}, qui n'existe pas", p.element),
        ));
    }
    let finish = c.passes.get(c.finish);
    see(ensure(
        finish.is_some() || (c.passes.is_empty() && c.finish == 0),
        "course.finish",
        || "désigne un passage absent".into(),
    ));
    let waypoint = finish.is_some_and(|p| kinds.get(p.element.as_str()) == Some(&Kind::Waypoint));
    see(ensure(!waypoint, "course.finish", || {
        "ne peut pas être un point de contournement".into()
    }));
    problems
}

fn unique(new: bool, id: &str, path: &str) -> Result {
    ensure(new, &format!("{path}.id"), || {
        format!("{id} est déjà utilisé")
    })
}

fn one_layer(d: &Document, i: usize, layer: &Layer, free: bool) -> Result {
    let path = format!("layers[{i}]");
    id(&layer.id, &format!("{path}.id"))?;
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
    content(&layer.content, d.size_m, &format!("{path}.params"))
}

fn element(e: &Element, size: [f64; 2], path: &str) -> Result {
    let at = |field: &str| format!("{path}.{field}");
    id(&e.id, &at("id"))?;
    inside(e.xy_m, size, &at("xy_m"))?;
    let bounded = |field, value| bounded("element", field, value, &format!("{path}."));
    bounded("center_height_m", e.center_height_m)?;

    let solid = e.kind != Kind::Waypoint;
    for (field, value) in [
        ("width_m", e.width_m),
        ("opening_height_m", e.opening_height_m),
        ("yaw_deg", e.yaw_deg),
    ] {
        ensure(value.is_some() == solid, &at(field), || {
            if solid {
                "est obligatoire"
            } else {
                "n'a pas de sens pour un waypoint"
            }
            .into()
        })?;
        value.map_or(Ok(()), |v| bounded(field, v))?;
    }
    let pitch = e.pitch_deg.unwrap_or(0.0);
    bounded("pitch_deg", pitch)?;
    ensure(
        pitch == 0.0 || e.kind == Kind::Gate,
        &at("pitch_deg"),
        || "est réservé aux portiques".into(),
    )?;
    if let Some(bar) = e.bar_m {
        bounded("bar_m", bar)?;
        ensure(e.kind == Kind::Gate, &at("bar_m"), || {
            "est réservé aux portiques".into()
        })?;
    }
    ensure(
        e.side.is_some() == (e.kind == Kind::Flag),
        &at("side"),
        || "est obligatoire pour un drapeau et interdit sinon".into(),
    )
}

fn content(content: &LayerContent, size: [f64; 2], path: &str) -> Result {
    let at = |field: &str| format!("{path}.{field}");
    let parent = format!("{path}.");
    let bounded = |field: &str, value| bounded(content.generator(), field, value, &parent);
    match content {
        LayerContent::Flat(p) => bounded("height_m", p.height_m),
        LayerContent::Noise(p) => {
            bounded("height_m", p.height_m)?;
            bounded("amp_m", p.amp_m)?;
            // Plus serré, la maille de 2 m ne suivrait plus la forme.
            bounded("scale_m", p.scale_m)
        }
        LayerContent::Bando(p) => {
            for (k, bays) in p.bays.into_iter().enumerate() {
                bounded(&format!("bays[{k}]"), bays.into())?;
            }
            bounded("floors", p.floors.into())?;
            bounded("bay_m", p.bay_m)?;
            bounded("floor_height_m", p.floor_height_m)?;
            bounded("yaw_deg", p.yaw_deg)?;
            bounded("openings", p.openings)?;
            bounded("holes", p.holes)?;
            bounded("partitions", p.partitions)?;
            bounded("props", p.props)?;
            if let Some(stairs) = p.stairs {
                ensure((0..2).all(|k| stairs[k] < p.bays[k]), &at("stairs"), || {
                    "désigne une travée absente".into()
                })?;
            }
            bando_options(p, path)?;
            building_inside(content, size, &at("xy_m"))
        }
        LayerContent::Interior(p) => {
            bounded("size_m[0]", p.size_m[0])?;
            bounded("size_m[1]", p.size_m[1])?;
            bounded("ceiling_m", p.ceiling_m)?;
            bounded("yaw_deg", p.yaw_deg)?;
            bounded("furniture", p.furniture)?;
            ensure(p.rooms.len() == 1, &at("rooms"), || {
                "doit contenir un seul niveau pour l'instant".into()
            })?;
            let count = p.rooms[0].len();
            if let Some(width) = p.corridor_m {
                bounded("corridor_m", width)?;
                ensure((3..=8).contains(&count), &at("rooms[0]"), || {
                    "doit contenir 3 à 8 pièces autour d'un couloir".into()
                })?;
            }
            let few = p.corridor_m.is_some() || (1..=2).contains(&count);
            ensure(few, &at("rooms[0]"), || {
                "doit contenir 1 ou 2 pièces, ou 3 à 8 avec corridor_m".into()
            })?;
            ensure(rooms_fit(p), &at("rooms"), || {
                format!("pièce trop petite : {MIN_ROOM_M} m de côté au moins")
            })?;
            building_inside(content, size, &at("xy_m"))
        }
        LayerContent::Forest(p) => {
            bounded("density_per_ha", p.density_per_ha)?;
            bounded("corridor_m", p.corridor_m)?;
            bounded("trunk_radius_m", p.trunk_radius_m)?;
            let thick = p.trunk_radius_m >= forest::SOLID_RADIUS_M;
            ensure(
                p.solid_branches == SolidBranches::None || thick,
                &at("trunk_radius_m"),
                || {
                    format!(
                        "vaut {}, {} au moins avec solid_branches : plus fins, les hauts d'arbres serrent trop de triangles au même endroit",
                        p.trunk_radius_m,
                        forest::SOLID_RADIUS_M
                    )
                },
            )?;
            let most = forest::densest(p.trunk_radius_m);
            ensure(p.density_per_ha <= most, &at("density_per_ha"), || {
                format!(
                    "vaut {}, mais des troncs de {} m de rayon ne tiennent pas à plus de {} par hectare",
                    p.density_per_ha,
                    p.trunk_radius_m,
                    most.floor()
                )
            })?;
            bounded("clear_trunk_m", p.clear_trunk_m)?;
            bounded("fallen_trunks", p.fallen_trunks.into())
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
            bounded("sag_m", p.sag_m)?;
            bounded("radius_m", p.radius_m)
        }
    }
}

/// Options vides par défaut d'un bâtiment abandonné.
fn bando_options(p: &BandoParams, path: &str) -> Result {
    let at = |field: String| format!("{path}.{field}");
    for (i, height) in p.floor_heights_m.iter().enumerate() {
        let field = format!("floor_heights_m[{i}]");
        bounded("building.bando", &field, *height, &format!("{path}."))?;
    }
    let count = p.floor_heights_m.len();
    ensure(
        count == 0 || count == p.floors as usize,
        &at("floor_heights_m".into()),
        || format!("compte {count} hauteurs pour {} étages", p.floors),
    )?;

    at_most(p.windows.len(), 8, &at("windows".into()))?;
    let clear = bando::lowest_wall(p);
    for (i, w) in p.windows.iter().enumerate() {
        let parent = at(format!("windows[{i}]."));
        for (field, value) in [
            ("width_m", w.width_m),
            ("height_m", w.height_m),
            ("bottom_m", w.bottom_m),
            ("share", w.share),
        ] {
            bounded("building.bando.windows", field, value, &parent)?;
        }
        let widest = bando::wall_length(p) - 2.0 * MIN_JAMB_M;
        within(
            w.width_m,
            MIN_WINDOW_M..=widest,
            &format!("{parent}width_m"),
        )?;
        // Le bord bas d'abord : trop haut, aucune hauteur de fenêtre ne conviendrait.
        let room = clear - MIN_JAMB_M;
        within(
            w.bottom_m,
            0.0..=mm(room - MIN_WINDOW_M),
            &format!("{parent}bottom_m"),
        )?;
        let highest = mm(room - w.bottom_m);
        within(
            w.height_m,
            MIN_WINDOW_M..=highest,
            &format!("{parent}height_m"),
        )?;
    }

    bounded("building.bando", "broken", p.broken, &format!("{path}."))?;
    at_most(p.collapses.len(), 4, &at("collapses".into()))?;
    for (i, c) in p.collapses.iter().enumerate() {
        let within_bays = (0..2).all(|k| (1..=p.bays[k]).contains(&c.bays[k]));
        ensure(within_bays, &at(format!("collapses[{i}].bays")), || {
            format!("doit aller de 1 à {} et de 1 à {}", p.bays[0], p.bays[1])
        })?;
        ensure(
            c.floor < p.floors,
            &at(format!("collapses[{i}].floor")),
            || format!("désigne un étage absent, {} au plus", p.floors - 1),
        )?;
    }

    at_most(p.shafts.len(), 16, &at("shafts".into()))?;
    for (i, s) in p.shafts.iter().enumerate() {
        ensure(
            (0..2).all(|k| s.bay[k] < p.bays[k]),
            &at(format!("shafts[{i}].bay")),
            || "désigne une travée absente".into(),
        )?;
        ensure(
            s.slabs[0] <= s.slabs[1] && s.slabs[1] < p.floors,
            &at(format!("shafts[{i}].slabs")),
            || {
                format!(
                    "doit aller du bas vers le haut, entre 0 et {}",
                    p.floors - 1
                )
            },
        )?;
    }
    Ok(())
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
    let parent = format!("{path}.");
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
    ensure(
        piece || o.material == PieceMaterial::default(),
        &at("material"),
        || "est réservé à replace et add".into(),
    )?;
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
    // La forme rendue par `Object::fingerprint`.
    let print = |text: &String| {
        let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        let digits = text.strip_prefix("b3:");
        digits.is_some_and(|d| d.len() == 32 && d.bytes().all(hex))
    };
    ensure(o.expect.as_ref().is_none_or(print), &at("expect"), || {
        "doit être une empreinte donnée par la liste des objets".into()
    })?;
    for x in o.offset_m.into_iter().flatten() {
        bounded("override", "offset_m", x, &parent)?;
    }
    bounded("override", "yaw_deg", o.yaw_deg.unwrap_or(0.0), &parent)?;
    let Some(size) = o.size_m else {
        return Ok(());
    };
    for x in size {
        bounded("override", "size_m", x, &parent)?;
    }
    if let Some(hole) = &o.opening {
        let width = MIN_HOLE_M..=size[0] - 0.1;
        within(hole.width_m, width, &at("opening.width_m"))?;
        within(hole.height_m, MIN_HOLE_M..=size[2], &at("opening.height_m"))?;
        within(
            hole.bottom_m,
            0.0..=size[2] - hole.height_m,
            &at("opening.bottom_m"),
        )?;
    }
    Ok(())
}
