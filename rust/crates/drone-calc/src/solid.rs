//! Volumes pleins et homogènes.
use drone_spec::{Part, Placed, Shape};

pub type Matrix = [[f64; 3]; 3];

/// Volume avec sa masse et sa place.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub mass_kg: f64,
    pub shape: Shape,
    pub pos_m: [f64; 3],
    /// Autour de x, puis y, puis z, axes fixes.
    pub rot_deg: [f64; 3],
}

impl Piece {
    pub(crate) fn new(placed: &Placed, part: &Part, mass_kg: f64) -> Self {
        Self {
            mass_kg,
            shape: part.shape,
            pos_m: placed.pos_m,
            rot_deg: placed.rot_deg,
        }
    }

    /// Colonnes : axes de la pièce vus du drone.
    pub(crate) fn rotation(&self) -> Matrix {
        let [(sx, cx), (sy, cy), (sz, cz)] = self.rot_deg.map(|d| d.to_radians().sin_cos());
        [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ]
    }

    /// Inertie principale, autour du centre de la pièce.
    fn own_inertia(&self) -> [f64; 3] {
        let m = self.mass_kg / 12.0;
        match self.shape {
            Shape::Box { size_m: [x, y, z] } => [
                m * (y * y + z * z),
                m * (x * x + z * z),
                m * (x * x + y * y),
            ],
            Shape::Cylinder { radius_m, height_m } => {
                let r2 = radius_m * radius_m;
                let side = m * (3.0 * r2 + height_m * height_m);
                [side, side, m * 6.0 * r2]
            }
        }
    }

    /// Demi-côtés de la boîte alignée sur les axes du drone qui contient la pièce tournée.
    pub(crate) fn half_extent(&self) -> [f64; 3] {
        self.rotation().map(|row| match self.shape {
            Shape::Box { size_m } => (0..3).map(|k| row[k].abs() * size_m[k] / 2.0).sum(),
            Shape::Cylinder { radius_m, height_m } => {
                row[2].abs() * height_m / 2.0 + radius_m * row[0].hypot(row[1])
            }
        })
    }
}

/// Centre de gravité, et inertie autour de lui (rotation, puis axes parallèles).
pub fn balance(pieces: &[Piece]) -> ([f64; 3], Matrix) {
    let total: f64 = pieces.iter().map(|p| p.mass_kg).sum();
    let cg =
        std::array::from_fn(|k| pieces.iter().map(|p| p.mass_kg * p.pos_m[k]).sum::<f64>() / total);
    let mut inertia = [[0.0; 3]; 3];
    for p in pieces {
        let (r, own) = (p.rotation(), p.own_inertia());
        let d: [f64; 3] = std::array::from_fn(|k| p.pos_m[k] - cg[k]);
        let d2: f64 = d.iter().map(|v| v * v).sum();
        for i in 0..3 {
            // La moitié haute, recopiée : `physics.toml` exige une symétrie exacte.
            for j in i..3 {
                let turned: f64 = (0..3).map(|k| r[i][k] * own[k] * r[j][k]).sum();
                let same = if i == j { d2 } else { 0.0 };
                inertia[i][j] += turned + p.mass_kg * (same - d[i] * d[j]);
                inertia[j][i] = inertia[i][j];
            }
        }
    }
    (cg, inertia)
}
