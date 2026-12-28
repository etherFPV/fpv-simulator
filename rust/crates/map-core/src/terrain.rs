//! Sol fini : relief, puis aplanissement sous les bâtiments et le départ.
use crate::document::{Document, FlatParams, LayerContent, NoiseParams, Op};
use crate::layout::{GROUND, draw, mm};
use crate::overrides::layer_of;
use crate::{Code, MapError, bando, interior, shape};
use dscol::Mesh;
use std::cell::RefCell;
use std::collections::HashMap;

/// Le sol continue autour de la carte : le drone ne tombe pas au bord.
const MARGIN_M: f64 = 50.0;
/// Côté d'une maille du relief.
const STEP_M: f64 = 2.0;
/// Mailles par côté de tuile : 64 m.
const TILE: i64 = 32;
/// Plat au-delà du bâtiment : plus que la diagonale d'une maille, pour que toute maille qui
/// touche le bâtiment soit plate.
pub const APRON_M: f64 = 3.0;
/// Raccord entre le plat et le relief.
const BLEND_M: f64 = 10.0;
const OCTAVES: i32 = 3;

/// Rectangle tourné, au sol.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub center: [f64; 2],
    pub half: [f64; 2],
    pub yaw_deg: f64,
}

impl Rect {
    /// Distance au rectangle, nulle dedans.
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        let d = [x - self.center[0], y - self.center[1]];
        let d = crate::layout::turned(d, -self.yaw_deg);
        let out = [0, 1].map(|k| (d[k].abs() - self.half[k]).max(0.0));
        (out[0] * out[0] + out[1] * out[1]).sqrt()
    }

    pub fn corners(&self) -> [[f64; 2]; 4] {
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[u, v]| {
            let p = crate::layout::turned([u * self.half[0], v * self.half[1]], self.yaw_deg);
            [self.center[0] + p[0], self.center[1] + p[1]]
        })
    }

    /// Deux rectangles séparés de moins de `gap`, selon l'un de leurs axes.
    pub fn closer_than(&self, other: &Self, gap: f64) -> bool {
        ![self, other].iter().any(|r| {
            [[1.0, 0.0], [0.0, 1.0]].iter().any(|axis| {
                let axis = crate::layout::turned(*axis, r.yaw_deg);
                let span = |r: &Self| {
                    let on = r.corners().map(|p| p[0] * axis[0] + p[1] * axis[1]);
                    let low = on.iter().copied().fold(f64::INFINITY, f64::min);
                    (low, on.iter().copied().fold(f64::NEG_INFINITY, f64::max))
                };
                let ((a, b), (c, d)) = (span(self), span(other));
                c - b >= gap || a - d >= gap
            })
        })
    }
}

/// Emprise d'un bâtiment ; rien pour une autre couche.
pub fn footprint(content: &LayerContent) -> Option<Rect> {
    match content {
        LayerContent::Bando(p) => Some(bando::footprint(p)),
        LayerContent::Interior(p) => Some(interior::footprint(p)),
        _ => None,
    }
}

/// Départ dans une maison fermée : le drone ne peut pas en sortir. Une retouche de son
/// enveloppe peut l'ouvrir.
fn closed_in(d: &Document) -> bool {
    let [x, y] = d.course.start.xy_m;
    d.layers.iter().any(|l| {
        let mut shell = d.overrides.iter().filter(|o| {
            o.op != Op::Add && layer_of(&o.target) == l.id && interior::is_shell(&o.target)
        });
        matches!(&l.content, LayerContent::Interior(p)
            if interior::footprint(p).distance(x, y) == 0.0)
            && shell.next().is_none()
    })
}

struct Pad {
    rect: Rect,
    height: f64,
}

enum Relief {
    Flat(f64),
    Noise {
        seed: u64,
        layer: String,
        params: NoiseParams,
    },
}

