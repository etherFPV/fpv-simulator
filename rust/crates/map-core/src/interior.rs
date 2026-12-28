//! Maison fermée d'un niveau : une ou deux pièces, ou trois à huit autour d'un couloir.
//!
//! Dans le repère de la couche, l'origine est l'angle sud-ouest et z = 0 le sol fini. Chaque
//! tirage est propre à un objet : en retirer un ne déplace pas les autres.
use crate::document::{InteriorParams, Room, Windows};
use crate::furniture::{Area, Furnish};
use crate::layout::{GLASS, LAMP, Object, PARQUET, PLASTER, TILES, draw, mm, turned};
use crate::shape::{self, Block, Opening};
use crate::terrain::Rect;
use dscol::Mesh;
use std::collections::BTreeMap;

/// Épaisseur du sol, posé sur le terrain.
pub const FLOOR_M: f64 = 0.1;
/// Plus petit côté d'une pièce : une table et de quoi passer autour.
pub const MIN_ROOM_M: f64 = 2.0;
const OUTER_M: f64 = 0.25;
const PARTITION_M: f64 = 0.07;
const ROOF_M: f64 = 0.2;
/// Sols, plafonds et murs entrent d'autant l'un dans l'autre : aucune fente.
const SEAL_M: f64 = 0.1;
const DOOR_M: [f64; 2] = [0.83, 2.04];
/// Place libre de chaque côté de la porte.
const CLEAR_M: f64 = 1.0;
const LAMP_M: [f64; 3] = [0.4, 0.4, 0.08];
/// Écart maximal entre deux lampes d'une même pièce : leur lumière porte à 6 m.
const LAMP_STEP_M: f64 = 6.0;
/// Largeur, hauteur et bord bas d'une fenêtre. Dimensions supposées.
const WINDOW_M: [f64; 3] = [1.2, 1.2, 0.9];
const PANE_M: f64 = 0.01;
/// Rien de plus haut que l'appui à moins de cette distance d'une fenêtre [supposé].
const WINDOW_FRONT_M: f64 = 0.3;

pub fn footprint(p: &InteriorParams) -> Rect {
    let half = p.size_m.map(|s| mm(s) / 2.0);
    let middle = turned(half, p.yaw_deg);
    Rect {
        center: [p.xy_m[0] + middle[0], p.xy_m[1] + middle[1]],
        half,
        yaw_deg: p.yaw_deg,
    }
}

/// Vrai si retirer ou changer cet objet peut ouvrir la maison vers l'extérieur.
pub fn is_shell(target: &str) -> bool {
    let part = target.rsplit('/').next().unwrap_or(target);
    part.starts_with("mur_") || ["sol", "plafond", "vitre"].contains(&part)
}

/// Axe de la coupe, et milieu de la cloison au plus près de chaque bout.
fn cut_range(p: &InteriorParams) -> (usize, [f64; 2]) {
    let size = p.size_m.map(mm);
    let axis = usize::from(size[1] > size[0]);
    let nearest = OUTER_M + MIN_ROOM_M + PARTITION_M / 2.0;
    (axis, [nearest, size[axis] - nearest])
}

/// Chaque pièce a-t-elle la taille minimale ? Une pièce seule l'a toujours.
pub fn rooms_fit(p: &InteriorParams) -> bool {
    let (axis, [low, high]) = cut_range(p);
    let count = p.rooms[0].len();
    if let Some(width) = p.corridor_m {
        let row = count.div_ceil(2) as f64;
        let inside = p.size_m.map(|s| mm(s) - 2.0 * OUTER_M);
        return inside[1 - axis] >= mm(width) + 2.0 * (PARTITION_M + MIN_ROOM_M)
            && inside[axis] >= row * MIN_ROOM_M + (row - 1.0) * PARTITION_M;
    }
    count < 2 || low <= high
}

/// Pièce, ou couloir si elle n'a pas de nature.
struct Space {
    key: String,
    area: Area,
    kind: Option<Room>,
}

/// Cloisons déjà posées, et le reste à construire.
struct Plan {
    spaces: Vec<Space>,
    /// Devant et derrière chaque porte.
    doors: Vec<Area>,
}

