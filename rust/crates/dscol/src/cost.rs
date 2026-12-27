//! Coût d'un décor pour la simulation : nombre de triangles, et leur densité.
use crate::{DscolError, Instance, Mesh, Scene};
use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

/// Case à peine plus grande que le drone, alignée sur l'origine du monde.
pub const CELL_M: f64 = 0.25;
/// Environ 2 cm de côté par triangle sur une surface simple.
pub const MAX_IN_CELL: usize = 256;
/// Grands triangles qui traversent une même case. Mesuré : 256 coûtent 0,2 ms par pas, 512
/// plus de 1 ms, et les petits s'y ajoutent.
const MAX_LARGE_IN_CELL: usize = 128;
/// Borne la durée du contrôle, quel que soit le décor : intersections calculées, et triangles
/// simplement triés, qui coûtent [`SORTED_PER_CHECK`] fois moins.
const MAX_CHECKS: usize = 28_000_000;
const SORTED_PER_CHECK: usize = 4;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_PLACED: usize = 10_000_000;
pub const MAX_OBJECTS: usize = 100_000;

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
        MAX_OBJECTS,
    )?;

    let mut counts = Counts::default();
    let mut large = vec![];
    for (rank, i) in scene.instances.iter().enumerate() {
        let mesh = &scene.meshes[i.mesh as usize];
        let axes = axes(i);
        for t in 0..mesh.triangles.len() {
            match small_cell(&corners(mesh, i, &axes, t)) {
                Some(cell) => *counts.entry(cell).or_insert(0) += 1,
                None => large.push((rank as u32, t as u32)),
            }
        }
    }
    large.extend((0..scene.capsules.len()).map(|c| (CAPSULE, c as u32)));
    // À nombre égal, la première case : le message ne dépend pas de l'ordre de la table.
    let worst = counts
        .iter()
        .max_by_key(|(cell, n)| (**n, std::cmp::Reverse(**cell)));
    let Some((&cell, &count)) = worst.filter(|(_, n)| **n as usize > MAX_IN_CELL) else {
        return LargeTriangles::new(scene).check(large);
    };
    let mut objects = BTreeSet::new();
    for i in &scene.instances {
        let mesh = &scene.meshes[i.mesh as usize];
        let axes = axes(i);
        if (0..mesh.triangles.len()).any(|t| small_cell(&corners(mesh, i, &axes, t)) == Some(cell))
        {
            objects.insert(i.object_id);
        }
    }
    Err(DscolError::TooDense {
        objects: objects.into_iter().collect(),
        count: count as usize,
    })
}

type Point = [f64; 3];

/// Sommets d'un triangle, dans le monde.
fn corners(mesh: &Mesh, place: &Instance, axes: &[Point; 3], t: usize) -> [Point; 3] {
    mesh.triangles[t].map(|v| {
        let v = mesh.vertices[v as usize].map(f64::from);
        [0, 1, 2]
            .map(|k| place.position[k] + axes[0][k] * v[0] + axes[1][k] * v[1] + axes[2][k] * v[2])
    })
}

fn bounds([a, b, c]: &[Point; 3]) -> [Point; 2] {
    [
        [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k])),
        [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k])),
    ]
}

/// Case du centre d'un triangle dont la boîte tient dans une case ; rien pour un plus grand.
fn small_cell(corners: &[Point; 3]) -> Option<Cell> {
    let [low, high] = bounds(corners);
    (0..3)
        .all(|k| high[k] - low[k] < CELL_M)
        .then(|| [0, 1, 2].map(|k| ((low[k] + high[k]) / (2.0 * CELL_M)).floor() as i32))
}

/// Rang de l'instance, puis du triangle dans son maillage ; ou [`CAPSULE`], puis son rang.
type Large = (u32, u32);
const CAPSULE: u32 = u32::MAX;

/// Un câble coûte autant que quatre grands triangles. Mesuré : 32 câbles superposés coûtent
/// 0,46 ms par pas au pire, 128 en coûtent 1,7.
fn weight(list: &[Large]) -> usize {
    list.len() + 3 * list.iter().filter(|t| t.0 == CAPSULE).count()
}

/// Découpe l'espace en huit, encore et encore, là où il reste trop de grands triangles ou de
/// câbles.
struct LargeTriangles<'a> {
    scene: &'a Scene,
    axes: Vec<[Point; 3]>,
    checks: usize,
    limit: usize,
}

impl<'a> LargeTriangles<'a> {
    fn new(scene: &'a Scene) -> Self {
        Self {
            scene,
            axes: scene.instances.iter().map(axes).collect(),
            checks: 0,
            limit: MAX_LARGE_IN_CELL,
        }
    }

    fn corners(&self, (i, t): Large) -> [Point; 3] {
        let place = &self.scene.instances[i as usize];
        let mesh = &self.scene.meshes[place.mesh as usize];
        corners(mesh, place, &self.axes[i as usize], t as usize)
    }

    fn bounds(&self, t: Large) -> [Point; 2] {
        if t.0 != CAPSULE {
            return bounds(&self.corners(t));
        }
        let c = &self.scene.capsules[t.1 as usize];
        let [low, high] = bounds(&[c.ends[0], c.ends[1], c.ends[1]]);
        [low.map(|x| x - c.radius), high.map(|x| x + c.radius)]
    }

    fn object(&self, (i, t): Large) -> u64 {
        match i {
            CAPSULE => self.scene.capsules[t as usize].object_id,
            i => self.scene.instances[i as usize].object_id,
        }
    }