pub struct Ground {
    relief: Relief,
    pads: Vec<Pad>,
    /// Maisons, dont le sol fini est au-dessus du terrain.
    floors: Vec<(Rect, f64)>,
    size: [f64; 2],
    margin: f64,
    /// Sommets déjà calculés : un long câble relit souvent les mêmes.
    known: RefCell<HashMap<[i64; 2], f64>>,
}

impl Ground {
    pub fn new(d: &Document) -> Result<Self, MapError> {
        let layer = &d.layers[0];
        let relief = match &layer.content {
            LayerContent::Noise(params) => Relief::Noise {
                seed: d.seed,
                layer: layer.id.clone(),
                params: params.clone(),
            },
            LayerContent::Flat(FlatParams { height_m }) => Relief::Flat(mm(*height_m)),
            // Refusé par le contrôle du document.
            _ => Relief::Flat(0.0),
        };
        let mut ground = Self {
            relief,
            pads: vec![],
            floors: vec![],
            size: d.size_m,
            margin: if closed_in(d) { 0.0 } else { MARGIN_M },
            known: RefCell::default(),
        };
        let raw = |rect: Rect| Pad {
            height: ground.raw(rect.center[0], rect.center[1]),
            rect,
        };
        let buildings = d.layers.iter().filter_map(|l| footprint(&l.content));
        let mut pads: Vec<_> = buildings.map(raw).collect();
        let [x, y] = d.course.start.xy_m;
        let start = Rect {
            center: [x, y],
            half: [2.0; 2],
            yaw_deg: 0.0,
        };
        // Près d'un bâtiment, le départ prend sa hauteur : pas de marche entre les deux.
        let near = pads.iter().map(|p| (p.rect, p.height));
        let mut near = near.filter(|(rect, _)| rect.closer_than(&start, 2.0 * APRON_M));
        let first = near.next().map(|(_, height)| height);
        if near.any(|(_, height)| Some(height) != first) {
            let message = "est entre deux bâtiments de hauteurs différentes : l'en éloigner";
            let path = "course.start.xy_m";
            return Err(MapError::new(Code::InvalidOp, path, message));
        }
        pads.push(Pad {
            height: first.unwrap_or_else(|| ground.raw(x, y)),
            rect: start,
        });
        ground.pads = pads;
        let floors = d.layers.iter().filter_map(|l| {
            let height = match &l.content {
                LayerContent::Interior(_) => interior::FLOOR_M,
                LayerContent::Bando(p) => bando::floor_m(p),
                _ => 0.0,
            };
            Some((footprint(&l.content)?, height)).filter(|f| f.1 > 0.0)
        });
        ground.floors = floors.collect();
        Ok(ground)
    }

    pub fn is_flat(&self) -> bool {
        matches!(self.relief, Relief::Flat(_))
    }

    fn raw(&self, x: f64, y: f64) -> f64 {
        match &self.relief {
            Relief::Flat(h) => *h,
            Relief::Noise {
                seed,
                layer,
                params,
            } => {
                let (mut sum, mut total, mut weight, mut size) = (0.0, 0.0, 1.0, params.scale_m);
                for octave in 0..OCTAVES {
                    sum += weight * noise(*seed, layer, octave, x / size, y / size);
                    total += weight;
                    weight *= 0.5;
                    size *= 0.5;
                }
                mm(params.height_m + params.amp_m * sum / total)
            }
        }
    }

    /// Sommet de la nappe, aplani.
    fn vertex(&self, i: i64, j: i64) -> f64 {
        if let Some(z) = self.known.borrow().get(&[i, j]) {
            return *z;
        }
        let z = self.flattened(i, j);
        self.known.borrow_mut().insert([i, j], z);
        z
    }

    fn flattened(&self, i: i64, j: i64) -> f64 {
        let (x, y) = (i as f64 * STEP_M, j as f64 * STEP_M);
        let (mut sum, mut total) = (self.raw(x, y), 1.0);
        for pad in &self.pads {
            let t = ((pad.rect.distance(x, y) - APRON_M) / BLEND_M).clamp(0.0, 1.0);
            if t == 0.0 {
                return pad.height;
            }
            // Poids infini au bord du plat, nul au bout du raccord.
            let far = t * t * (3.0 - 2.0 * t);
            let weight = (1.0 - far) / far;
            sum += weight * pad.height;
            total += weight;
        }
        mm(sum / total)
    }

