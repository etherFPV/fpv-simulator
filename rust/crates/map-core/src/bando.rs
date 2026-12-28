//! Bâtiment abandonné : trame de poteaux, dalles trouées, murs percés, escaliers.
//!
//! L'origine est l'angle sud-ouest de la trame. Une travée ou un étage de plus ne change donc
//! ni la place, ni la clé, ni le tirage des autres objets.
use crate::document::{BandoParams, Corner, Walls};
use crate::layout::{
    BLUE_BARREL, BRICK, CONCRETE, Object, PIPE, RED_BARREL, TYRE, WALL, draw, mm, turned,
};
use crate::shape::{self, Opening};
use crate::terrain::Rect;
use std::collections::BTreeMap;

const COLUMN_M: f64 = 0.4;
const SLAB_M: f64 = 0.25;
/// La dalle du rez-de-chaussée dépasse à peine : fûts et pneus y restent posés, à 2 cm près [supposé].
const GROUND_SLAB_M: f64 = 0.02;
/// Partie enterrée : aucun jour dessous, et jamais deux surfaces à la même hauteur [supposé].
const GROUND_SLAB_DEPTH_M: f64 = 0.1;
/// Bord restant autour d'une dalle trouée : il porte les murs du dessus.
const EDGE_M: f64 = 0.4;
const WALL_M: f64 = 0.2;
const STAIR_WIDTH_M: f64 = 1.2;
/// Place libre au pied et en haut de l'escalier.
const LANDING_M: f64 = 0.5;
/// Fenêtre d'un bâtiment sans `windows`, et porte : 1,5 m au moins, donc acceptées par le contrôle
/// standard. Une taille demandée par `windows` peut être plus petite.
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

/// Pied et hauteur d'un étage.
fn level(p: &BandoParams, floor: u32) -> (f64, f64) {
    match p.floor_heights_m.get(floor as usize) {
        Some(height) => (p.floor_heights_m[..floor as usize].iter().sum(), *height),
        None => (f64::from(floor) * p.floor_height_m, p.floor_height_m),
    }
}

/// Premier étage perdu d'une travée ; aucun : `u32::MAX`.
fn lost(p: &BandoParams, [x, y]: [u32; 2]) -> u32 {
    let from = p.collapses.iter().filter_map(|c| {
        let (east, north) = match c.corner {
            Corner::SouthWest => (false, false),
            Corner::SouthEast => (true, false),
            Corner::NorthWest => (false, true),
            Corner::NorthEast => (true, true),
        };
        let away = [
            if east { p.bays[0] - 1 - x } else { x },
            if north { p.bays[1] - 1 - y } else { y },
        ];
        let touched = (0..2).all(|k| away[k] < c.bays[k]);
        touched.then(|| c.floor + away[0].max(away[1]))
    });
    from.min().unwrap_or(u32::MAX)
}

/// Un poteau tient tant qu'une des travées qui le touchent est debout.
fn column_stands(p: &BandoParams, floor: u32, [x, y]: [u32; 2]) -> bool {
    let sides = |at: u32, count: u32| at.saturating_sub(1)..=at.min(count - 1);
    sides(x, p.bays[0]).any(|x| sides(y, p.bays[1]).any(|y| floor < lost(p, [x, y])))
}

/// Dents d'une dalle cassée : 1,8 m de vide au milieu, au moins.
fn teeth(seed: u64, name: &str, bay: f64) -> [[f64; shape::TEETH]; 4] {
    let longest = (0.275 * bay).min((bay - 1.8) / 2.0);
    std::array::from_fn(|side| {
        std::array::from_fn(|k| {
            let share = draw(seed, name, &format!("dent{side}-{k}"));
            mm(EDGE_M + share * (longest - EDGE_M))
        })
    })
}

/// Tranches d'un mur cassé : entières aux bouts, basses au milieu.
fn slices(seed: u64, name: &str, clear: f64) -> [f64; shape::SLICES] {
    std::array::from_fn(|k| {
        let (low, high) = match k.min(shape::SLICES - 1 - k) {
            0 => return clear,
            1 => (0.55, 0.9),
            _ => (0.1, 0.35),
        };
        let share = draw(seed, name, &format!("tranche{k}"));
        mm(clear * (low + share * (high - low)))
    })
}

/// Hauteur du mur le plus bas : toute fenêtre doit y tenir.
pub fn lowest_wall(p: &BandoParams) -> f64 {
    let heights = (0..p.floors).map(|floor| level(p, floor).1);
    heights.fold(f64::INFINITY, f64::min) - SLAB_M
}

pub fn wall_length(p: &BandoParams) -> f64 {
    p.bay_m - COLUMN_M
}

