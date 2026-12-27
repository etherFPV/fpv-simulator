//! Maillages des objets, dans leur repère : x vers l'avant, y à gauche, z en haut.
use drone_course::Side;
use dscol::Mesh;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Épaisseur des barres d'un portique.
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
pub fn gate(width: f64, height: f64, bottom: bool, legs: [f64; 2], material: u32) -> Mesh {
    let (x, w, h) = (BAR_M / 2.0, width / 2.0, height / 2.0);
    let foot = if bottom { h + BAR_M } else { h };
    let mut bars = vec![
        [[-x, w, -foot - legs[0]], [x, w + BAR_M, h + BAR_M]],
        [[-x, -w - BAR_M, -foot - legs[1]], [x, -w, h + BAR_M]],
        [[-x, -w, h], [x, w, h + BAR_M]],
    ];
    if bottom {
        bars.push([[-x, -w, -h - BAR_M], [x, w, -h]]);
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
