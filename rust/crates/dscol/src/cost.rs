//! Coût d'un décor pour la simulation : nombre de triangles, et leur densité.
use crate::{Capsule, DscolError, Instance, Mesh, Scene};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Case à peine plus grande que le drone, alignée sur l'origine du monde.
pub const CELL_M: f64 = 0.25;
const CELL_CM: u32 = 25;
const BLOCK_CM: u32 = 3 * CELL_CM;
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
/// Petits triangles qu'un bloc peut avoir sans jamais dépasser, quels que soient ses grands.
const ROOM: usize = MAX_AROUND - MAX_LARGE_IN_CELL;
/// Cubes où le plus grand nombre de petits triangles est connu : 32 m au plus.
const LEVELS: usize = 7;
/// Part de la limite laissée aux grands triangles bien répartis, écartés du découpage.
const MAX_SPREAD: usize = 32;
/// Au-delà, une étendue ne se découpe plus : rangs de case hors des entiers, ou infini.
const MAX_EXTENT_M: f64 = 1e8;
/// Borne la durée du découpage des grands triangles ; pour les petits, voir [`dense_blocks`], dont
/// le travail est borné par [`MAX_PLACED`]. Compte les intersections calculées, et les triangles
/// simplement triés, qui coûtent [`SORTED_PER_CHECK`] fois moins.
const MAX_CHECKS: usize = 28_000_000;
const SORTED_PER_CHECK: usize = 4;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_PLACED: usize = 10_000_000;
pub const MAX_OBJECTS: usize = 100_000;

type Cell = [i32; 3];
type Counts = HashMap<Cell, u32, BuildHasherDefault<CellHasher>>;
type Cells = HashSet<Cell, BuildHasherDefault<CellHasher>>;
/// Petits triangles rangés par cubes de 2 cases de côté : les voisines se lisent ensemble.
type Tiles = HashMap<Cell, [u32; 8], BuildHasherDefault<CellHasher>>;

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
    let (mut large, mut sizes) = (vec![], Sizes::default());
    for (rank, i) in scene.instances.iter().enumerate() {
        let mesh = &scene.meshes[i.mesh as usize];
        let axes = axes(i);
        for t in 0..mesh.triangles.len() {
            let bounds = bounds(&corners(mesh, i, &axes, t));
            match small_cell(&bounds) {
                Some(cell) => *counts.entry(cell).or_insert(0) += 1,
                None => {
                    sizes.add(&bounds);
                    large.push((rank as u32, t as u32));
                }
            }
        }
    }
    for (k, c) in scene.capsules.iter().enumerate() {
        sizes.add(&capsule_bounds(c));
        large.push((CAPSULE, k as u32));
    }
    // À nombre égal, la première case : le message ne dépend pas de l'ordre de la table.
    let first = |(cell, n): &(Cell, u32)| (*n, std::cmp::Reverse(*cell));
    let worst = |c: &Counts| c.iter().map(|(cell, n)| (*cell, *n)).max_by_key(first);
    if let Some((cell, n)) = worst(&counts)
        && n as usize > MAX_IN_CELL
    {
        return Err(DscolError::TooDense {
            objects: small_objects(scene, |c| c == cell).into_iter().collect(),
            count: n as usize,
            size_cm: CELL_CM,
        });
    }
    let mut dense = Counts::default();
    dense_blocks(&counts, 3, ROOM, |middle, n| {
        dense.insert(middle, n);
    });
    let (cell, most) = worst(&dense).map_or(([0; 3], 0), |(cell, n)| (cell, n as usize));
    if most > MAX_AROUND {
        return Err(DscolError::TooDense {
            objects: small_objects(scene, |c| is_around(c, cell))
                .into_iter()
                .collect(),
            count: most,
            size_cm: BLOCK_CM,
        });
    }
    LargeTriangles::new(scene, &counts, dense, most).check(large, &sizes)
}

