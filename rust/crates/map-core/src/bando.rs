//! Bâtiment abandonné : trame de poteaux, dalles trouées, murs percés, escaliers.
//!
//! L'origine est l'angle sud-ouest de la trame. Une travée ou un étage de plus ne change donc
//! ni la place, ni la clé, ni le tirage des autres objets.
use crate::document::BandoParams;
use crate::layout::{CONCRETE, Object, WALL, draw, turned};
use crate::shape::{self, Opening};
use crate::terrain::Rect;
use std::collections::BTreeMap;

const COLUMN_M: f64 = 0.4;
const SLAB_M: f64 = 0.25;
/// Bord restant autour d'une dalle trouée : il porte les murs du dessus.
const EDGE_M: f64 = 0.4;
const WALL_M: f64 = 0.2;
const STAIR_WIDTH_M: f64 = 1.2;
/// Place libre au pied et en haut de l'escalier.
const LANDING_M: f64 = 0.5;
/// Fenêtres et portes font au moins 1,5 m : le contrôle standard les accepte.
const WINDOW: Opening = Opening {
    width_m: 2.4,
    height_m: 1.6,
    bottom_m: 0.9,
};
const DOOR: Opening = Opening {
    width_m: 2.0,
    height_m: 2.3,
    bottom_m: 0.0,
};

pub fn footprint(p: &BandoParams) -> Rect {
    let half = p.bays.map(|n| f64::from(n) * p.bay_m / 2.0);
    let middle = turned(half, p.yaw_deg);
    Rect {
        center: [p.xy_m[0] + middle[0], p.xy_m[1] + middle[1]],
        half: half.map(|h| h + COLUMN_M / 2.0),
        yaw_deg: p.yaw_deg,
    }
}

pub fn objects(layer: &str, seed: u64, p: &BandoParams) -> BTreeMap<String, Object> {
    let mut all = BTreeMap::new();
    let bay = p.bay_m;
    let clear = p.floor_height_m - SLAB_M;
    let column = shape::block([COLUMN_M, COLUMN_M, p.floor_height_m], CONCRETE);
    let slab = shape::block([bay, bay, SLAB_M], CONCRETE);
    let ring = shape::ring([bay, bay, SLAB_M], EDGE_M, CONCRETE);
    let size = [bay - COLUMN_M, WALL_M, clear];
    let wall = |opening: Option<&Opening>| shape::wall(size, opening, WALL);

    for floor in 0..p.floors {
        let z = f64::from(floor) * p.floor_height_m;
        let key = |what: String| format!("{layer}/e{floor}/{what}");
        for x in 0..=p.bays[0] {
            for y in 0..=p.bays[1] {
                let at = [f64::from(x) * bay, f64::from(y) * bay, z];
                let object = Object::mesh(column.clone(), at, 0.0);
                all.insert(key(format!("p{x}_{y}")), object);
            }
        }
        for x in 0..p.bays[0] {
            for y in 0..p.bays[1] {
                let stairs = p.stairs == Some([x, y]);
                let corner = [f64::from(x) * bay, f64::from(y) * bay];
                let middle = corner.map(|c| c + bay / 2.0);
                let name = key(format!("t{x}_{y}/dalle"));
                let pierced = stairs || draw(seed, &name, "trou") < p.holes;
                let mesh = if pierced { &ring } else { &slab };
                let at = [middle[0], middle[1], z + clear];
                all.insert(name, Object::mesh(mesh.clone(), at, 0.0));
                if stairs {
                    let flight = flight(bay, p.floor_height_m);
                    let at = [corner[0] + LANDING_M, corner[1] + 1.0, z];
                    all.insert(
                        key(format!("t{x}_{y}/escalier")),
                        Object::mesh(flight, at, 0.0),
                    );
                }
                // Un mur entre deux travées appartient à celle du sud ou de l'ouest.
                let sides = [
                    ("sud", y == 0, true, [middle[0], corner[1]], 0.0),
                    ("ouest", x == 0, true, [corner[0], middle[1]], 90.0),
                    (
                        "nord",
                        true,
                        y + 1 == p.bays[1],
                        [middle[0], corner[1] + bay],
                        0.0,
                    ),
                    (
                        "est",
                        true,
                        x + 1 == p.bays[0],
                        [corner[0] + bay, middle[1]],
                        90.0,
                    ),
                ];
                for (side, here, outside, at, yaw) in sides {
                    if !here {
                        continue;
                    }
                    let name = key(format!("t{x}_{y}/{side}"));
                    let (exists, open) = if outside {
                        // Un mur ouvert sur cinq a disparu.
                        let open = draw(seed, &name, "ouverture") < p.openings;
                        (!open || draw(seed, &name, "absent") >= 0.2, open)
                    } else {
                        let exists = draw(seed, &name, "cloison") < p.partitions;
                        (exists, draw(seed, &name, "ouverture") < 0.6)
                    };
                    if !exists {
                        continue;
                    }
                    let window = outside && draw(seed, &name, "sorte") < 0.6;
                    let opening = open.then_some(if window { WINDOW } else { DOOR });
                    let mesh = wall(opening.as_ref());
                    all.insert(name, Object::mesh(mesh, [at[0], at[1], z], yaw));
                }
            }
        }
    }
    all
}

/// Volée droite vers x, marches de 18 cm au plus.
fn flight(bay: f64, height: f64) -> dscol::Mesh {
    let steps = (height / 0.18).ceil();
    let (rise, tread) = (height / steps, (bay - 2.0 * LANDING_M) / steps);
    let block = |k: u32| {
        let (k, y) = (f64::from(k), STAIR_WIDTH_M / 2.0);
        let top = (k + 1.0) * rise;
        let bottom = (top - rise - SLAB_M).max(0.0);
        [[k * tread, -y, bottom], [(k + 1.0) * tread, y, top]]
    };
    let blocks: Vec<_> = (0..steps as u32).map(block).collect();
    shape::blocks(&blocks, CONCRETE)
}
