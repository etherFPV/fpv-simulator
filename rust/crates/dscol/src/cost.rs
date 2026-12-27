//! Coût d'un décor pour la simulation : nombre de triangles, et leur densité.
use crate::{DscolError, Instance, Mesh, Scene};
use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

/// Case à peine plus grande que le drone, alignée sur l'origine du monde.
pub const CELL_M: f64 = 0.25;
/// Environ 2 cm de côté par triangle sur une surface simple.
pub const MAX_IN_CELL: usize = 256;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_PLACED: usize = 10_000_000;
const MAX_INSTANCES: usize = 100_000;

type Cell = [i32; 3];
type Counts = HashMap<Cell, u32, BuildHasherDefault<CellHasher>>;

/// Des millions de cases : le hachage ordinaire prendrait l'essentiel du temps.
#[derive(Default)]
struct CellHasher(u64);

impl Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_i32(i32::from(*b));
        }
    }
    fn write_i32(&mut self, v: i32) {
        self.0 = (self.0.rotate_left(23) ^ u64::from(v as u32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_usize(&mut self, _: usize) {}
}

pub fn check(scene: &Scene) -> Result<(), DscolError> {
    let limit = |what, count, max| {
        if count > max {
            return Err(DscolError::TooMany { what, count, max });
        }
        Ok(())
    };
    let size = |m: &Mesh| m.triangles.len();
    limit(
        "triangles",
        scene.meshes.iter().map(size).sum(),
        MAX_TRIANGLES,
    )?;
    let placed = scene
        .instances
        .iter()
        .map(|i| size(&scene.meshes[i.mesh as usize]));
    limit("triangles posés", placed.sum(), MAX_PLACED)?;
    limit(
        "objets",
        scene.instances.len() + scene.capsules.len(),
        MAX_INSTANCES,
    )?;

    let mut counts = Counts::default();
    for i in &scene.instances {
        small_triangles(&scene.meshes[i.mesh as usize], i, |cell| {
            *counts.entry(cell).or_insert(0) += 1;
        });
    }
    // À nombre égal, la première case : le message ne dépend pas de l'ordre de la table.
    let worst = counts
        .iter()
        .max_by_key(|(cell, n)| (**n, std::cmp::Reverse(**cell)));
    let Some((&cell, &count)) = worst.filter(|(_, n)| **n as usize > MAX_IN_CELL) else {
        return Ok(());
    };
    let mut objects = BTreeSet::new();
    for i in &scene.instances {
        small_triangles(&scene.meshes[i.mesh as usize], i, |c| {
            if c == cell {
                objects.insert(i.object_id);
            }
        });
    }
    Err(DscolError::TooDense {
        objects: objects.into_iter().collect(),
        count: count as usize,
    })
}

/// Case du centre de chaque triangle dont la boîte tient dans une case. Les plus grands ne
/// pèsent pas sur le calcul.
fn small_triangles(mesh: &Mesh, place: &Instance, mut found: impl FnMut(Cell)) {
    let axes = axes(place);
    for t in &mesh.triangles {
        let corners = t.map(|v| {
            let v = mesh.vertices[v as usize].map(f64::from);
            [0, 1, 2].map(|k| {
                place.position[k] + axes[0][k] * v[0] + axes[1][k] * v[1] + axes[2][k] * v[2]
            })
        });
        let [a, b, c] = corners;
        let low = [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k]));
        let high = [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k]));
        if (0..3).all(|k| high[k] - low[k] < CELL_M) {
            found([0, 1, 2].map(|k| ((low[k] + high[k]) / (2.0 * CELL_M)).floor() as i32));
        }
    }
}

/// Images des axes locaux, échelle comprise.
fn axes(place: &Instance) -> [[f64; 3]; 3] {
    let [w, x, y, z] = place.rotation_wxyz;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + w * z),
            2.0 * (x * z - w * y),
        ],
        [
            2.0 * (x * y - w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + w * x),
        ],
        [
            2.0 * (x * z + w * y),
            2.0 * (y * z - w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
    .map(|axis| axis.map(|v| v * place.scale))
}
