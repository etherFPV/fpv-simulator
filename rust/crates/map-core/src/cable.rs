//! Câble tendu entre des ancrages, avec ou sans poteaux.
use crate::document::CableParams;
use crate::layout::{Form, Object, Placed, STEEL, mm};
use crate::terrain::Ground;
use crate::{Code, MapError};
use std::collections::BTreeMap;

const POLE_RADIUS_M: f64 = 0.08;
/// Écart admis entre la courbe et les segments.
const TOLERANCE_M: f64 = 0.005;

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
        let buried = (1..count).any(|i| {
            let [x, y, z] = [0, 1, 2].map(|k| origin[k] + a[k] + point(i)[k]);
            z < ground.height(x, y)
        });
        if buried {
            let message = format!("fait passer la portée {k} sous le sol");
            let path = format!("{path}.params.sag_m");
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
