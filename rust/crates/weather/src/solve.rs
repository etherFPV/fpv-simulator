//! Conservation de l'air : corrige un vent pour que chaque case perde autant d'air qu'elle en
//! reçoit, sans rien faire passer par un mur. Seulement des additions et des produits, un nombre
//! fixe de passages : même résultat sur toute machine.
use crate::grid::Grid;
use glam::DVec3;

/// Assez pour 1 % d'écart au plus : 0,5 % mesuré sur les deux plus grandes cartes.
const PASSES: usize = 100;
/// Entre 1 et 2 : va plus vite que la correction simple.
const PUSH: f32 = 1.9;

/// Vent au centre de chaque case, à partir du vent voulu.
pub(crate) fn conserve(grid: &Grid, wanted: &[DVec3]) -> Vec<DVec3> {
    let faces = fluxes(grid, wanted);
    let strides = grid.strides();
    let mean =
        |n: usize, axis: usize| 0.5 * f64::from(faces[n][axis] + faces[n - strides[axis]][axis]);
    let cells = grid.cells().enumerate();
    cells
        .map(|(n, at)| match (grid.still[n], grid.is_rim(at)) {
            (true, _) => DVec3::ZERO,
            (false, true) => wanted[n],
            (false, false) => DVec3::from_array([0, 1, 2].map(|axis| mean(n, axis))),
        })
        .collect()
}

/// Air qui passe vers la case suivante, selon chaque axe, par unité de surface.
fn fluxes(grid: &Grid, wanted: &[DVec3]) -> Vec<[f32; 3]> {
    let strides = grid.strides();
    let mut open = vec![[0.0; 3]; wanted.len()];
    let mut faces = vec![[0.0; 3]; wanted.len()];
    for (n, at) in grid.cells().enumerate() {
        for axis in 0..3 {
            if at[axis] + 1 < grid.size[axis] {
                let share = grid.open(n, axis);
                let both = wanted[n] + wanted[n + strides[axis]];
                open[n][axis] = share as f32;
                faces[n][axis] = (share * 0.5 * both.to_array()[axis]) as f32;
            }
        }
    }
    // Une case sur deux dans chaque rangée, puis les autres : aucune n'attend le résultat de sa
    // voisine, et le processeur en mène plusieurs de front.
    let [wide, deep, tall] = grid.size;
    let rows = (0..tall).flat_map(|k| (0..deep).map(move |j| [j, k]));
    let order = rows.flat_map(|[j, k]| {
        let half = move |odd| (odd..wide).step_by(2).map(move |i| [i, j, k]);
        (0..2).flat_map(half)
    });
    // Une case du bord échange librement avec le dehors : elle n'est jamais corrigée.
    let inner: Vec<(usize, f32)> = order
        .filter(|at| !grid.is_rim(*at) && !grid.still[grid.index(*at)])
        .filter_map(|at| {
            let n = grid.index(at);
            let ways = (0..3).map(|a| open[n][a] + open[n - strides[a]][a]);
            let ways: f32 = ways.sum();
            (ways > 0.0).then_some((n, -PUSH / ways))
        })
        .collect();
    for _ in 0..PASSES {
        for &(n, gain) in &inner {
            let back = strides.map(|s| n - s);
            let mut leaving = 0.0;
            for axis in 0..3 {
                leaving += faces[n][axis] - faces[back[axis]][axis];
            }
            let push = gain * leaving;
            for axis in 0..3 {
                faces[n][axis] += push * open[n][axis];
                faces[back[axis]][axis] -= push * open[back[axis]][axis];
            }
        }
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec3;

    #[test]
    fn each_cell_loses_what_it_receives() {
        // Mur percé, à mi-chemin, dans un vent qui le traverse.
        let wall = |y: [f64; 2], z: [f64; 2]| {
            let p = |a: usize, b: usize| dvec3(20.3, y[a], z[b]);
            [[p(0, 0), p(1, 0), p(1, 1)], [p(0, 0), p(1, 1), p(0, 1)]]
        };
        let all = [
            wall([10.0, 18.0], [0.0, 8.0]),
            wall([22.0, 30.0], [0.0, 8.0]),
        ]
        .concat();
        let low = dvec3(0.0, 0.0, -2.0);
        let grid = Grid::new(&all, low, 2.0, [30, 20, 10], 0.0);
        let faces = fluxes(&grid, &vec![DVec3::X; 6000]);
        let strides = grid.strides();
        let mut checked = 0;
        for (n, at) in grid.cells().enumerate() {
            if grid.still[n] || grid.is_rim(at) {
                continue;
            }
            let leaving = (0..3).map(|a| faces[n][a] - faces[n - strides[a]][a]);
            let left: f32 = leaving.sum();
            assert!(left.abs() < 0.01, "{at:?} : {left}");
            checked += 1;
        }
        assert!(checked > 3000);
        // Le mur arrête, le trou laisse passer.
        let through = |at| faces[grid.index(at)][0];
        assert_eq!(through([9, 6, 3]), 0.0);
        assert!(through([9, 9, 3]) > 0.5);
    }
}
