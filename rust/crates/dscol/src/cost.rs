//! Coût d'un décor pour la simulation : nombre de triangles, et leur densité.
use crate::{DscolError, Instance, Mesh, Scene};
use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::RangeInclusive;

/// Case à peine plus grande que le drone, alignée sur l'origine du monde.
pub const CELL_M: f64 = 0.25;
/// Environ 2 cm de côté par triangle sur une surface simple.
pub const MAX_IN_CELL: usize = 256;
/// Grands triangles qui traversent une même case. Mesuré : 256 coûtent 0,2 ms par pas, 512
/// plus de 1 ms, et les petits s'y ajoutent.
const MAX_LARGE_IN_CELL: usize = 128;
/// Tout ce que le plus grand drone peut toucher à la fois : 3 × 3 × 3 cases, soit 75 cm pour un
/// drone de 35 cm en diagonale. Une pile de trois pneus sous une conduite en compte 322.
/// Supposé : 28 de plus que la plus dense de 1 400 cartes ordinaires, pour n'en refuser aucune.
/// Jamais chronométré au calme. Machine occupée, à cette limite : environ 60 à 80 µs par pas en
/// vol, 160 à 220 au contact ; sans elle, 0,8 et 4,7 ms. Des objets l'un dans l'autre coûtent plus
/// que ce compte ne le dit : 7 portiques confondus, 0,5 ms au contact.
const MAX_AROUND: usize = 350;
/// Demi-côté de ce bloc, en plus de la case du milieu.
const REACH_M: f64 = CELL_M;
/// Cubes où le plus grand nombre de petits triangles est connu : 32 m au plus.
const LEVELS: usize = 7;
/// Part de la limite laissée aux grands triangles bien répartis, écartés du découpage.
const MAX_SPREAD: usize = 32;
/// Au-delà, une étendue ne se découpe plus : rangs de case hors des entiers, ou infini.
const MAX_EXTENT_M: f64 = 1e8;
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
        let around = blocks(&counts, -1..=1);
        let worst = around
            .iter()
            .max_by_key(|(cell, n)| (**n, std::cmp::Reverse(**cell)));
        let (cell, most) = worst.map_or(([0; 3], 0), |(cell, n)| (*cell, *n as usize));
        if most > MAX_AROUND {
            return Err(DscolError::TooDense {
                objects: small_objects(scene, |c| is_around(c, cell))
                    .into_iter()
                    .collect(),
                count: most,
            });
        }
        return LargeTriangles::new(scene, around, most).check(large);
    };
    Err(DscolError::TooDense {
        objects: small_objects(scene, |c| c == cell).into_iter().collect(),
        count: count as usize,
    })
}

/// Total du bloc autour de chaque case : `steps` donne les rangs réunis dans chaque direction.
fn blocks(counts: &Counts, steps: RangeInclusive<i32>) -> Counts {
    // Une direction après l'autre : neuf additions par case au lieu de vingt-sept.
    (0..3).fold(counts.clone(), |all, axis| {
        let mut wider = Counts::with_capacity_and_hasher(2 * all.len(), Default::default());
        for (cell, n) in &all {
            for step in steps.clone() {
                let mut cell = *cell;
                cell[axis] = cell[axis].saturating_add(step);
                *wider.entry(cell).or_insert(0) += n;
            }
        }
        wider
    })
}

fn is_around(cell: Cell, middle: Cell) -> bool {
    (0..3).all(|k| cell[k].abs_diff(middle[k]) <= 1)
}

/// Objets qui ont un petit triangle dans l'une de ces cases.
fn small_objects(scene: &Scene, wanted: impl Fn(Cell) -> bool) -> BTreeSet<u64> {
    let mut objects = BTreeSet::new();
    for i in &scene.instances {
        let mesh = &scene.meshes[i.mesh as usize];
        let axes = axes(i);
        let small = |t| small_cell(&corners(mesh, i, &axes, t));
        if (0..mesh.triangles.len()).any(|t| small(t).is_some_and(&wanted)) {
            objects.insert(i.object_id);
        }
    }
    objects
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
    /// Petits triangles autour de chaque case, puis le plus grand nombre par cube de 2, 4, 8…
    /// cases de côté.
    small: Vec<Counts>,
    most_small: usize,
    /// Écartés du découpage, et le plus qu'il puisse y en avoir au même endroit.
    apart: Vec<Large>,
    spread: usize,
    checks: usize,
    max_checks: usize,
}