    /// Altitude du sol fini : le terrain, ou le sol d'un bâtiment.
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let mut floors = self.floors.iter();
        let floor = floors.find(|(rect, _)| rect.distance(x, y) == 0.0);
        self.soil(x, y) + floor.map_or(0.0, |(_, height)| *height)
    }

    /// Altitude exacte de la surface, sur le triangle qui porte ce point.
    fn soil(&self, x: f64, y: f64) -> f64 {
        if let Relief::Flat(h) = self.relief {
            return h;
        }
        let (i, j) = ((x / STEP_M).floor(), (y / STEP_M).floor());
        let (u, v) = (x / STEP_M - i, y / STEP_M - j);
        let (i, j) = (i as i64, j as i64);
        let (a, c) = (self.vertex(i, j), self.vertex(i + 1, j + 1));
        if u >= v {
            let b = self.vertex(i + 1, j);
            a + u * (b - a) + v * (c - b)
        } else {
            let d = self.vertex(i, j + 1);
            a + v * (d - a) + u * (c - d)
        }
    }

    /// Clé, coin et maillage de chaque morceau de sol.
    pub fn pieces(&self, layer: &str) -> Vec<(String, [f64; 3], Mesh)> {
        if let Relief::Flat(h) = self.relief {
            let far = self.size.map(|s| mm(s) + self.margin);
            let slab = shape::slab([0.0 - self.margin; 2], far, GROUND);
            return vec![(layer.into(), [0.0, 0.0, h], slab)];
        }
        let low = (-self.margin / STEP_M).floor() as i64;
        let high = self
            .size
            .map(|s| ((s + self.margin) / STEP_M).ceil() as i64);
        let mut all = vec![];
        for tile_y in low.div_euclid(TILE)..=(high[1] - 1).div_euclid(TILE) {
            for tile_x in low.div_euclid(TILE)..=(high[0] - 1).div_euclid(TILE) {
                let start = [tile_x * TILE, tile_y * TILE];
                let from = start.map(|s| s.max(low));
                let to = [0, 1].map(|k| (start[k] + TILE).min(high[k]));
                let row = (to[0] - from[0] + 1) as u32;
                let mut mesh = Mesh {
                    vertices: vec![],
                    triangles: vec![],
                    triangle_materials: vec![],
                };
                for j in from[1]..=to[1] {
                    for i in from[0]..=to[0] {
                        let at = [i - start[0], j - start[1]].map(|n| (n as f64 * STEP_M) as f32);
                        if i < to[0] && j < to[1] {
                            let k = mesh.vertices.len() as u32;
                            // Même diagonale que `height`.
                            mesh.triangles.push([k, k + 1, k + row + 1]);
                            mesh.triangles.push([k, k + row + 1, k + row]);
                        }
                        mesh.vertices.push([at[0], at[1], self.vertex(i, j) as f32]);
                    }
                }
                mesh.triangle_materials = vec![GROUND; mesh.triangles.len()];
                let corner = start.map(|s| s as f64 * STEP_M);
                all.push((
                    format!("{layer}/{tile_x}_{tile_y}"),
                    [corner[0], corner[1], 0.0],
                    mesh,
                ));
            }
        }
        all
    }
}

/// Bruit de valeurs, entre -1 et 1, lisse d'une case à l'autre.
fn noise(seed: u64, layer: &str, octave: i32, x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (smooth(x - i), smooth(y - j));
    let at = |di: i64, dj: i64| {
        let (i, j) = (i as i64 + di, j as i64 + dj);
        2.0 * draw(seed, layer, &format!("relief/{octave}/{i}/{j}")) - 1.0
    };
    let low = at(0, 0) * (1.0 - u) + at(1, 0) * u;
    let high = at(0, 1) * (1.0 - u) + at(1, 1) * u;
    low * (1.0 - v) + high * v
}