/// Fenêtre d'un mur, tirée selon les parts demandées.
fn window(seed: u64, name: &str, p: &BandoParams) -> Opening {
    let total: f64 = p.windows.iter().map(|w| w.share).sum();
    let mut left = total * draw(seed, name, "taille");
    let chosen = p.windows.iter().find(|w| {
        left -= w.share;
        left < 0.0
    });
    chosen.or(p.windows.last()).map_or(WINDOW, |w| Opening {
        width_m: w.width_m,
        height_m: w.height_m,
        bottom_m: w.bottom_m,
    })
}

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
    let walls = match p.walls {
        Walls::Plaster => WALL,
        Walls::Brick => BRICK,
    };
    let slab = shape::block([bay, bay, SLAB_M], CONCRETE);
    let ring = shape::ring([bay, bay, SLAB_M], EDGE_M, CONCRETE);

    if p.ground_slab {
        let slab = shape::block([bay, bay, GROUND_SLAB_DEPTH_M + GROUND_SLAB_M], CONCRETE);
        for x in 0..p.bays[0] {
            for y in 0..p.bays[1] {
                let [east, north] = [x, y].map(|k| (f64::from(k) + 0.5) * bay);
                let at = [east, north, -GROUND_SLAB_DEPTH_M];
                let object = Object::mesh(slab.clone(), at, 0.0);
                all.insert(format!("{layer}/sol/t{x}_{y}"), object);
            }
        }
    }
    for floor in 0..p.floors {
        let (z, height) = level(p, floor);
        let clear = height - SLAB_M;
        let column = shape::block([COLUMN_M, COLUMN_M, height], CONCRETE);
        let size = [wall_length(p), WALL_M, clear];
        let wall = |opening: Option<&Opening>| shape::wall(size, opening, walls);
        let key = |what: String| format!("{layer}/e{floor}/{what}");
        for x in 0..=p.bays[0] {
            for y in 0..=p.bays[1] {
                if !column_stands(p, floor, [x, y]) {
                    continue;
                }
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
                let lost = lost(p, [x, y]);
                if floor == lost && (floor == 0 || !pierced(layer, seed, p, floor - 1, [x, y])) {
                    let name = key(format!("t{x}_{y}/pan"));
                    let tilt = mm(18.0 + 12.0 * draw(seed, &name, "pente"));
                    let panel = shape::leaning([0.55 * bay, 0.45 * bay, SLAB_M], tilt, CONCRETE);
                    let yaw = mm(360.0 * draw(seed, &name, "sens"));
                    all.insert(name, Object::mesh(panel, [middle[0], middle[1], z], yaw));
                }
                if floor >= lost {
                    continue;
                }
                let name = key(format!("t{x}_{y}/dalle"));
                let mesh = if !pierced(layer, seed, p, floor, [x, y]) {
                    slab.clone()
                } else if !wanted_hole(p, floor, [x, y]) && draw(seed, &name, "casse") < p.broken {
                    shape::broken_slab(bay, SLAB_M, teeth(seed, &name, bay), CONCRETE)
                } else {
                    ring.clone()
                };
                let at = [middle[0], middle[1], z + clear];
                all.insert(name, Object::mesh(mesh, at, 0.0));
                if stairs {
                    let flight = flight(bay, height);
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
                    if outside && !open && draw(seed, &name, "casse") < p.broken {
                        let mesh = shape::broken_wall(size, slices(seed, &name, clear), walls);
                        all.insert(name, Object::mesh(mesh, [at[0], at[1], z], yaw));
                        continue;
                    }
                    let glazed = outside && draw(seed, &name, "sorte") < 0.6;
                    let opening = open.then(|| if glazed { window(seed, &name, p) } else { DOOR });
                    let mesh = wall(opening.as_ref());
                    let object = Object::mesh(mesh, [at[0], at[1], z], yaw).open(opening);
                    all.insert(name, object);
                }
            }
        }
        furnish(&mut all, layer, seed, p, floor);
    }
    all
}

/// Dalle du dessus trouée : au hasard, par l'escalier ou par un puits.
fn pierced(layer: &str, seed: u64, p: &BandoParams, floor: u32, [x, y]: [u32; 2]) -> bool {
    let name = format!("{layer}/e{floor}/t{x}_{y}/dalle");
    wanted_hole(p, floor, [x, y]) || draw(seed, &name, "trou") < p.holes
}

/// Trou de l'escalier ou d'un puits : toujours net.
fn wanted_hole(p: &BandoParams, floor: u32, bay: [u32; 2]) -> bool {
    let mut shafts = p.shafts.iter();
    p.stairs == Some(bay)
        || shafts.any(|s| s.bay == bay && (s.slabs[0]..=s.slabs[1]).contains(&floor))
}