pub fn objects(layer: &str, seed: u64, p: &InteriorParams) -> BTreeMap<String, Object> {
    let mut all = BTreeMap::new();
    let home = format!("{layer}/e0");
    let plan = match p.corridor_m {
        Some(width) => around_corridor(&mut all, &home, seed, p, mm(width)),
        None => side_by_side(&mut all, &home, seed, p),
    };
    let windows = outer_walls(&mut all, &home, p, &plan);
    for space in &plan.spaces {
        enclose(&mut all, p, space);
        let Some(kind) = space.kind else { continue };
        let furnish = Furnish {
            all: &mut all,
            room_key: &space.key,
            seed,
            share: p.furniture,
            room: &space.area,
            taken: plan.doors.clone(),
            windows: &windows,
            sill_m: WINDOW_M[2],
        };
        if p.corridor_m.is_some() {
            furnish.by_kind(kind);
        } else {
            furnish.small_house();
        }
    }
    all
}

/// Une pièce, ou deux séparées par une cloison et sa porte.
fn side_by_side(
    all: &mut BTreeMap<String, Object>,
    home: &str,
    seed: u64,
    p: &InteriorParams,
) -> Plan {
    let size = p.size_m.map(mm);
    let mut rooms = vec![[[OUTER_M; 2], size.map(|s| s - OUTER_M)]];
    let mut doors = vec![];
    if p.rooms[0].len() == 2 {
        let (axis, [low, high]) = cut_range(p);
        let name = format!("{home}/cloison");
        let cut = size[axis] * (0.35 + 0.3 * draw(seed, &name, "place"));
        let cut = mm(cut.max(low).min(high));
        let across = 1 - axis;
        let ends = [OUTER_M - SEAL_M, size[across] - OUTER_M + SEAL_M];
        let inside = [OUTER_M, size[across] - OUTER_M];
        doors.push(wall(all, name, seed, p, (axis, cut), ends, Some(inside)));
        let mut second = rooms[0];
        rooms[0][1][axis] = cut - PARTITION_M / 2.0;
        second[0][axis] = cut + PARTITION_M / 2.0;
        rooms.push(second);
    }
    let spaces = rooms.into_iter().zip(&p.rooms[0]).enumerate();
    let spaces = spaces.map(|(k, (area, kind))| Space {
        key: format!("{home}/p{k}"),
        area,
        kind: Some(*kind),
    });
    Plan {
        spaces: spaces.collect(),
        doors: doors.into_iter().flatten().collect(),
    }
}

/// Deux rangées de pièces, une porte chacune sur le couloir. Une porte de plus entre les deux
/// premières fait une boucle.
fn around_corridor(
    all: &mut BTreeMap<String, Object>,
    home: &str,
    seed: u64,
    p: &InteriorParams,
    width: f64,
) -> Plan {
    let size = p.size_m.map(mm);
    let axis = cut_range(p).0;
    let across = 1 - axis;
    let half = PARTITION_M / 2.0;
    let side = [-1.0, 1.0].map(|s| mm(size[across] / 2.0 + s * (width / 2.0 + half)));
    let mut hall = [[OUTER_M; 2], size.map(|s| s - OUTER_M)];
    hall[0][across] = side[0] + half;
    hall[1][across] = side[1] - half;
    let mut spaces = vec![Space {
        key: format!("{home}/couloir"),
        area: hall,
        kind: None,
    }];
    let mut doors = vec![];
    let count = p.rooms[0].len();
    let split = count.div_ceil(2);
    for (row, range) in [0..split, split..count].into_iter().enumerate() {
        let depth = if row == 0 {
            [OUTER_M, side[0] - half]
        } else {
            [side[1] + half, size[across] - OUTER_M]
        };
        // Taille minimale pour chacune, puis le reste partagé au tirage.
        let n = range.len() as f64;
        let spare = size[axis] - 2.0 * OUTER_M - (n - 1.0) * PARTITION_M - n * MIN_ROOM_M;
        let weight = |k: usize| 0.5 + draw(seed, &format!("{home}/p{k}"), "part");
        let total: f64 = range.clone().map(weight).sum();
        let mut from = OUTER_M;
        for k in range.clone() {
            let key = format!("{home}/p{k}");
            let last = k + 1 == range.end;
            let to = if last {
                size[axis] - OUTER_M
            } else {
                mm(from + MIN_ROOM_M + spare * weight(k) / total + half) - half
            };
            // Jusqu'au milieu de la cloison voisine, ou dans le mur.
            let ends = [
                if from == OUTER_M {
                    OUTER_M - SEAL_M
                } else {
                    from - half
                },
                if last { to + SEAL_M } else { to + half },
            ];
            let place = (across, side[row]);
            doors.push(wall(
                all,
                format!("{key}/cloison"),
                seed,
                p,
                place,
                ends,
                Some([from, to]),
            ));
            if !last {
                let ends = if row == 0 {
                    [OUTER_M - SEAL_M, side[0]]
                } else {
                    [side[1], size[across] - OUTER_M + SEAL_M]
                };
                let name = format!("{home}/cloison{k}");
                let door = (k == 0).then_some(depth);
                doors.push(wall(all, name, seed, p, (axis, to + half), ends, door));
            }
            let mut area = [[from; 2], [to; 2]];
            area[0][across] = depth[0];
            area[1][across] = depth[1];
            spaces.push(Space {
                key,
                area,
                kind: Some(p.rooms[0][k]),
            });
            from = to + PARTITION_M;
        }
    }
    Plan {
        spaces,
        doors: doors.into_iter().flatten().collect(),
    }
}

