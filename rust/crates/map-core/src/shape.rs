//! Maillages des objets, dans leur repère : x vers l'avant, y à gauche, z en haut.
use drone_course::Side;
use dscol::Mesh;
use glam::DVec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Épaisseur des barres d'un portique, sauf demande contraire.
pub const BAR_M: f64 = 0.1;
const POLE_M: f64 = 0.04;

pub type Block = [[f64; 3]; 2];

/// Boîtes données par leurs coins bas et haut.
pub fn blocks(list: &[Block], material: u32) -> Mesh {
    let mut mesh = Mesh {
        vertices: vec![],
        triangles: vec![],
        triangle_materials: vec![],
    };
    for corners in list {
        let first = mesh.vertices.len() as u32;
        for k in 0..8 {
            let pick = |axis: usize| corners[(k >> axis) & 1][axis] as f32;
            mesh.vertices.push([pick(0), pick(1), pick(2)]);
        }
        // Sens antihoraire vu de l'extérieur.
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            mesh.triangles.push([a, b, c].map(|v| v + first));
            mesh.triangles.push([a, c, d].map(|v| v + first));
        }
    }
    mesh.triangle_materials = vec![material; mesh.triangles.len()];
    mesh
}

/// Trou dans un mur, centré dans sa longueur.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub width_m: f64,
    pub height_m: f64,
    /// Hauteur du bord bas, depuis le pied du mur.
    pub bottom_m: f64,
}

/// Pavé posé sur z = 0, centré en x et y.
pub fn block([x, y, z]: [f64; 3], material: u32) -> Mesh {
    blocks(
        &[[[-x / 2.0, -y / 2.0, 0.0], [x / 2.0, y / 2.0, z]]],
        material,
    )
}

/// Pavé percé de part en part, dont il reste un bord de largeur `edge`.
pub fn ring([x, y, z]: [f64; 3], edge: f64, material: u32) -> Mesh {
    let ([x, y], [u, v]) = ([x / 2.0, y / 2.0], [x / 2.0 - edge, y / 2.0 - edge]);
    let parts = [
        [[-x, -y, 0.0], [x, -v, z]],
        [[-x, v, 0.0], [x, y, z]],
        [[-x, -v, 0.0], [-u, v, z]],
        [[u, -v, 0.0], [x, v, z]],
    ];
    blocks(&parts, material)
}

/// Dents de chaque bord d'une dalle cassée.
pub const TEETH: usize = 6;
/// Tranches d'un mur cassé.
pub const SLICES: usize = 8;

/// Dalle carrée au trou irrégulier : longueur des dents des bords sud, nord, ouest et est.
pub fn broken_slab(side: f64, z: f64, teeth: [[f64; TEETH]; 4], material: u32) -> Mesh {
    let (half, step) = (side / 2.0, side / TEETH as f64);
    let mut parts = vec![];
    for k in 0..TEETH {
        let low = k as f64 * step - half;
        let high = low + step;
        let [south, north, west, east] = teeth.map(|t| t[k]);
        parts.extend([
            [[low, -half, 0.0], [high, south - half, z]],
            [[low, half - north, 0.0], [high, half, z]],
            [[-half, low, 0.0], [west - half, high, z]],
            [[half - east, low, 0.0], [half, high, z]],
        ]);
    }
    blocks(&parts, material)
}

/// Mur dont il reste des tranches de hauteurs différentes.
pub fn broken_wall([x, y, _]: [f64; 3], heights: [f64; SLICES], material: u32) -> Mesh {
    let step = x / SLICES as f64;
    let part = |k: usize| {
        let low = k as f64 * step - x / 2.0;
        [[low, -y / 2.0, 0.0], [low + step, y / 2.0, heights[k]]]
    };
    blocks(&std::array::from_fn::<_, SLICES, _>(part), material)
}

