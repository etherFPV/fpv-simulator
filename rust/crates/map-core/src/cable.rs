//! Câble tendu entre des ancrages, avec ou sans poteaux.
use crate::document::CableParams;
use crate::layout::{Form, Object, Placed, STEEL, mm};
use crate::terrain::Ground;
use crate::{Code, MapError};
use std::collections::BTreeMap;

const POLE_RADIUS_M: f64 = 0.08;
/// Écart admis entre la courbe et les segments.
const TOLERANCE_M: f64 = 0.005;
/// Écart entre deux contrôles du relief : la moitié d'une maille.
const CHECK_M: f64 = 1.0;

/// `path` : place de la couche dans le document, pour un refus.
pub fn placed(
    layer: &str,
    p: &CableParams,
    ground: &Ground,
    path: &str,
) -> Result<Placed, MapError> {
    let anchors: Vec<_> = p
        .points
        .iter()
        .map(|&[x, y, h]| [mm(x), mm(y), mm(ground.height(mm(x), mm(y)) + h)])
        .collect();
    let origin = anchors[0];
    let local = |p: [f64; 3]| [0, 1, 2].map(|k| mm(p[k] - origin[k]));
    let mut objects = BTreeMap::new();
    let rods = |ends, radius| Form::Rods {
        ends,
        radius,
        material: STEEL,
    };
    let mut add = |key: String, at: [f64; 3], form| {
        let object = Object {
            form,
            at,
            yaw_deg: 0.0,
            scale: 1.0,
            opening: None,
        };
        objects.insert(key, object);
    };
    for (k, pair) in anchors.windows(2).enumerate() {
        let (a, b) = (local(pair[0]), local(pair[1]));
        // Une parabole : l'écart d'un segment sur n est la flèche divisée par n².
        let count = (p.sag_m / TOLERANCE_M).sqrt().ceil().max(1.0) as u32;
        let point = |i: u32| {
            let t = f64::from(i) / f64::from(count);
            let drop = 4.0 * p.sag_m * t * (1.0 - t);
            let on = |k: usize| (b[k] - a[k]) * t;
            [mm(on(0)), mm(on(1)), mm(on(2) - drop)]
        };
        if let Some((depth, [x, y])) = deepest(ground, origin, a, (0..=count).map(point)) {
            let message = format!(
                "fait passer la portée {k} à {depth:.2} m sous le sol, en {x:.1}, {y:.1} : relever les ancrages, en ajouter un ou tendre le câble"
            );
            // Sans flèche, seuls les ancrages peuvent changer.
            let field = if p.sag_m > 0.0 { "sag_m" } else { "points" };
            let path = format!("{path}.params.{field}");
            return Err(MapError::new(Code::InvalidOp, path, message));
        }
        let ends = (0..count).map(|i| [point(i), point(i + 1)]).collect();
        add(format!("{layer}/c{k}"), a, rods(ends, p.radius_m));
    }
    if p.poles {
        for (k, (anchor, point)) in anchors.iter().zip(&p.points).enumerate() {
            let pole = vec![[[0.0; 3], [0.0, 0.0, -mm(point[2])]]];
            add(
                format!("{layer}/p{k}"),
                local(*anchor),
                rods(pole, POLE_RADIUS_M),
            );
        }
    }
    Ok(Placed {
        origin,
        yaw_deg: 0.0,
        objects,
    })
}

/// Endroit où une portée passe le plus bas sous le sol, et sa profondeur.
fn deepest(
    ground: &Ground,
    origin: [f64; 3],
    from: [f64; 3],
    line: impl Iterator<Item = [f64; 3]>,
) -> Option<(f64, [f64; 2])> {
    let line: Vec<_> = line
        .map(|p| [0, 1, 2].map(|k| origin[k] + from[k] + p[k]))
        .collect();
    let mut worst = None;
    for pair in line.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let length = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
        let count = (length / CHECK_M).ceil().max(1.0) as u32;
        for i in 1..=count {
            let t = f64::from(i) / f64::from(count);
            let [x, y, z] = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            let depth = ground.height(x, y) - z;
            if depth > worst.map_or(0.0, |(d, _)| d) {
                worst = Some((depth, [x, y]));
            }
        }
    }
    worst
}
