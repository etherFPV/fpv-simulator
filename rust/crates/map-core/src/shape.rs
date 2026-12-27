//! Maillages des objets, dans leur repère : x vers l'avant, y à gauche, z en haut.
use drone_course::Side;
use dscol::Mesh;

/// Épaisseur des barres d'un portique.
pub const BAR_M: f64 = 0.1;
const POLE_M: f64 = 0.04;

type Block = [[f64; 3]; 2];

/// Boîtes données par leurs coins bas et haut.
fn blocks(list: &[Block], material: u32) -> Mesh {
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

/// Dalle dont le dessus est à z = 0.
pub fn slab(low: [f64; 2], high: [f64; 2], material: u32) -> Mesh {
    blocks(
        &[[[low[0], low[1], -1.0], [high[0], high[1], 0.0]]],
        material,
    )
}

/// Cadre autour d'une ouverture. Sans barre basse quand le portique est posé au sol.
pub fn gate(width: f64, height: f64, bottom: bool, material: u32) -> Mesh {
    let (x, w, h) = (BAR_M / 2.0, width / 2.0, height / 2.0);
    let foot = if bottom { h + BAR_M } else { h };
    let mut bars = vec![
        [[-x, w, -foot], [x, w + BAR_M, h + BAR_M]],
        [[-x, -w - BAR_M, -foot], [x, -w, h + BAR_M]],
        [[-x, -w, h], [x, w, h + BAR_M]],
    ];
    if bottom {
        bars.push([[-x, -w, -h - BAR_M], [x, w, -h]]);
    }
    blocks(&bars, material)
}

/// Mât, et toile du côté où l'on ne passe pas.
pub fn flag(width: f64, height: f64, side: Side, material: u32) -> Mesh {
    let (p, h) = (POLE_M / 2.0, height / 2.0);
    let (low, high) = match side {
        Side::Left => (-width, -p),
        Side::Right => (p, width),
    };
    let cloth = [[-0.01, low, -h], [0.01, high, h]];
    blocks(&[[[-p, -p, -h], [p, p, h]], cloth], material)
}

pub fn hurdle(width: f64, height: f64, material: u32) -> Mesh {
    let (x, w, h) = (BAR_M / 2.0, width / 2.0, height / 2.0);
    blocks(&[[[-x, -w, -h], [x, w, h]]], material)
}