/// Dalle inclinée vers x, le pied à z = 0, calée par un bloc sous son bout haut.
pub fn leaning([length, width, thick]: [f64; 3], tilt_deg: f64, material: u32) -> Mesh {
    const PROP_M: f64 = 0.4;
    let (s, c) = libm::sincos(tilt_deg.to_radians());
    let mut mesh = blocks(
        &[[[0.0, -width / 2.0, 0.0], [length, width / 2.0, thick]]],
        material,
    );
    for v in &mut mesh.vertices {
        let [x, z] = [f64::from(v[0]), f64::from(v[2])];
        *v = [(x * c - z * s) as f32, v[1], (x * s + z * c) as f32];
    }
    // Le bloc touche le dessous de la dalle par son bord le plus bas.
    let from = 0.8 * length * c - PROP_M / 2.0;
    let half = width / 4.0;
    let prop = blocks(
        &[[[from, -half, 0.0], [from + PROP_M, half, from * s / c]]],
        material,
    );
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(prop.vertices);
    let shifted = prop.triangles.iter().map(|t| t.map(|v| v + first));
    mesh.triangles.extend(shifted);
    mesh.triangle_materials.extend(prop.triangle_materials);
    for v in &mut mesh.vertices {
        v[0] -= (length * c / 2.0) as f32;
    }
    mesh
}

/// Cylindre d'axe z, percé d'un trou de rayon `inner` s'il n'est pas nul.
pub fn tube([outer, inner]: [f64; 2], [low, high]: [f64; 2], material: u32) -> Mesh {
    /// Écart de 3,4 % du rayon entre le cercle et le milieu d'un côté.
    const SIDES: u32 = 12;
    let ring = |radius: f64, z: f64| {
        (0..SIDES).map(move |k| {
            let (s, c) = libm::sincos(f64::from(k) * std::f64::consts::TAU / f64::from(SIDES));
            [(radius * c) as f32, (radius * s) as f32, z as f32]
        })
    };
    let hollow = inner > 0.0;
    let mut vertices: Vec<_> = ring(outer, low).chain(ring(outer, high)).collect();
    if hollow {
        vertices.extend(ring(inner, low).chain(ring(inner, high)));
    } else {
        vertices.extend([[0.0, 0.0, low as f32], [0.0, 0.0, high as f32]]);
    }
    let mut triangles = vec![];
    for k in 0..SIDES {
        let n = (k + 1) % SIDES;
        let [a, b, c, d] = [k, n, n + SIDES, k + SIDES];
        triangles.extend([[a, b, c], [a, c, d]]);
        if hollow {
            let [e, f, g, h] = [a, b, c, d].map(|v| v + 2 * SIDES);
            triangles.extend([
                [e, g, f],
                [e, h, g],
                [d, c, g],
                [d, g, h],
                [a, f, b],
                [a, e, f],
            ]);
        } else {
            triangles.extend([[2 * SIDES, b, a], [2 * SIDES + 1, d, c]]);
        }
    }
    Mesh {
        triangle_materials: vec![material; triangles.len()],
        vertices,
        triangles,
    }
}

/// Tronc d'axe z : son rayon en haut est `top` fois celui du bas.
pub fn tapered(radius: f64, top: f64, [low, high]: [f64; 2], material: u32) -> Mesh {
    let mut mesh = tube([radius, 0.0], [low, high], material);
    for v in mesh.vertices.iter_mut().filter(|v| v[2] == high as f32) {
        v[0] = (f64::from(v[0]) * top) as f32;
        v[1] = (f64::from(v[1]) * top) as f32;
    }
    mesh
}

