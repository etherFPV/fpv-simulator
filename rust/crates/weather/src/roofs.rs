//! Où il ne pleut pas : le point le plus haut du décor, vu du ciel.
use crate::grid::{scan, triangles};
use dscol::Scene;
use glam::DVec2;

/// Altitude du point le plus haut à chaque nœud d'une grille, x d'abord : `low` est le premier,
/// `step_m` l'écart. `-inf` : rien dessous. Les arbres n'abritent pas.
pub fn roofs(scene: &Scene, low: DVec2, step_m: f64, size: [usize; 2]) -> Vec<f32> {
    let mut top = vec![f32::NEG_INFINITY; size[0] * size[1]];
    // La direction ne sert qu'aux troncs, écartés ici.
    for t in triangles(scene, DVec2::X).0 {
        scan(&t, 2, low, step_m, |i, j, z| {
            if i < size[0] && j < size[1] {
                let one = &mut top[i + size[0] * j];
                *one = one.max(z as f32);
            }
        });
    }
    top
}