/// Fûts, pneus et tuyaux d'un étage. Dimensions des modèles CC0 affichés à leur place
/// [Mesuré : 3,5 cm d'écart au plus, voir `docs/etudes/2026-12-27-realisme-du-bando.md`].
fn furnish(
    all: &mut BTreeMap<String, Object>,
    layer: &str,
    seed: u64,
    p: &BandoParams,
    floor: u32,
) {
    const BARRELS: [(f64, f64, u32); 2] = [(0.282, 0.873, RED_BARREL), (0.317, 0.93, BLUE_BARREL)];
    const TYRE_HEIGHT_M: f64 = 0.165;
    const PIPE_RADIUS_M: f64 = 0.104;
    const PIPE_LENGTH_M: f64 = 1.954;

    let bay = p.bay_m;
    let (z, height) = level(p, floor);
    let has_floor = |at: [u32; 2]| {
        p.stairs != Some(at) && (floor == 0 || !pierced(layer, seed, p, floor - 1, at))
    };
    let barrels = BARRELS.map(|(radius, height, m)| shape::tube([radius, 0.0], [0.0, height], m));
    let tyre = shape::tube([0.3, 0.165], [0.0, TYRE_HEIGHT_M], TYRE);
    for x in 0..p.bays[0] {
        for y in 0..p.bays[1] {
            if floor >= lost(p, [x, y]) || !has_floor([x, y]) {
                continue;
            }
            let corner = [f64::from(x) * bay, f64::from(y) * bay];
            let key = |what: &str, k: u32| format!("{layer}/e{floor}/t{x}_{y}/{what}{k}");
            // Dans les angles : le milieu des murs, donc les ouvertures, reste libre.
            for k in 0..if bay >= 5.5 { 2 } else { 1 } {
                let name = key("fut", k);
                if draw(seed, &name, "presence") < p.props {
                    let color = usize::from(draw(seed, &name, "couleur") < 0.5);
                    let along = 0.6 + 0.7 * f64::from(k);
                    let at = [corner[0] + along, corner[1] + 0.6, z];
                    let yaw = mm(360.0 * draw(seed, &name, "sens"));
                    all.insert(name, Object::mesh(barrels[color].clone(), at, yaw));
                }
            }
            for k in 0..3 {
                let name = key("pneu", k);
                // Une pile sans trou : le premier absent arrête tout.
                if draw(seed, &name, "presence") >= p.props {
                    break;
                }
                let shift = |usage| mm(0.1 * draw(seed, &name, usage) - 0.05);
                let at = [
                    corner[0] + bay - 0.65 + shift("est"),
                    corner[1] + bay - 0.65 + shift("nord"),
                    z + f64::from(k) * TYRE_HEIGHT_M,
                ];
                let yaw = mm(360.0 * draw(seed, &name, "sens"));
                all.insert(name, Object::mesh(tyre.clone(), at, yaw));
            }
        }
    }
    // Une conduite par rangée, sous le bord des dalles, le long du mur nord.
    let half = PIPE_LENGTH_M / 2.0;
    let pipe = shape::lying(shape::tube([PIPE_RADIUS_M, 0.0], [-half, half], PIPE));
    for y in 0..p.bays[1] {
        let line = format!("{layer}/e{floor}/conduite{y}");
        if draw(seed, &line, "presence") >= p.props {
            continue;
        }
        let count = (f64::from(p.bays[0]) * bay / PIPE_LENGTH_M) as u32;
        for k in 0..count {
            let name = format!("{line}/tuyau{k}");
            let along = (f64::from(k) + 0.5) * PIPE_LENGTH_M;
            let north = f64::from(y) * bay;
            // Ses deux bouts sont sous une dalle encore là.
            let ends = [along - half, along + half].map(|e| (e / bay) as u32);
            if ends
                .iter()
                .any(|x| floor >= lost(p, [(*x).min(p.bays[0] - 1), y]))
            {
                continue;
            }
            if draw(seed, &name, "tombe") >= 0.2 {
                let under = z + height - SLAB_M - PIPE_RADIUS_M - 0.05;
                let at = [along, north + bay - 0.35, under];
                all.insert(name, Object::mesh(pipe.clone(), at, 0.0));
                continue;
            }
            // Tombé au milieu de la travée, s'il y a un sol pour le recevoir.
            let x = (along / bay) as u32;
            if has_floor([x, y]) {
                let at = [
                    (f64::from(x) + 0.5) * bay,
                    north + bay / 2.0,
                    z + PIPE_RADIUS_M,
                ];
                let yaw = mm(180.0 * draw(seed, &name, "sens"));
                all.entry(format!("{layer}/e{floor}/t{x}_{y}/tuyau"))
                    .or_insert_with(|| Object::mesh(pipe.clone(), at, yaw));
            }
        }
    }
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