/// Tube plein à huit faces le long d'un axe : place et rayon de chaque point.
pub fn bent(axis: &[[f64; 4]], material: u32) -> Mesh {
    const FACES: u32 = 8;
    // Entre le cercle dans les faces et celui des coins : 4 % d'écart de chaque côté.
    let round = 2.0 / (1.0 + libm::cos(std::f64::consts::PI / f64::from(FACES)));
    let at = |k: usize| DVec3::new(axis[k][0], axis[k][1], axis[k][2]);
    let last = axis.len() - 1;
    let mut vertices = vec![];
    for (k, point) in axis.iter().enumerate() {
        let way = (at((k + 1).min(last)) - at(k.saturating_sub(1))).normalize();
        let side = way.cross(DVec3::X).normalize().cross(way);
        let other = way.cross(side);
        for n in 0..FACES {
            let (s, c) = libm::sincos(std::f64::consts::TAU * f64::from(n) / f64::from(FACES));
            let p = at(k) + (side * c + other * s) * (point[3] * round);
            vertices.push(p.to_array().map(|x| x as f32));
        }
    }
    let foot = vertices.len() as u32;
    vertices.extend([at(0), at(last)].map(|p| p.to_array().map(|x| x as f32)));
    let mut triangles = vec![];
    for n in 0..FACES {
        let next = (n + 1) % FACES;
        for low in (0..last as u32).map(|k| k * FACES) {
            let [a, b, c, d] = [low + n, low + next, low + FACES + next, low + FACES + n];
            triangles.extend([[a, b, c], [a, c, d]]);
        }
        let top = last as u32 * FACES;
        triangles.extend([[foot, next, n], [foot + 1, top + n, top + next]]);
    }
    Mesh {
        triangle_materials: vec![material; triangles.len()],
        vertices,
        triangles,
    }
}

/// Le même objet, dont l'axe z devient l'axe x.
pub fn lying(mut mesh: Mesh) -> Mesh {
    mesh.vertices.iter_mut().for_each(|v| v.rotate_right(1));
    mesh
}

/// Mur le long de x, posé sur z = 0. Taille : longueur, épaisseur, hauteur.
pub fn wall(size: [f64; 3], opening: Option<&Opening>, material: u32) -> Mesh {
    let Some(o) = opening else {
        return block(size, material);
    };
    let ([x, y], w) = ([size[0] / 2.0, size[1] / 2.0], o.width_m / 2.0);
    let (low, high) = (o.bottom_m, o.bottom_m + o.height_m);
    let parts = [
        [[-x, -y, 0.0], [-w, y, size[2]]],
        [[w, -y, 0.0], [x, y, size[2]]],
        [[-w, -y, 0.0], [w, y, low]],
        [[-w, -y, high], [w, y, size[2]]],
    ];
    // Une porte n'a pas d'allège.
    let solid = |b: &Block| (0..3).all(|k| b[1][k] - b[0][k] > 1e-6);
    let parts: Vec<_> = parts.into_iter().filter(solid).collect();
    blocks(&parts, material)
}

/// Dalle dont le dessus est à z = 0.
pub fn slab(low: [f64; 2], high: [f64; 2], material: u32) -> Mesh {
    blocks(
        &[[[low[0], low[1], -1.0], [high[0], high[1], 0.0]]],
        material,
    )
}

/// Cadre autour d'une ouverture. Sans barre basse quand le portique est posé au sol.
/// `legs` : longueur ajoutée aux montants gauche et droit, pour un sol en pente.
pub fn gate(
    [width, height]: [f64; 2],
    bar: f64,
    bottom: bool,
    legs: [f64; 2],
    material: u32,
) -> Mesh {
    let (x, w, h) = (bar / 2.0, width / 2.0, height / 2.0);
    let foot = if bottom { h + bar } else { h };
    let mut bars = vec![
        [[-x, w, -foot - legs[0]], [x, w + bar, h + bar]],
        [[-x, -w - bar, -foot - legs[1]], [x, -w, h + bar]],
        [[-x, -w, h], [x, w, h + bar]],
    ];
    if bottom {
        bars.push([[-x, -w, -h - bar], [x, w, -h]]);
    }
    blocks(&bars, material)
}

/// Mât, et toile du côté où l'on ne passe pas.
pub fn flag(width: f64, height: f64, side: Side, leg: f64, material: u32) -> Mesh {
    let (p, h) = (POLE_M / 2.0, height / 2.0);
    let (low, high) = match side {
        Side::Left => (-width, -p),
        Side::Right => (p, width),
    };
    let cloth = [[-0.01, low, -h], [0.01, high, h]];
    blocks(&[[[-p, -p, -h - leg], [p, p, h]], cloth], material)
}

/// `leg` : prolongement vers le bas, pour un sol en pente.
pub fn hurdle(width: f64, height: f64, leg: f64, material: u32) -> Mesh {
    let (x, w, h) = (BAR_M / 2.0, width / 2.0, height / 2.0);
    blocks(&[[[-x, -w, -h - leg], [x, w, h]]], material)
}
