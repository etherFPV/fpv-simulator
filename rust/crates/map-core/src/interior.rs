//! Maison fermée d'un niveau : une ou deux pièces, une porte, quelques meubles.
//!
//! Dans le repère de la couche, l'origine est l'angle sud-ouest et z = 0 le sol fini. Chaque
//! tirage est propre à un objet : en retirer un ne déplace pas les autres.
use crate::document::{InteriorParams, Room};
use crate::layout::{FABRIC, LAMP, Object, PARQUET, PLASTER, STEEL, TILES, draw, mm, turned};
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
/// Longueur, largeur, hauteur.
const TABLE_M: [f64; 3] = [1.33, 0.56, 0.83];
const CHAIR_M: [f64; 3] = [0.58, 0.43, 0.97];
const SHELF_M: [f64; 3] = [1.1, 0.5, 2.14];
const LAMP_M: [f64; 3] = [0.4, 0.4, 0.08];
/// Écart maximal entre deux lampes d'une même pièce : leur lumière porte à 6 m.
const LAMP_STEP_M: f64 = 6.0;
/// Place libre le long des grands côtés de la table : on passe dessous par là.
const AISLE_M: f64 = 0.5;
const TRIES: u32 = 12;

/// Coins bas et haut, au sol.
type Area = [[f64; 2]; 2];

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
    part.starts_with("mur_") || part == "sol" || part == "plafond"
}

/// Axe de la coupe, et milieu de la cloison au plus près de chaque bout.
fn cut_range(p: &InteriorParams) -> (usize, [f64; 2]) {
    let size = p.size_m.map(mm);
    let axis = usize::from(size[1] > size[0]);
    let nearest = OUTER_M + MIN_ROOM_M + PARTITION_M / 2.0;
    (axis, [nearest, size[axis] - nearest])
}

/// Les deux pièces ont-elles la taille minimale ? Une pièce seule l'a toujours.
pub fn rooms_fit(p: &InteriorParams) -> bool {
    let (_, [low, high]) = cut_range(p);
    p.rooms[0].len() < 2 || low <= high
}