impl<'a> LargeTriangles<'a> {
    fn new(scene: &'a Scene, small: Counts, most_small: usize) -> Self {
        Self {
            scene,
            axes: scene.instances.iter().map(axes).collect(),
            small: vec![small],
            most_small,
            apart: vec![],
            spread: 0,
            checks: 0,
            max_checks: MAX_CHECKS,
        }
    }

    /// Assez peu pour que ni une case ni un bloc ne puisse dépasser sa limite.
    fn fits(&self, list: &[Large], small: usize) -> bool {
        let count = weight(list) + self.spread;
        count <= MAX_LARGE_IN_CELL && count + small <= MAX_AROUND
    }

    /// Le plus de petits triangles autour d'une case de ce cube.
    fn small_in(&self, center: Point, half: f64) -> usize {
        let level = (0..=LEVELS).find(|k| half <= CELL_M / 2.0 * f64::from(1u32 << k));
        level.map_or(self.most_small, |k| {
            let cube = center.map(|x| (x / (2.0 * half)).floor() as i32);
            self.small[k].get(&cube).copied().unwrap_or(0) as usize
        })
    }

    fn touches(&self, t: Large, center: Point, half: f64) -> bool {
        if t.0 != CAPSULE {
            return overlaps(&self.corners(t), center, half);
        }
        let c = &self.scene.capsules[t.1 as usize];
        overlaps(&[c.ends[0], c.ends[1], c.ends[1]], center, half + c.radius)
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
        if self.fits(&list, self.most_small) {
            return Ok(());
        }
        // La plus grande taille de chaque classe, en passant.
        let (mut far, mut largest) = (CELL_M, [0.0f64; 32]);
        for &t in &list {
            let bounds = self.bounds(t);
            for x in bounds.iter().flatten() {
                // Un sommet qui n'est plus un nombre vaut une étendue sans fin.
                far = far.max(if x.is_nan() { f64::INFINITY } else { x.abs() });
            }
            let size = extent(&bounds);
            let largest = &mut largest[class(size)];
            *largest = largest.max(size);
        }
        if far > MAX_EXTENT_M {
            return Err(DscolError::TooLong);
        }
        let list = self.crowded(list, &largest);
        while self.small.len() <= LEVELS {
            let mut wider = Counts::default();
            for (cell, n) in &self.small[self.small.len() - 1] {
                let most = wider.entry(cell.map(|c| c >> 1)).or_insert(0);
                *most = (*most).max(*n);
            }
            self.small.push(wider);
        }
        // Cube centré sur l'origine : ses moitiés successives tombent sur les cases de 25 cm.
        let mut half = CELL_M;
        while half < far + REACH_M {
            half *= 2.0;
        }
        self.split([0.0; 3], half, list)
    }

    /// Écarte les tailles de triangle bien réparties, et note le plus qu'elles puissent mettre
    /// ensemble dans un bloc de côté `b`. Un triangle de taille `s` qui touche un bloc a son
    /// centre dans un cube de côté `s + b`, donc dans 8 cases de ce côté au plus.
    fn crowded(&mut self, list: Vec<Large>, largest: &[f64; 32]) -> Vec<Large> {
        let mut counts: [Counts; 32] = Default::default();
        for &t in &list {
            let [low, high] = self.bounds(t);
            let class = class(extent(&[low, high]));
            // Un peu plus : l'arrondi ne doit pas faire manquer un triangle.
            let side = 1.001 * (largest[class] + CELL_M + 2.0 * REACH_M);
            let cell = [0, 1, 2].map(|k| ((low[k] + high[k]) / (2.0 * side)).floor() as i32);
            *counts[class].entry(cell).or_insert(0) += weight(&[t]) as u32;
        }
        let most = |c: &Counts| {
            let alone = c.values().max().copied().unwrap_or(0) as usize;
            // Inutile de réunir les cases si une seule dépasse déjà.
            if alone > MAX_LARGE_IN_CELL {
                return alone;
            }
            blocks(c, 0..=1).values().max().copied().unwrap_or(0) as usize
        };
        let mut order: Vec<_> = counts.iter().map(most).zip(0u8..).collect();
        order.sort_unstable();
        self.spread = order.iter().map(|(most, _)| most).sum();
        if self.fits(&[], self.most_small) {
            return vec![];
        }
        let (mut spread, mut dropped) = (0, [false; 32]);
        for (most, class) in order {
            if spread + most > MAX_SPREAD {
                break;
            }
            spread += most;
            dropped[class as usize] = true;
        }
        self.spread = spread;
        let (apart, kept) = list
            .into_iter()
            .partition(|&t| dropped[class(extent(&self.bounds(t)))]);
        self.apart = apart;
        kept
    }

