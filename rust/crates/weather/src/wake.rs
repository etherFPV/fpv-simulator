//! Vent devant et derrière un bâtiment, d'après Röckle (1990), repris par Singh, Pardyjak et
//! Brown (AMS 104607) et par URock (GMD 16, 5703, 2023).
//!
//! **Comparé à un cube plein seulement.** L'effet des ouvertures est [supposé], non comparé.
use crate::grid::{Building, Grid, facing};
use crate::mean::profile;
use glam::{DVec2, dvec2};
use std::ops::Range;

/// Longueur de la poche où le vent s'inverse, derrière un bâtiment (Röckle).
pub(crate) fn cavity(length: f64, width: f64, height: f64) -> f64 {
    let (l, w) = (length.max(0.1 * height) / height, width / height);
    height * 1.8 * w / (l.powf(0.3) * (1.0 + 0.24 * w))
}

/// Longueur de la zone freinée devant un bâtiment (Bagal 2004).
fn front(width: f64, height: f64) -> f64 {
    let w = width / height;
    height * 1.5 * w / (1.0 + 0.8 * w)
}

impl Building {
    /// Vent perdu en ce point, pour un bâtiment sans ouverture. `at` : le long du vent, en travers.
    fn lost(&self, at: DVec2, z: f64, roughness: f64) -> f64 {
        let tall = self.height;
        let height = z - self.base;
        let half = 0.5 * (self.high.y - self.low.y);
        let aside = (at.y - self.low.y - half) / half;
        if aside.abs() >= 1.0 || !(0.0..tall).contains(&height) {
            return 0.0;
        }
        let row = ((at.y - self.low.y) / self.row) as usize;
        let Some([first, last]) = self.ends.get(row).filter(|e| e[0] <= e[1]) else {
            return 0.0;
        };
        let round = (1.0 - aside * aside).sqrt();
        let up = height / tall;
        let (here, roof) = (profile(height, roughness), profile(tall, roughness));
        let left = if at.x < *first {
            let reach = front(2.0 * half, tall) * round;
            let far = (first - at.x) / reach;
            if far >= 1.0 || up >= 0.6 * (1.0 - far * far).sqrt() {
                return 0.0;
            }
            0.4 * roof * up.powf(0.16)
        } else if at.x <= *last {
            0.0
        } else {
            let length = self.high.x - self.low.x;
            let pocket = cavity(length, 2.0 * half, tall) * round * (1.0 - up * up).sqrt();
            let far = (at.x - last) / pocket;
            if far <= 1.0 {
                -roof * (1.0 - far).powi(2)
            } else if far < 3.0 {
                here * (1.0 - far.powf(-1.5))
            } else {
                return 0.0;
            }
        };
        (here - left).max(0.0)
    }
}

/// Vent perdu dans chaque case, le long du vent, pour 1 m/s à 10 m. Avant conservation de l'air.
pub(crate) fn lost(grid: &Grid, buildings: &[Building], wind: DVec2, roughness: f64) -> Vec<f64> {
    let mut all = vec![0.0f64; grid.still.len()];
    for b in buildings {
        let [x, y, z] = region(grid, b, wind);
        for k in z {
            for j in y.clone() {
                for i in x.clone() {
                    let p = facing(grid.center([i, j, k]), wind);
                    // Deux sillages ne s'ajoutent pas : le plus fort compte.
                    let cell = &mut all[grid.index([i, j, k])];
                    *cell = cell.max(b.shut * b.lost(p.truncate(), p.z, roughness));
                }
            }
        }
    }
    all
}

/// Rectangle du monde qui contient un bâtiment, sa zone freinée devant et son sillage.
pub(crate) fn around(b: &Building, wind: DVec2) -> (DVec2, DVec2) {
    let (length, width) = (b.high.x - b.low.x, b.high.y - b.low.y);
    let from = b.low - dvec2(front(width, b.height), 0.0);
    let to = b.high + dvec2(3.0 * cavity(length, width, b.height), 0.0);
    let corners = [from, dvec2(from.x, to.y), to, dvec2(to.x, from.y)];
    let corners = corners.map(|c| wind * c.x + wind.perp() * c.y);
    let start = corners.into_iter().fold(corners[0], DVec2::min);
    let end = corners.into_iter().fold(corners[0], DVec2::max);
    (start, end)
}

/// Cases que ce bâtiment peut toucher, selon chaque axe.
fn region(grid: &Grid, b: &Building, wind: DVec2) -> [Range<usize>; 3] {
    let (start, end) = around(b, wind);
    let first = (start.extend(b.base) - grid.low) / grid.cell;
    let last = (end.extend(b.base + b.height) - grid.low) / grid.cell;
    let (first, last) = (first.floor().to_array(), last.ceil().to_array());
    // Un nombre négatif devient 0.
    std::array::from_fn(|a| first[a] as usize..(last[a] as usize).min(grid.size[a]))
}
