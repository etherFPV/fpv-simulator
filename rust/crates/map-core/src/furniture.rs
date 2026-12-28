//! Meubles en pavés, et leur place dans une pièce. Un meuble qui ne tient pas est retiré.
use crate::document::Room;
use crate::layout::{FABRIC, Object, PARQUET, STEEL, draw, mm};
use crate::shape::{self, Block};
use dscol::Mesh;
use std::collections::BTreeMap;

/// Longueur, largeur, hauteur.
const TABLE_M: [f64; 3] = [1.33, 0.56, 0.83];
const CHAIR_M: [f64; 3] = [0.58, 0.43, 0.97];
const SHELF_M: [f64; 3] = [1.1, 0.5, 2.14];
/// Le long du mur, puis vers la pièce. Dimensions supposées, comme celles des suivants.
const BED_M: [f64; 3] = [1.4, 2.0, 0.9];
const SOFA_M: [f64; 3] = [2.0, 0.9, 0.85];
const WARDROBE_M: [f64; 3] = [1.2, 0.6, 2.0];
const WORKTOP_M: [f64; 3] = [1.8, 0.6, 0.9];
const STOOL_M: [f64; 3] = [0.35, 0.35, 0.45];
/// Place libre le long des grands côtés de la table : on passe dessous par là.
const AISLE_M: f64 = 0.5;
const TRIES: u32 = 12;

/// Coins bas et haut, au sol.
pub type Area = [[f64; 2]; 2];

/// Une pièce à meubler. `taken` : devant les portes, puis sous chaque meuble posé.
pub struct Furnish<'a> {
    pub all: &'a mut BTreeMap<String, Object>,
    pub room_key: &'a str,
    pub seed: u64,
    /// Part des meubles présents.
    pub share: f64,
    pub room: &'a Area,
    pub taken: Vec<Area>,
    /// Devant les fenêtres, interdit à ce qui dépasse l'appui.
    pub windows: &'a [Area],
    pub sill_m: f64,
}