pub fn objects(layer: &str, seed: u64, p: &InteriorParams) -> BTreeMap<String, Object> {
    let mut all = BTreeMap::new();
    let key = |what: &str| format!("{layer}/e0/{what}");
    let (size, ceiling) = (p.size_m.map(mm), mm(p.ceiling_m));
    let [x, y] = size;
    let edge = OUTER_M / 2.0;
    let side = y - 2.0 * (OUTER_M - SEAL_M);
    for (name, at, length, yaw) in [
        ("mur_sud", [x / 2.0, edge], x, 0.0),
        ("mur_nord", [x / 2.0, y - edge], x, 0.0),
        ("mur_ouest", [edge, y / 2.0], side, 90.0),
        ("mur_est", [x - edge, y / 2.0], side, 90.0),
    ] {
        let mesh = shape::block([length, OUTER_M, FLOOR_M + ceiling + SEAL_M], PLASTER);
        all.insert(key(name), Object::mesh(mesh, [at[0], at[1], -FLOOR_M], yaw));
    }

    let mut rooms = vec![[[OUTER_M; 2], size.map(|s| s - OUTER_M)]];
    let mut door = None;
    let (axis, [low, high]) = cut_range(p);
    if p.rooms[0].len() == 2 {
        let name = key("cloison");
        let cut = size[axis] * (0.35 + 0.3 * draw(seed, &name, "place"));
        let cut = mm(cut.max(low).min(high));
        let across = 1 - axis;
        let corner = OUTER_M + 0.1 + DOOR_M[0] / 2.0;
        let middle = corner + (size[across] - 2.0 * corner) * draw(seed, &name, "porte");
        let mut at = [cut; 3];
        at[across] = mm(middle);
        at[2] = 0.0;
        let ends = [
            OUTER_M - SEAL_M - at[across],
            size[across] - OUTER_M + SEAL_M - at[across],
        ];
        let yaw = if axis == 0 { 90.0 } else { 0.0 };
        let opening = Opening {
            width_m: DOOR_M[0],
            height_m: DOOR_M[1],
            bottom_m: 0.0,
        };
        let wall = Object::mesh(partition(ends, ceiling), at, yaw).open(Some(opening));
        all.insert(name, wall);

        let mut free = [[at[0], at[1]]; 2];
        for (k, sign) in [-1.0, 1.0].into_iter().enumerate() {
            free[k][axis] += sign * (PARTITION_M / 2.0 + CLEAR_M);
            free[k][across] += sign * DOOR_M[0] / 2.0;
        }
        door = Some(free);
        let mut second = rooms[0];
        rooms[0][1][axis] = cut - PARTITION_M / 2.0;
        second[0][axis] = cut + PARTITION_M / 2.0;
        rooms.push(second);
    }

    for (k, (room, kind)) in rooms.iter().zip(&p.rooms[0]).enumerate() {
        let name = key(&format!("p{k}"));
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
        let floor = match kind {
            Room::Living => PARQUET,
            Room::Kitchen => TILES,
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
        furnish(&mut all, &name, seed, p.furniture, room, door);
    }
    all
}

/// Cloison percée d'une porte. L'origine est au milieu du seuil : c'est la position que
/// `drone-map objects` affiche, pour y poser un portique.
fn partition([left, right]: [f64; 2], ceiling: f64) -> Mesh {
    let (y, w, top) = (PARTITION_M / 2.0, DOOR_M[0] / 2.0, ceiling + SEAL_M);
    let parts = [
        [[left, -y, 0.0], [-w, y, top]],
        [[w, -y, 0.0], [right, y, top]],
        [[-w, -y, DOOR_M[1]], [w, y, top]],
    ];
    shape::blocks(&parts, PLASTER)
}

/// Table et ses deux chaises, puis étagère contre un mur. Un meuble qui ne tient pas est retiré.
fn furnish(
    all: &mut BTreeMap<String, Object>,
    room_key: &str,
    seed: u64,
    furniture: f64,
    room: &Area,
    door: Option<Area>,
) {
    let mut taken: Vec<Area> = door.into_iter().collect();
    // La place se décide même pour un meuble absent : en ajouter un ne déplace pas les autres.
    let mut put = |name: &str, mesh: Mesh, at: [f64; 2], yaw: f64| {
        let key = format!("{room_key}/{name}");
        if draw(seed, &key, "presence") < furniture {
            all.insert(key, Object::mesh(mesh, [at[0], at[1], 0.0], yaw));
        }
    };

    let key = format!("{room_key}/table");
    let turn = usize::from(draw(seed, &key, "sens") < 0.5);
    let zone = [TABLE_M[0], TABLE_M[1] + 2.0 * AISLE_M];
    let spot = (0..TRIES).find_map(|n| {
        // Vers le milieu de la pièce.
        let at = [0, 1].map(|a| {
            let t = 0.25 + 0.5 * draw(seed, &key, &format!("place{n}/{a}"));
            mm(room[0][a] + (room[1][a] - room[0][a]) * t)
        });
        fits(area(at, zone, turn), room, &taken).then_some(at)
    });
    if let Some(at) = spot {
        taken.push(area(at, zone, turn));
        put("table", table(), at, 90.0 * turn as f64);
        for (k, sign) in [-1.0, 1.0].into_iter().enumerate() {
            let name = format!("chaise{k}");
            let back = 0.03 + 0.2 * draw(seed, &format!("{room_key}/{name}"), "recul");
            let mut spot = at;
            spot[turn] = mm(at[turn] + sign * (TABLE_M[0] / 2.0 + back + CHAIR_M[0] / 2.0));
            let place = area(spot, [CHAIR_M[0], CHAIR_M[1]], turn);
            if fits(place, room, &taken) {
                taken.push(place);
                // Le dossier est du côté opposé à la table.
                let yaw = 90.0 * turn as f64 + 180.0 * k as f64;
                put(&name, chair(), spot, yaw);
            }
        }
    }

    let key = format!("{room_key}/etagere");
    let spot = (0..TRIES).find_map(|n| {
        let pick = |usage: &str| draw(seed, &key, &format!("{usage}{n}"));
        let along = usize::from(pick("mur") < 0.5);
        let high = pick("cote") < 0.5;
        let mut at = [0.0; 2];
        let half = SHELF_M[0] / 2.0;
        let (low, top) = (room[0][along] + half, room[1][along] - half);
        at[along] = mm(low + (top - low) * pick("place"));
        let from_wall = SHELF_M[1] / 2.0 + 0.01;
        at[1 - along] = mm(if high {
            room[1][1 - along] - from_wall
        } else {
            room[0][1 - along] + from_wall
        });
        let place = area(at, [SHELF_M[0], SHELF_M[1]], along);
        fits(place, room, &taken).then_some((at, along))
    });
    if let Some((at, along)) = spot {
        put("etagere", shelf(), at, 90.0 * along as f64);
    }
}

/// Emprise d'un meuble, tourné ou non d'un quart de tour.
fn area(at: [f64; 2], size: [f64; 2], turn: usize) -> Area {
    let half = [size[turn] / 2.0, size[1 - turn] / 2.0];
    [-1.0, 1.0].map(|sign| [0, 1].map(|a| at[a] + sign * half[a]))
}

fn fits(one: Area, room: &Area, taken: &[Area]) -> bool {
    let inside = (0..2).all(|a| one[0][a] >= room[0][a] && one[1][a] <= room[1][a]);
    let apart = |other: &Area| (0..2).any(|a| one[1][a] <= other[0][a] || one[0][a] >= other[1][a]);
    inside && taken.iter().all(apart)
}

/// Quatre pieds carrés de côté `leg`, dans les angles d'un rectangle, jusqu'à la hauteur `top`.
fn legs([x, y]: [f64; 2], leg: f64, top: f64) -> impl Iterator<Item = Block> {
    [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
        .into_iter()
        .map(move |[u, v]| {
            let (a, b) = (u * (x - leg) / 2.0, v * (y - leg) / 2.0);
            let h = leg / 2.0;
            [[a - h, b - h, 0.0], [a + h, b + h, top]]
        })
}

fn table() -> Mesh {
    let [x, y, z] = TABLE_M;
    let top = z - 0.04;
    let mut parts: Vec<Block> = legs([x, y], 0.05, top).collect();
    parts.push([[-x / 2.0, -y / 2.0, top], [x / 2.0, y / 2.0, z]]);
    shape::blocks(&parts, PARQUET)
}

/// Le dossier est à l'arrière, vers -x.
fn chair() -> Mesh {
    let [x, y, z] = CHAIR_M;
    let (under, seat) = (0.42, 0.46);
    let mut parts: Vec<Block> = legs([x, y], 0.03, under).collect();
    parts.push([[-x / 2.0, -y / 2.0, under], [x / 2.0, y / 2.0, seat]]);
    parts.push([[-x / 2.0, -y / 2.0, seat], [-x / 2.0 + 0.04, y / 2.0, z]]);
    shape::blocks(&parts, FABRIC)
}

/// Cinq tablettes entre quatre montants, sans fond.
fn shelf() -> Mesh {
    const BOARDS: u32 = 5;
    let ([x, y, z], thick, low) = (SHELF_M, 0.03, 0.1);
    let mut parts: Vec<Block> = legs([x, y], 0.04, z).collect();
    parts.extend((0..BOARDS).map(|k| {
        let at = low + (z - thick - low) * f64::from(k) / f64::from(BOARDS - 1);
        [[-x / 2.0, -y / 2.0, at], [x / 2.0, y / 2.0, at + thick]]
    }));
    shape::blocks(&parts, STEEL)
}