    fn check(mut self, list: Vec<Large>) -> Result<(), DscolError> {
        if weight(&list) <= MAX_LARGE_IN_CELL {
            return Ok(());
        }
        let (list, spread) = self.crowded(list);
        self.limit = MAX_LARGE_IN_CELL - spread;
        let far = list.iter().fold(CELL_M, |far, &t| {
            let [low, high] = self.bounds(t);
            low.iter().chain(&high).fold(far, |far, x| far.max(x.abs()))
        });
        // Cube centré sur l'origine : ses moitiés successives tombent sur les cases de 25 cm.
        let mut half = CELL_M;
        while half < far {
            half *= 2.0;
        }
        self.split([0.0; 3], half, list)
    }

    /// Écarte les tailles de triangle bien réparties, et rend le plus qu'elles puissent mettre
    /// ensemble dans une case. Un triangle de taille `s` qui touche une case a son centre dans
    /// l'une des 8 cases de côté `s` les plus proches.
    fn crowded(&self, list: Vec<Large>) -> (Vec<Large>, usize) {
        let mut counts: [Counts; 32] = Default::default();
        let classes: Vec<_> = list
            .iter()
            .map(|&t| {
                let [low, high] = self.bounds(t);
                let class = class(&[low, high]);
                let side = 2.0 * CELL_M * f64::from(1u32 << class);
                let cell = [0, 1, 2].map(|k| ((low[k] + high[k]) / side).floor() as i32);
                *counts[class].entry(cell).or_insert(0) += weight(&[t]) as u32;
                class as u8
            })
            .collect();
        let most = |c: &Counts| 8 * c.values().max().copied().unwrap_or(0) as usize;
        let mut order: Vec<_> = counts.iter().map(most).zip(0u8..).collect();
        order.sort_unstable();
        let (mut spread, mut dropped) = (0, [false; 32]);
        for (most, class) in order {
            if spread + most > MAX_LARGE_IN_CELL / 2 {
                break;
            }
            spread += most;
            dropped[class as usize] = true;
        }
        let kept = list.into_iter().zip(classes);
        let kept = kept.filter(|(_, class)| !dropped[*class as usize]);
        (kept.map(|(t, _)| t).collect(), spread)
    }

    /// `list` : ce qui touche le cube de centre `center` et de demi-côté `half`.
    fn split(&mut self, center: Point, half: f64, list: Vec<Large>) -> Result<(), DscolError> {
        if weight(&list) <= self.limit {
            return Ok(());
        }
        self.checks += list.len() / SORTED_PER_CHECK;
        if self.checks > MAX_CHECKS {
            return Err(DscolError::TooLong);
        }
        if 2.0 * half <= CELL_M {
            let objects: BTreeSet<_> = list.iter().map(|t| self.object(*t)).collect();
            return Err(DscolError::TooDense {
                objects: objects.into_iter().collect(),
                count: list.len(),
            });
        }
        let quarter = half / 2.0;
        let middle = |child: usize| {
            [0, 1, 2].map(|k| {
                center[k]
                    + if child >> k & 1 == 1 {
                        quarter
                    } else {
                        -quarter
                    }
            })
        };
        let mut children: [Vec<Large>; 8] = Default::default();
        let mut checks = 0;
        for t in list {
            let [low, high] = self.bounds(t);
            let sides = [0, 1, 2].map(|k| [low[k] <= center[k], high[k] >= center[k]]);
            let touched = |child: usize| (0..3).all(|k| sides[k][child >> k & 1]);
            let alone = sides.iter().all(|s| s[0] != s[1]);
            let crosses = |center: Point| {
                if t.0 == CAPSULE {
                    let c = &self.scene.capsules[t.1 as usize];
                    let ends = [c.ends[0], c.ends[1], c.ends[1]];
                    return overlaps(&ends, center, quarter + c.radius);
                }
                overlaps(&self.corners(t), center, quarter)
            };
            for (child, list) in children.iter_mut().enumerate() {
                if !touched(child) {
                    continue;
                }
                checks += usize::from(!alone);
                if alone || crosses(middle(child)) {
                    list.push(t);
                }
            }
        }
        self.checks += checks;
        for (child, list) in children.into_iter().enumerate() {
            self.split(middle(child), quarter, list)?;
        }
        Ok(())
    }
}

/// Le triangle touche-t-il le cube ? Axes séparateurs d'Akenine-Möller.
fn overlaps(corners: &[Point; 3], center: Point, half: f64) -> bool {
    let v = corners.map(|p| [0, 1, 2].map(|k| p[k] - center[k]));
    let apart = |axis: Point| {
        let on = v.map(|p| p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2]);
        let reach = half * (axis[0].abs() + axis[1].abs() + axis[2].abs());
        on.iter().all(|x| *x > reach) || on.iter().all(|x| *x < -reach)
    };
    let edge = |a: usize, b: usize| [0, 1, 2].map(|k| v[b][k] - v[a][k]);
    let edges = [edge(0, 1), edge(1, 2), edge(2, 0)];
    let [a, b, _] = edges;
    let normal = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let boxes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if boxes.into_iter().chain([normal]).any(apart) {
        return false;
    }
    !edges.iter().any(|e| {
        apart([0.0, -e[2], e[1]]) || apart([e[2], 0.0, -e[0]]) || apart([-e[1], e[0], 0.0])
    })
}

/// Taille d'un grand triangle : 1 jusqu'à deux cases, 2 jusqu'à quatre, et ainsi de suite.
fn class([low, high]: &[Point; 2]) -> usize {
    let size = (0..3).fold(0.0, |s: f64, k| s.max(high[k] - low[k]));
    let mut class = 1;
    while CELL_M * f64::from(1u32 << class) <= size && class < 31 {
        class += 1;
    }
    class
}

/// Images des axes locaux, échelle comprise.
fn axes(place: &Instance) -> [Point; 3] {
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