impl Furnish<'_> {
    /// Meubles d'une maison à une ou deux pièces.
    pub fn small_house(mut self) {
        self.table_set();
        self.shelf();
    }

    /// Les plus grands d'abord.
    pub fn by_kind(mut self, kind: Room) {
        match kind {
            Room::Living => {
                self.against_wall("canape", SOFA_M, sofa);
                self.table_set();
                self.shelf();
            }
            Room::Kitchen => {
                self.against_wall("plan", WORKTOP_M, worktop);
                self.table_set();
                self.stool();
            }
            Room::Bedroom => {
                self.against_wall("lit", BED_M, bed);
                self.against_wall("armoire", WARDROBE_M, wardrobe);
                self.stool();
            }
            Room::Bath => {}
        }
    }

    /// La place se décide même pour un meuble absent : en ajouter un ne déplace pas les autres.
    fn put(&mut self, name: &str, mesh: Mesh, at: [f64; 2], yaw: f64) {
        let key = format!("{}/{name}", self.room_key);
        if draw(self.seed, &key, "presence") < self.share {
            self.all
                .insert(key, Object::mesh(mesh, [at[0], at[1], 0.0], yaw));
        }
    }

    /// Table et ses deux chaises.
    fn table_set(&mut self) {
        let (seed, room) = (self.seed, self.room);
        let room_key = self.room_key;
        let key = format!("{room_key}/table");
        let turn = usize::from(draw(seed, &key, "sens") < 0.5);
        let zone = [TABLE_M[0], TABLE_M[1] + 2.0 * AISLE_M];
        let spot = (0..TRIES).find_map(|n| {
            // Vers le milieu de la pièce.
            let at = [0, 1].map(|a| {
                let t = 0.25 + 0.5 * draw(seed, &key, &format!("place{n}/{a}"));
                mm(room[0][a] + (room[1][a] - room[0][a]) * t)
            });
            fits(area(at, zone, turn), room, &self.taken).then_some(at)
        });
        if let Some(at) = spot {
            self.taken.push(area(at, zone, turn));
            self.put("table", table(), at, 90.0 * turn as f64);
            for (k, sign) in [-1.0, 1.0].into_iter().enumerate() {
                let name = format!("chaise{k}");
                let back = 0.03 + 0.2 * draw(seed, &format!("{room_key}/{name}"), "recul");
                let mut spot = at;
                spot[turn] = mm(at[turn] + sign * (TABLE_M[0] / 2.0 + back + CHAIR_M[0] / 2.0));
                let place = area(spot, [CHAIR_M[0], CHAIR_M[1]], turn);
                if fits(place, room, &self.taken) {
                    self.taken.push(place);
                    // Le dossier est du côté opposé à la table.
                    let yaw = 90.0 * turn as f64 + 180.0 * k as f64;
                    self.put(&name, chair(), spot, yaw);
                }
            }
        }
    }

    fn shelf(&mut self) {
        if let Some((at, along, _)) = self.wall_spot("etagere", SHELF_M) {
            self.put("etagere", shelf(), at, 90.0 * along as f64);
        }
    }

    /// Le dos du meuble, vers -y, est contre le mur.
    fn against_wall(&mut self, name: &str, size: [f64; 3], mesh: fn() -> Mesh) {
        if let Some((at, along, high)) = self.wall_spot(name, size) {
            let yaw = match (along, high) {
                (0, false) => 0.0,
                (0, true) => 180.0,
                (_, false) => -90.0,
                (_, true) => 90.0,
            };
            self.taken.push(area(at, [size[0], size[1]], along));
            self.put(name, mesh(), at, yaw);
        }
    }

    /// Place libre contre un mur : milieu, axe du mur, et vrai pour le mur du côté haut.
    fn wall_spot(&self, name: &str, size: [f64; 3]) -> Option<([f64; 2], usize, bool)> {
        let key = format!("{}/{name}", self.room_key);
        let room = self.room;
        (0..TRIES).find_map(|n| {
            let pick = |usage: &str| draw(self.seed, &key, &format!("{usage}{n}"));
            let along = usize::from(pick("mur") < 0.5);
            let high = pick("cote") < 0.5;
            let mut at = [0.0; 2];
            let half = size[0] / 2.0;
            let (low, top) = (room[0][along] + half, room[1][along] - half);
            at[along] = mm(low + (top - low) * pick("place"));
            let from_wall = size[1] / 2.0 + 0.01;
            at[1 - along] = mm(if high {
                room[1][1 - along] - from_wall
            } else {
                room[0][1 - along] + from_wall
            });
            let place = area(at, [size[0], size[1]], along);
            let windows = if size[2] > self.sill_m {
                self.windows
            } else {
                &[]
            };
            let free = fits(place, room, &self.taken) && fits(place, room, windows);
            free.then_some((at, along, high))
        })
    }

    fn stool(&mut self) {
        let key = format!("{}/tabouret", self.room_key);
        let spot = (0..TRIES).find_map(|n| {
            let at = [0, 1].map(|a| {
                let (low, high) = (self.room[0][a] + 0.2, self.room[1][a] - 0.2);
                mm(low + (high - low) * draw(self.seed, &key, &format!("place{n}/{a}")))
            });
            let place = area(at, [STOOL_M[0], STOOL_M[1]], 0);
            fits(place, self.room, &self.taken).then_some((at, place))
        });
        if let Some((at, place)) = spot {
            self.taken.push(place);
            self.put("tabouret", stool(), at, 0.0);
        }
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

/// Sommier plein, sans vide où se coincer, et tête de lit contre le mur.
fn bed() -> Mesh {
    let [x, y, z] = BED_M.map(|s| s / 2.0);
    let parts = [
        [[-x, -y, 0.0], [x, y, 0.5]],
        [[-x, -y, 0.5], [x, -y + 0.05, 2.0 * z]],
    ];
    shape::blocks(&parts, FABRIC)
}

/// Assise, dossier et deux accoudoirs.
fn sofa() -> Mesh {
    let [x, y, z] = [SOFA_M[0] / 2.0, SOFA_M[1] / 2.0, SOFA_M[2]];
    let arm = 0.2;
    let parts = [
        [[-x, -y, 0.0], [x, y, 0.42]],
        [[-x, -y, 0.42], [x, -y + 0.25, z]],
        [[-x, -y + 0.25, 0.42], [-x + arm, y, 0.62]],
        [[x - arm, -y + 0.25, 0.42], [x, y, 0.62]],
    ];
    shape::blocks(&parts, FABRIC)
}

fn wardrobe() -> Mesh {
    shape::block(WARDROBE_M, PARQUET)
}

fn worktop() -> Mesh {
    shape::block(WORKTOP_M, PARQUET)
}

fn stool() -> Mesh {
    let [x, y, z] = STOOL_M;
    let under = z - 0.04;
    let mut parts: Vec<Block> = legs([x, y], 0.03, under).collect();
    parts.push([[-x / 2.0, -y / 2.0, under], [x / 2.0, y / 2.0, z]]);
    shape::blocks(&parts, PARQUET)
}