/// Cloison en travers de `axis`, à la cote `cut`, entre deux bouts. `room` : où la porte peut
/// s'ouvrir. Rend la place à laisser libre devant et derrière elle.
fn wall(
    all: &mut BTreeMap<String, Object>,
    name: String,
    seed: u64,
    p: &InteriorParams,
    (axis, cut): (usize, f64),
    ends: [f64; 2],
    room: Option<[f64; 2]>,
) -> Option<Area> {
    let across = 1 - axis;
    let [low, high] = room.unwrap_or(ends);
    let corner = 0.1 + DOOR_M[0] / 2.0;
    let middle = (low + corner) + (high - low - 2.0 * corner) * draw(seed, &name, "porte");
    let mut at = [cut, cut, 0.0];
    at[across] = mm(middle);
    let ends = ends.map(|e| e - at[across]);
    let yaw = if axis == 0 { 90.0 } else { 0.0 };
    let opening = room.map(|_| Opening {
        width_m: DOOR_M[0],
        height_m: DOOR_M[1],
        bottom_m: 0.0,
    });
    let mesh = partition(ends, mm(p.ceiling_m), room.is_some());
    all.insert(name, Object::mesh(mesh, at, yaw).open(opening));
    room.map(|_| {
        [-1.0, 1.0].map(|sign| {
            let mut free = [at[0], at[1]];
            free[axis] += sign * (PARTITION_M / 2.0 + CLEAR_M);
            free[across] += sign * DOOR_M[0] / 2.0;
            free
        })
    })
}

/// Quatre murs, et une fenêtre au milieu du mur extérieur de chaque pièce. Rend la place devant
/// chacune.
fn outer_walls(
    all: &mut BTreeMap<String, Object>,
    home: &str,
    p: &InteriorParams,
    plan: &Plan,
) -> Vec<Area> {
    let mut fronts = vec![];
    let [x, y] = p.size_m.map(mm);
    let axis = cut_range(p).0;
    let height = FLOOR_M + mm(p.ceiling_m) + SEAL_M;
    let edge = OUTER_M / 2.0;
    let side = y - 2.0 * (OUTER_M - SEAL_M);
    for (name, along, high, at, length) in [
        ("mur_sud", 0, false, [x / 2.0, edge], x),
        ("mur_nord", 0, true, [x / 2.0, y - edge], x),
        ("mur_ouest", 1, false, [edge, y / 2.0], side),
        ("mur_est", 1, true, [x - edge, y / 2.0], side),
    ] {
        let yaw = 90.0 * along as f64;
        let mut holes = vec![];
        let glazed = p.windows == Windows::Glass && along == axis;
        for room in plan.spaces.iter().filter(|s| glazed && s.kind.is_some()) {
            // Une pièce d'une petite maison touche les deux murs : un seul est percé.
            let low = room.area[0][1 - along] == OUTER_M;
            if low == high {
                continue;
            }
            let mut spot = [at[0], at[1], WINDOW_M[2] - 0.05];
            spot[along] = mm((room.area[0][along] + room.area[1][along]) / 2.0);
            holes.push(spot[along] - at[along]);
            let mut front = [[at[0], at[1]]; 2];
            for (k, sign) in [-1.0, 1.0].into_iter().enumerate() {
                front[k][along] = spot[along] + sign * WINDOW_M[0] / 2.0;
                front[k][1 - along] += sign * (edge + WINDOW_FRONT_M);
            }
            fronts.push(front);
            // Prise dans le mur sur tout son tour.
            let pane = [WINDOW_M[0] + 0.1, PANE_M, WINDOW_M[1] + 0.1];
            let pane = Object::mesh(shape::block(pane, GLASS), spot, yaw);
            all.insert(format!("{}/vitre", room.key), pane);
        }
        let mesh = pierced([length, OUTER_M, height], &holes);
        let wall = Object::mesh(mesh, [at[0], at[1], -FLOOR_M], yaw);
        all.insert(format!("{home}/{name}"), wall);
    }
    fronts
}