/// Donne à `found` chaque bloc de `width` cases de côté (2 ou 3) qui compte plus de `room` : sa
/// case de rang 1, et son total. Rend le nombre de cubes lus. Un tel bloc a une case qui dépasse
/// `room` divisé par son nombre de cases : seuls les alentours de ces cases sont lus, donc un
/// décor dispersé ne coûte rien.
fn dense_blocks(
    counts: &Counts,
    width: usize,
    room: usize,
    mut found: impl FnMut(Cell, u32),
) -> usize {
    let full = |n: u32| width.pow(3) * n as usize > room;
    // Régions de 16 cases de côté qui touchent les alentours d'une telle case.
    let mut wanted = Cells::default();
    for (cell, _) in counts.iter().filter(|(_, n)| full(**n)) {
        wanted.extend((0..8).map(|k| {
            [0, 1, 2].map(|a| cell[a].saturating_add(if k >> a & 1 == 1 { 3 } else { -3 }) >> 4)
        }));
    }
    let mut tiles = Tiles::default();
    if !wanted.is_empty() {
        for (cell, n) in counts {
            if wanted.contains(&cell.map(|c| c >> 4)) {
                let [x, y, z] = cell.map(|c| (c & 1) as usize);
                tiles.entry(cell.map(|c| c >> 1)).or_default()[x + 2 * y + 4 * z] = *n;
            }
        }
    }
    let mut read = 0;
    for (tile, counts) in &tiles {
        if !counts.iter().any(|n| full(*n)) {
            continue;
        }
        // Ce cube et ses voisins : 6 cases de côté.
        read += 27;
        let mut near = [[[0u32; 6]; 6]; 6];
        for d in 0..27 {
            let d = [d % 3, d / 3 % 3, d / 9];
            let place = [0, 1, 2].map(|a| tile[a] + d[a] as i32 - 1);
            for (k, n) in tiles.get(&place).into_iter().flatten().enumerate() {
                near[2 * d[0] + (k & 1)][2 * d[1] + (k >> 1 & 1)][2 * d[2] + (k >> 2)] = *n;
            }
        }
        if near.iter().flatten().flatten().sum::<u32>() as usize <= room {
            continue;
        }
        // Tous ceux qui touchent le cube.
        let side = width + 1;
        for k in 0..side.pow(3) {
            let low = [k, k / side, k / side / side].map(|k| k % side + 3 - width);
            let planes = near[low[0]..low[0] + width].iter();
            let rows = planes.flat_map(|plane| &plane[low[1]..low[1] + width]);
            let n: u32 = rows.flat_map(|row| &row[low[2]..low[2] + width]).sum();
            if n as usize > room {
                let second = [0, 1, 2].map(|a| (2 * tile[a]).saturating_add(low[a] as i32 - 1));
                found(second, n);
            }
        }
    }
    read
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
        let small = |t| small_cell(&bounds(&corners(mesh, i, &axes, t)));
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
fn small_cell([low, high]: &[Point; 2]) -> Option<Cell> {
    (0..3)
        .all(|k| high[k] - low[k] < CELL_M)
        .then(|| [0, 1, 2].map(|k| ((low[k] + high[k]) / (2.0 * CELL_M)).floor() as i32))
}

fn capsule_bounds(c: &Capsule) -> [Point; 2] {
    let [low, high] = bounds(&[c.ends[0], c.ends[1], c.ends[1]]);
    [low.map(|x| x - c.radius), high.map(|x| x + c.radius)]
}

/// Point le plus loin de l'origine, et plus grande taille de chaque classe.
#[derive(Default)]
struct Sizes {
    far: f64,
    largest: [f64; 32],
}

impl Sizes {
    fn add(&mut self, bounds: &[Point; 2]) {
        for x in bounds.iter().flatten() {
            // Un sommet qui n'est plus un nombre vaut une étendue sans fin.
            let x = if x.is_nan() { f64::INFINITY } else { x.abs() };
            self.far = self.far.max(x);
        }
        let size = extent(bounds);
        let largest = &mut self.largest[class(size)];
        *largest = largest.max(size);
    }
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
    counts: &'a Counts,
    /// Petits triangles des blocs denses, puis le plus grand nombre par cube de 2, 4, 8… cases
    /// de côté. Ailleurs : [`ROOM`] au plus.
    small: Vec<Counts>,
    most_small: usize,
    /// Écartés du découpage, et le plus qu'il puisse y en avoir au même endroit.
    apart: Vec<Large>,
    spread: usize,
    checks: usize,
    max_checks: usize,
}

impl<'a> LargeTriangles<'a> {
    fn new(scene: &'a Scene, counts: &'a Counts, small: Counts, most_small: usize) -> Self {
        Self {
            scene,
            counts,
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

    /// Petits triangles du bloc autour d'une case.
    fn small_around(&self, cell: Cell) -> usize {
        let steps = (0..27).map(|k| [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1]);
        let near = steps.map(|d| [0, 1, 2].map(|a| cell[a].saturating_add(d[a])));
        near.filter_map(|cell| self.counts.get(&cell)).sum::<u32>() as usize
    }

    /// Le plus de petits triangles autour d'une case de ce cube, ou 0 s'il n'y en a pas trop.
    fn small_in(&self, center: Point, half: f64) -> usize {
        // Le cube de départ, centré sur l'origine, est à cheval sur huit cubes.
        if center == [0.0; 3] {
            return self.most_small;
        }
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
        capsule_bounds(&self.scene.capsules[t.1 as usize])
    }

    fn object(&self, (i, t): Large) -> u64 {
        match i {
            CAPSULE => self.scene.capsules[t as usize].object_id,
            i => self.scene.instances[i as usize].object_id,
        }
    }

    fn check(mut self, list: Vec<Large>, sizes: &Sizes) -> Result<(), DscolError> {
        if self.fits(&list, self.most_small) {
            return Ok(());
        }
        if sizes.far > MAX_EXTENT_M {
            return Err(DscolError::TooLong);
        }
        let list = self.crowded(list, &sizes.largest);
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
        while half < sizes.far + REACH_M {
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
        let mut read = 0;
        let mut most = |c: &Counts| {
            let alone = c.values().max().copied().unwrap_or(0) as usize;
            // Inutile de réunir les cases si 8 fois la pire passe, ou si une seule dépasse déjà.
            if 8 * alone <= MAX_SPREAD || alone > MAX_LARGE_IN_CELL {
                return 8 * alone;
            }
            let mut most = MAX_SPREAD;
            read += dense_blocks(c, 2, MAX_SPREAD, |_, n| most = most.max(n as usize));
            most
        };
        let mut order: Vec<_> = counts.iter().map(&mut most).zip(0u8..).collect();
        self.checks += read / SORTED_PER_CHECK;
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
        // Les 27 cases du bloc sont lues aussi.
        self.checks += self.apart.len() + list.len() + 27 / SORTED_PER_CHECK;
        let half = CELL_M / 2.0;
        let apart = self.apart.iter().copied();
        list.extend(apart.filter(|t| self.touches(*t, center, half + REACH_M)));
        let cell = center.map(|x| (x / CELL_M).floor() as i32);
        let small = self.small_around(cell);
        let mut objects = BTreeSet::new();
        let (mut count, mut size_cm) = (list.len() + small, BLOCK_CM);
        if weight(&list) + small > MAX_AROUND {
            objects = small_objects(self.scene, |c| is_around(c, cell));
        } else {
            list.retain(|t| self.touches(*t, center, half));
            (count, size_cm) = (list.len(), CELL_CM);
            if weight(&list) <= MAX_LARGE_IN_CELL {
                return Ok(());
            }
        }
        objects.extend(list.iter().map(|t| self.object(*t)));
        Err(DscolError::TooDense {
            objects: objects.into_iter().collect(),
            count,
            size_cm,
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
        let none = Counts::default();
        let run = |max_checks| {
            let mut large = LargeTriangles::new(&scene, &none, Counts::default(), 0);
            large.max_checks = max_checks;
            let mut sizes = Sizes::default();
            sizes.add(&[[0.0, -25.0, 0.0], [0.03, 25.0, 1.0]]);
            large.check((0..300).map(|k| (k, 0)).collect(), &sizes)
        };
        // Accusé à raison, ou arrêté avant d'accuser qui que ce soit.
        assert!(matches!(run(MAX_CHECKS), Err(DscolError::TooDense { .. })));
        assert_eq!(run(100), Err(DscolError::TooLong));
    }

    /// Ce qu'un décor dispersé demande ne grandit pas : ni case lue, ni case créée. Un décor
    /// serré ne garde que les blocs denses, égaux au compte fait case par case.
    #[test]
    fn only_dense_places_are_explored() {
        let fill = |at: &dyn Fn(i32) -> Cell, count: i32, n: u32| -> Counts {
            (0..count).map(|i| (at(i), n)).collect()
        };
        let run = |counts: &Counts, width, room| {
            let mut dense = Counts::default();
            let read = dense_blocks(counts, width, room, |cell, n| {
                dense.insert(cell, n);
            });
            (dense, read)
        };
        let (dense, read) = run(&fill(&|i| [4 * i, 0, 0], 10_000, 8), 3, ROOM);
        assert_eq!((dense.len(), read), (0, 0));
        // Isolées et pleines : lues, rien de créé autour.
        let (dense, read) = run(&fill(&|i| [4 * i, 0, 0], 1_000, 200), 3, ROOM);
        assert_eq!((dense.len(), read), (0, 27_000));

        let block = fill(&|i| [i % 7 - 3, i / 7 % 5 - 2, i / 35 - 1], 105, 10);
        for (width, room, blocks) in [(3, ROOM, 5 * 3), (2, 70, 6 * 4 * 2)] {
            let (dense, _) = run(&block, width, room);
            assert_eq!(dense.len(), blocks);
            for i in 0..11 * 9 * 7 {
                let cell = [i % 11 - 5, i / 11 % 9 - 4, i / 99 - 3];
                let inside =
                    |c: &Cell| (0..3).all(|a| (0..width as i32).contains(&(c[a] - cell[a] + 1)));
                let n: u32 = block
                    .iter()
                    .filter(|(c, _)| inside(c))
                    .map(|(_, n)| n)
                    .sum();
                let n = Some(n).filter(|n| *n as usize > room);
                assert_eq!(dense.get(&cell).copied(), n, "{width} {cell:?}");
            }
        }
    }

    /// Tirage à graine fixe, entre 0 et 1.
    fn draw(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (*state >> 40) as f64 / (1u64 << 24) as f64
    }

    /// Un triangle debout de côté `size`, à partir de `at`.
    fn add(scene: &mut Scene, at: Point, size: f64) {
        let mesh = &mut scene.meshes[0];
        let first = mesh.vertices.len() as u32;
        for [y, z] in [[0.0, 0.0], [size, 0.0], [size, size]] {
            let v = [at[0], at[1] + y, at[2] + z];
            mesh.vertices.push(v.map(|x| x as f32));
        }
        mesh.triangles.push([first, first + 1, first + 2]);
        mesh.triangle_materials.push(0);
    }

    /// Un seul maillage, encore vide, posé à l'origine.
    fn empty() -> Scene {
        let instance = Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        };
        Scene {
            meshes: vec![Mesh {
                vertices: vec![],
                triangles: vec![],
                triangle_materials: vec![],
            }],
            instances: vec![instance],
            ..Default::default()
        }
    }

    /// Décor au même endroit des huit octants : l'origine n'a rien de spécial.
    #[test]
    fn every_side_of_the_origin_is_counted() {
        for octant in 0..8 {
            let cell = [0, 1, 2].map(|a| if octant >> a & 1 == 1 { 2 } else { -3 });
            let mut scene = empty();
            for k in 0..400 {
                // 300 petits dans trois cases voisines, 100 grands dans celle du milieu.
                let (dx, size) = if k < 300 { (k % 3 - 1, 0.1) } else { (0, 0.3) };
                let at = |a: usize, d: i32| 0.25 * f64::from(cell[a] + d) + 0.05;
                add(&mut scene, [at(0, dx), at(1, 0), at(2, 0)], size);
            }
            let refused = check(&scene);
            assert!(
                matches!(refused, Err(DscolError::TooDense { count: 400, .. })),
                "{cell:?} : {refused:?}"
            );
        }
    }

    /// La règle, case par case et sans raccourci, autour de `middle`.
    fn plain_verdict(scene: &Scene, middle: Cell) -> bool {
        let (mut small, mut large) = (vec![], vec![]);
        for t in 0..scene.meshes[0].triangles.len() {
            let c = corners(
                &scene.meshes[0],
                &scene.instances[0],
                &axes(&scene.instances[0]),
                t,
            );
            match small_cell(&bounds(&c)) {
                Some(cell) => small.push(cell),
                None => large.push((c, 0.0, 1)),
            }
        }
        let rod = |c: &Capsule| ([c.ends[0], c.ends[1], c.ends[1]], c.radius, 4);
        large.extend(scene.capsules.iter().map(rod));
        (0..9 * 9 * 9).all(|k| {
            let cell = [k % 9, k / 9 % 9, k / 81];
            let cell = [0, 1, 2].map(|a| middle[a] + cell[a] - 4);
            let center = cell.map(|c| CELL_M * (f64::from(c) + 0.5));
            let within = |half: f64| -> usize {
                let hit = large
                    .iter()
                    .filter(|(c, r, _)| overlaps(c, center, half + r));
                hit.map(|(_, _, weight)| weight).sum()
            };
            let half = CELL_M / 2.0;
            small.iter().filter(|c| **c == cell).count() <= MAX_IN_CELL
                && within(half) <= MAX_LARGE_IN_CELL
                && small.iter().filter(|c| is_around(**c, cell)).count() + within(half + REACH_M)
                    <= MAX_AROUND
        })
    }

    /// Des amas tirés près des limites, de part et d'autre des bords de cube et de région.
    #[test]
    fn the_shortcuts_agree_with_the_plain_rule() {
        let (mut state, mut refused) = (7, 0);
        for round in 0..DRAWS {
            let mut one = || draw(&mut state);
            let mut pick = |n: i32| (one() * f64::from(n)) as i32;
            // Autour de l'origine, puis d'un bord de région : 16 cases.
            let middle = [0; 3].map(|_| [-16, 0, 16][pick(3) as usize] + pick(6) - 3);
            let (small, large, cables) = (100 + pick(230), 20 + pick(200), pick(8));
            // Les petits, serrés dans quelques cases ou étalés dans tout le bloc.
            let spread = 1 + pick(3);
            let mut scene = empty();
            for k in 0..small + large + cables {
                let width = if k < small { spread } else { 3 };
                let at = middle.map(|m| {
                    let cell = m - 1 + pick(width);
                    0.25 * (f64::from(cell) + 0.05 + 0.005 * f64::from(pick(100)))
                });
                if k < small + large {
                    add(&mut scene, at, if k < small { 0.1 } else { 0.3 });
                } else {
                    scene.capsules.push(Capsule {
                        ends: [at, [at[0] + 0.3, at[1], at[2]]],
                        radius: 0.01,
                        material: 0,
                        object_id: 2,
                    });
                }
            }
            let accepted = plain_verdict(&scene, middle);
            refused += u32::from(!accepted);
            assert_eq!(
                check(&scene).is_ok(),
                accepted,
                "tirage {round}, {middle:?}"
            );
        }
        // Sinon les tirages ne sont plus près des limites.
        assert!((DRAWS / 5..4 * DRAWS / 5).contains(&refused), "{refused}");
    }
    const DRAWS: u32 = 300;
}