    /// Une seule case : `list` est ce qui touche son bloc. Ici, le compte est exact.
    fn cell(&mut self, center: Point, mut list: Vec<Large>) -> Result<(), DscolError> {
        self.checks += self.apart.len() + list.len();
        let half = CELL_M / 2.0;
        let apart = self.apart.iter().copied();
        list.extend(apart.filter(|t| self.touches(*t, center, half + REACH_M)));
        let cell = center.map(|x| (x / CELL_M).floor() as i32);
        let small = self.small_in(center, half);
        let mut objects = BTreeSet::new();
        let mut count = list.len() + small;
        if weight(&list) + small > MAX_AROUND {
            objects = small_objects(self.scene, |c| is_around(c, cell));
        } else {
            list.retain(|t| self.touches(*t, center, half));
            count = list.len();
            if weight(&list) <= MAX_LARGE_IN_CELL {
                return Ok(());
            }
        }
        objects.extend(list.iter().map(|t| self.object(*t)));
        Err(DscolError::TooDense {
            objects: objects.into_iter().collect(),
            count,
        })
    }

    /// `list` : ce qui touche le cube de centre `center` et de demi-côté `half`, élargi de
    /// [`REACH_M`].
    fn split(&mut self, center: Point, half: f64, list: Vec<Large>) -> Result<(), DscolError> {
        if self.fits(&list, self.small_in(center, half)) {
            return Ok(());
        }
        self.checks += list.len() / SORTED_PER_CHECK;
        if self.checks > self.max_checks {
            return Err(DscolError::TooLong);
        }
        if 2.0 * half <= CELL_M {
            return self.cell(center, list);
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
            let sides = [0, 1, 2].map(|k| {
                [
                    low[k] <= center[k] + REACH_M,
                    high[k] >= center[k] - REACH_M,
                ]
            });
            let touched = |child: usize| (0..3).all(|k| sides[k][child >> k & 1]);
            let alone = sides.iter().all(|s| s[0] != s[1]);
            for (child, list) in children.iter_mut().enumerate() {
                if !touched(child) {
                    continue;
                }
                checks += usize::from(!alone);
                if alone || self.touches(t, middle(child), quarter + REACH_M) {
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
fn class(size: f64) -> usize {
    let mut class = 1;
    while CELL_M * f64::from(1u32 << class) <= size && class < 31 {
        class += 1;
    }
    class
}

fn extent([low, high]: &[Point; 2]) -> f64 {
    (0..3).fold(0.0, |s: f64, k| s.max(high[k] - low[k]))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Le contrôle s'arrête au nombre d'opérations permis : pas d'horloge, donc le même résultat
    /// sur une machine chargée.
    #[test]
    fn the_check_stops_at_its_limit() {
        let wall = Mesh {
            vertices: vec![[0.0, -25.0, 0.0], [0.0, 25.0, 0.0], [0.0, 25.0, 1.0]],
            triangles: vec![[0, 1, 2]],
            triangle_materials: vec![0],
        };
        let place = |k: u32| Instance {
            mesh: 0,
            object_id: u64::from(k) + 1,
            position: [1e-4 * f64::from(k), 0.0, 0.0],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        };
        let scene = Scene {
            meshes: vec![wall],
            instances: (0..300).map(place).collect(),
            ..Default::default()
        };
        let run = |max_checks| {
            let mut large = LargeTriangles::new(&scene, Counts::default(), 0);
            large.max_checks = max_checks;
            large.check((0..300).map(|k| (k, 0)).collect())
        };
        // Accusé à raison, ou arrêté avant d'accuser qui que ce soit.
        assert!(matches!(run(MAX_CHECKS), Err(DscolError::TooDense { .. })));
        assert_eq!(run(100), Err(DscolError::TooLong));
    }
}