/// Mur plein, percé d'une fenêtre à chaque distance de son milieu, dans l'ordre.
fn pierced([length, thick, height]: [f64; 3], holes: &[f64]) -> Mesh {
    if holes.is_empty() {
        return shape::block([length, thick, height], PLASTER);
    }
    let y = thick / 2.0;
    let bottom = FLOOR_M + WINDOW_M[2];
    let mut parts: Vec<Block> = vec![
        [[-length / 2.0, -y, 0.0], [length / 2.0, y, bottom]],
        [
            [-length / 2.0, -y, bottom + WINDOW_M[1]],
            [length / 2.0, y, height],
        ],
    ];
    let mut from = -length / 2.0;
    let edges = holes
        .iter()
        .map(|h| [h - WINDOW_M[0] / 2.0, h + WINDOW_M[0] / 2.0]);
    for [left, right] in edges.chain([[length / 2.0; 2]]) {
        parts.push([[from, -y, bottom], [left, y, bottom + WINDOW_M[1]]]);
        from = right;
    }
    shape::blocks(&parts, PLASTER)
}

/// Sol, plafond et lampes.
fn enclose(all: &mut BTreeMap<String, Object>, p: &InteriorParams, space: &Space) {
    let (size, ceiling) = (p.size_m.map(mm), mm(p.ceiling_m));
    let (room, name) = (&space.area, &space.key);
    let center = [0, 1].map(|a| mm((room[0][a] + room[1][a]) / 2.0));
    // Sous les murs extérieurs, et jusqu'au milieu de la cloison.
    let plate = |low: f64, high: f64, material| {
        let mut block = [[0.0, 0.0, low], [0.0, 0.0, high]];
        for a in 0..2 {
            let outer = [room[0][a] == OUTER_M, room[1][a] == size[a] - OUTER_M];
            let more = outer.map(|o| if o { SEAL_M } else { PARTITION_M / 2.0 });
            block[0][a] = room[0][a] - more[0] - center[a];
            block[1][a] = room[1][a] + more[1] - center[a];
        }
        shape::blocks(&[block], material)
    };
    let floor = match space.kind {
        Some(Room::Living | Room::Bedroom) | None => PARQUET,
        Some(Room::Kitchen | Room::Bath) => TILES,
    };
    let at = |z: f64| [center[0], center[1], z];
    let floor = Object::mesh(plate(-FLOOR_M, 0.0, floor), at(0.0), 0.0);
    all.insert(format!("{name}/sol"), floor);
    let roof = Object::mesh(plate(0.0, ROOF_M, PLASTER), at(ceiling), 0.0);
    all.insert(format!("{name}/plafond"), roof);
    // Un peu dans le plafond : pas de fente entre les deux.
    let long = [0, 1].map(|a| room[1][a] - room[0][a]);
    let count = long.map(|l| (l / LAMP_STEP_M).ceil() as u32);
    for k in 0..count[0] * count[1] {
        let cell = [k % count[0], k / count[0]];
        let mut spot = [0.0, 0.0, mm(ceiling - LAMP_M[2] + 0.01)];
        for a in 0..2 {
            let part = (f64::from(cell[a]) + 0.5) / f64::from(count[a]);
            spot[a] = mm(room[0][a] + long[a] * part);
        }
        let lamp = Object::mesh(shape::block(LAMP_M, LAMP), spot, 0.0);
        all.insert(format!("{name}/plafonnier{k}"), lamp);
    }
}

/// Cloison, percée d'une porte ou non. L'origine est au milieu du seuil : c'est la position que
/// `drone-map objects` affiche, pour y poser un portique.
fn partition([left, right]: [f64; 2], ceiling: f64, door: bool) -> Mesh {
    let (y, w, top) = (PARTITION_M / 2.0, DOOR_M[0] / 2.0, ceiling + SEAL_M);
    if !door {
        return shape::blocks(&[[[left, -y, 0.0], [right, y, top]]], PLASTER);
    }
    let parts = [
        [[left, -y, 0.0], [-w, y, top]],
        [[w, -y, 0.0], [right, y, top]],
        [[-w, -y, DOOR_M[1]], [w, y, top]],
    ];
    shape::blocks(&parts, PLASTER)
}
