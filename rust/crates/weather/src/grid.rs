//! Décor découpé en cases : ce que chaque mur ferme entre deux cases voisines, et les bâtiments.
use crate::forest::Trunk;
use dscol::Scene;
use glam::{DMat3, DQuat, DVec2, DVec3, dvec2, dvec3};
use std::collections::HashMap;
use std::ops::Range;

/// Rayons par face de case, dans chaque sens.
const RAYS: usize = 3;
/// Dans la table des matières des cartes. Bois : les troncs freinent autrement qu'un mur.
const WOOD: u32 = 16;
/// Suite d'un tronc : même effet que lui.
const TREES: Range<u32> = 21..27;
/// Un filet laisse passer la pluie, et le vent sans le freiner [supposé].
const NET: u32 = 20;
/// Plus bas, un objet ne fait pas de sillage utile à un drone [supposé].
const LOWEST_BUILDING_M: f64 = 2.0;
/// Une face plus fermée que cela appartient à un bâtiment [supposé].
const MOSTLY: u8 = 5;
/// Faces d'un mur plat, vues par les neuf rayons d'une case : au même endroit à cela près.
const FLAT_M: f64 = 0.02;

pub(crate) type Triangle = [DVec3; 3];

/// Entre le centre d'une case et celui de la suivante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wall {
    /// Rayons arrêtés, sur 9.
    pub shut: u8,
    /// Place du mur sur le chemin, de 0 à 255.
    pub place: u8,
    /// Un seul mur plat coupe les neuf rayons : il va jusqu'au bord de la case, au moins, et sa
    /// place est dans son épaisseur.
    pub full: bool,
    /// Première et dernière surface, de 0 à 255. Aucune surface : la première est après la dernière.
    pub ends: [u8; 2],
}

impl Default for Wall {
    fn default() -> Self {
        Self {
            shut: 0,
            place: 0,
            full: false,
            ends: [255, 0],
        }
    }
}

impl Wall {
    pub fn open(self) -> f64 {
        1.0 - f64::from(self.shut) / (RAYS * RAYS) as f64
    }
}

pub(crate) struct Grid {
    pub low: DVec3,
    pub cell: f64,
    pub size: [usize; 3],
    /// Vers la case suivante selon x, y et z.
    pub walls: Vec<[Wall; 3]>,
    /// Sous terre, ou sans aucun passage vers le dehors.
    pub still: Vec<bool>,
    /// Centre dans l'épaisseur d'un mur, d'un bloc ou du sol : aucun drone n'y vole.
    pub solid: Vec<bool>,
    /// Altitude du sol de chaque colonne.
    pub ground: Vec<f64>,
}

/// Bâtiment dans les axes du vent : le long, puis en travers.
#[derive(Clone, Debug)]
pub(crate) struct Building {
    pub low: DVec2,
    pub high: DVec2,
    pub base: f64,
    pub height: f64,
    /// Premier et dernier mur le long du vent, par bandes de [`Building::row`] mètres en travers.
    pub ends: Vec<[f64; 2]>,
    pub row: f64,
    /// Part de la façade qui arrête le vent. Ouvertures : [supposé], non comparé à des mesures.
    pub shut: f64,
}

/// Triangles du décor dans le monde : les murs et le sol, puis les arbres debout. Sans les filets.
pub(crate) fn triangles(scene: &Scene, wind: DVec2) -> (Vec<Triangle>, Vec<Trunk>) {
    let mut all = Vec::new();
    // Un arbre est en un ou deux objets, au même endroit vu du ciel : son tronc et sa suite.
    let (mut trunks, mut tops) = (Vec::new(), Vec::new());
    let (mut trunk, mut top) = (Vec::new(), Vec::new());
    for i in &scene.instances {
        let mesh = &scene.meshes[i.mesh as usize];
        let [w, x, y, z] = i.rotation_wxyz;
        let turn = DMat3::from_quat(DQuat::from_xyzw(x, y, z, w).normalize());
        let place = |v: u32| {
            let local = DVec3::from_array(mesh.vertices[v as usize].map(f64::from));
            DVec3::from_array(i.position) + turn * (local * i.scale)
        };
        for (t, rank) in mesh.triangles.iter().zip(&mesh.triangle_materials) {
            let part = match scene.materials.get(*rank as usize).map(|m| m.id) {
                Some(NET) => continue,
                Some(WOOD) => &mut trunk,
                Some(id) if TREES.contains(&id) => &mut top,
                _ => &mut all,
            };
            part.push(t.map(place));
        }
        let foot = [i.position[0], i.position[1]].map(f64::to_bits);
        for (wood, found) in [(&mut trunk, &mut trunks), (&mut top, &mut tops)] {
            found.extend(Trunk::new(wood, wind).map(|t| (foot, t)));
            wood.clear();
        }
    }
    if tops.is_empty() {
        return (all, trunks.into_iter().map(|(_, t)| t).collect());
    }
    let mut tops: HashMap<_, _> = tops.into_iter().collect();
    let mut trees = Vec::new();
    for (foot, mut trunk) in trunks {
        if let Some(top) = tops.remove(&foot) {
            trunk.go_on(&top);
        }
        trees.push(trunk);
    }
    (all, trees)
}

/// Boîte autour des triangles.
pub(crate) fn bounds(all: &[Triangle]) -> Option<(DVec3, DVec3)> {
    let first = all.first()?[0];
    let corners = all.iter().flatten();
    Some(corners.fold((first, first), |(low, high), c| (low.min(*c), high.max(*c))))
}

/// Même point, le long du vent, en travers, puis en hauteur.
pub(crate) fn facing(p: DVec3, wind: DVec2) -> DVec3 {
    let flat = p.truncate();
    dvec3(flat.dot(wind), flat.dot(wind.perp()), p.z)
}

/// Appelle `hit(i, j, profondeur)` pour chaque point `start + step·(i, j)` que le triangle couvre,
/// vu selon l'axe donné. Les bords comptent : deux triangles voisins ne laissent aucun trou.
pub(crate) fn scan(
    t: &Triangle,
    axis: usize,
    start: DVec2,
    step: f64,
    mut hit: impl FnMut(usize, usize, f64),
) {
    let flat = t.map(|c| {
        let c = c.to_array();
        dvec2(c[(axis + 1) % 3], c[(axis + 2) % 3])
    });
    let depth = t.map(|c| c.to_array()[axis]);
    let [a, b, c] = flat;
    let area = (b - a).perp_dot(c - a);
    if area.abs() < 1e-12 {
        return; // vu par la tranche
    }
    let from = ((a.min(b).min(c) - start) / step).ceil().max(DVec2::ZERO);
    let to = ((a.max(b).max(c) - start) / step).floor();
    if to.x < from.x || to.y < from.y {
        return;
    }
    for j in from.y as usize..=to.y as usize {
        for i in from.x as usize..=to.x as usize {
            let q = start + step * dvec2(i as f64, j as f64);
            let u = (b - q).perp_dot(c - q) / area;
            let v = (c - q).perp_dot(a - q) / area;
            let w = 1.0 - u - v;
            if u.min(v).min(w) >= -1e-9 {
                hit(i, j, u * depth[0] + v * depth[1] + w * depth[2]);
            }
        }
    }
}

/// Points trois fois plus serrés que les cases : ce qui coupe le passage d'un point au suivant.
struct Fine {
    size: [usize; 3],
    /// Par case et par axe, un bit pour chacun de ses 27 points.
    cut: Vec<[u32; 3]>,
}

impl Fine {
    fn bit(&self, point: [usize; 3]) -> (usize, u32) {
        let [i, j, k] = point.map(|n| n / RAYS);
        let [a, b, c] = point.map(|n| n % RAYS);
        let cell = i + self.size[0] * (j + self.size[1] * k);
        (cell, 1 << (a + RAYS * (b + RAYS * c)))
    }

    fn shut(&mut self, point: [usize; 3], axis: usize) {
        let (cell, bit) = self.bit(point);
        self.cut[cell][axis] |= bit;
    }

    /// Avance d'un point s'il n'y a pas de mur. `way` : -1, 0 ou 1.
    fn go(&self, mut point: [usize; 3], axis: usize, way: isize) -> Option<[usize; 3]> {
        if way < 0 {
            point[axis] -= 1;
        }
        let (cell, bit) = self.bit(point);
        if way != 0 && self.cut[cell][axis] & bit != 0 {
            return None;
        }
        if way > 0 {
            point[axis] += 1;
        }
        Some(point)
    }

    /// Une surface coupe chacun des neuf rayons, d'un centre à la hauteur du suivant.
    fn crossed(&self, at: [usize; 3], axis: usize) -> bool {
        let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
        (0..RAYS * RAYS).all(|n| {
            let mut start = at.map(|n| RAYS * n);
            start[axis] += RAYS / 2;
            start[one] += n % RAYS;
            start[two] += n / RAYS;
            let end = (0..RAYS).try_fold(start, |p, _| self.go(p, axis, 1));
            end.is_none()
        })
    }

    /// Rayons arrêtés entre le centre d'une case et la suivante. Un rayon ne compte comme libre que
    /// s'il est relié aux deux centres : sinon, une case à cheval sur l'angle d'une pièce fermée
    /// ferait entrer le vent du dehors.
    fn stopped(&self, at: [usize; 3], axis: usize) -> u8 {
        let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
        let center = at.map(|n| RAYS * n + RAYS / 2);
        let aside = |from, u, v| {
            let first = self.go(from, one, u).and_then(|p| self.go(p, two, v));
            first.or_else(|| self.go(from, two, v).and_then(|p| self.go(p, one, u)))
        };
        let mut next = center;
        next[axis] += RAYS;
        let mut stopped = 0;
        for u in -1..=1 {
            for v in -1..=1 {
                let start = aside(center, u, v);
                let end = start.and_then(|p| (0..RAYS).try_fold(p, |p, _| self.go(p, axis, 1)));
                let free = end.is_some() && aside(next, u, v).is_some();
                stopped += u8::from(!free);
            }
        }
        stopped
    }
}

impl Grid {
    /// `low` : coin de la grille. `ground_z` : sol là où le décor n'en a pas.
    pub fn new(all: &[Triangle], low: DVec3, cell: f64, size: [usize; 3], ground_z: f64) -> Self {
        let count = size[0] * size[1] * size[2];
        let mut grid = Self {
            low,
            cell,
            size,
            walls: vec![[Wall::default(); 3]; count],
            still: vec![false; count],
            solid: vec![false; count],
            ground: vec![f64::INFINITY; size[0] * size[1]],
        };
        let mut fine = Fine {
            size,
            cut: vec![[0; 3]; count],
        };
        // Somme des places et nombre de surfaces, entre deux centres.
        let mut places = vec![[(0f32, 0u32); 3]; count];
        // Première et dernière place des faces par où l'on entre dans un mur, puis de celles par où
        // l'on en sort.
        let mut faces = vec![[[[1f32, 0f32]; 2]; 3]; count];
        // Surfaces sur la verticale du centre : altitude, et si elles regardent vers le haut.
        let mut stacks = vec![Vec::new(); size[0] * size[1]];
        let step = cell / RAYS as f64;
        for t in all {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]).to_array();
            for axis in 0..3 {
                let leaving = normal[axis] > 0.0;
                let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
                let corner = low.to_array();
                let start = dvec2(corner[one], corner[two]) + 0.5 * step;
                scan(t, axis, start, step, |i, j, depth| {
                    let mut at = [0; 3];
                    (at[one], at[two]) = (i / RAYS, j / RAYS);
                    if at[one] >= size[one] || at[two] >= size[two] {
                        return;
                    }
                    if axis == 2 {
                        let ground = &mut grid.ground[at[0] + size[0] * at[1]];
                        *ground = ground.min(depth);
                        if i % RAYS == RAYS / 2 && j % RAYS == RAYS / 2 {
                            stacks[at[0] + size[0] * at[1]].push((depth, leaving));
                        }
                    }
                    let short = (depth - corner[axis]) / step - 0.5;
                    if short >= 0.0 && short < (RAYS * size[axis] - 1) as f64 {
                        let mut point = [0; 3];
                        (point[axis], point[one], point[two]) = (short as usize, i, j);
                        fine.shut(point, axis);
                    }
                    let along = (depth - corner[axis]) / cell - 0.5;
                    if along >= 0.0 && along < (size[axis] - 1) as f64 {
                        at[axis] = along as usize;
                        let n = at[0] + size[0] * (at[1] + size[1] * at[2]);
                        let place = &mut places[n][axis];
                        let here = along.fract() as f32;
                        *place = (place.0 + here, place.1 + 1);
                        let face = &mut faces[n][axis][usize::from(leaving)];
                        *face = [face[0].min(here), face[1].max(here)];
                    }
                });
            }
        }
        let strides = grid.strides();
        for (n, at) in grid.cells().enumerate() {
            for axis in 0..3 {
                if at[axis] + 1 == size[axis] {
                    continue;
                }
                let empty = |n: usize| fine.cut[n] == [0; 3];
                if empty(n) && empty(n + strides[axis]) {
                    continue;
                }
                let (sum, surfaces) = places[n][axis];
                let [enter, leave] = faces[n][axis];
                let flat = [enter, leave].map(|f| f64::from(f[1] - f[0]) * cell <= FLAT_M);
                let place = if surfaces == 0 {
                    0.5
                } else {
                    sum / surfaces as f32
                };
                // Arrondies vers l'intérieur du mur : le vent n'y change jamais dans l'air.
                let last = (255.0 * enter[1].max(leave[1])) as u8;
                let first = (255.0 * enter[0].min(leave[0])).ceil() as u8;
                let first = if surfaces == 0 { 255 } else { first.min(last) };
                grid.walls[n][axis] = Wall {
                    full: flat == [true; 2] && enter[0] <= leave[1] && fine.crossed(at, axis),
                    shut: fine.stopped(at, axis),
                    place: (255.0 * place) as u8,
                    ends: [first, last],
                };
            }
        }
        for g in &mut grid.ground {
            if g.is_infinite() {
                *g = ground_z;
            }
        }
        for stack in &mut stacks {
            // Deux triangles se partagent une arête : une seule surface.
            stack.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            stack.dedup_by(|a, b| a.1 == b.1 && (a.0 - b.0).abs() < 1e-6);
        }
        for (n, at) in grid.cells().enumerate() {
            let z = grid.center(at).z;
            let above = stacks[at[0] + size[0] * at[1]].iter().filter(|s| s.0 > z);
            // Dans un solide, on sort par une surface de plus qu'on n'y entre.
            let inside = above.map(|s| if s.1 { 1 } else { -1 }).sum::<i32>() > 0;
            grid.solid[n] = inside || grid.height(at) <= 0.0;
        }
        grid.settle();
        grid
    }

    pub fn index(&self, [i, j, k]: [usize; 3]) -> usize {
        i + self.size[0] * (j + self.size[1] * k)
    }

    /// Écart de rang entre une case et la suivante, selon chaque axe.
    pub fn strides(&self) -> [usize; 3] {
        [1, self.size[0], self.size[0] * self.size[1]]
    }

    pub fn center(&self, at: [usize; 3]) -> DVec3 {
        self.low + self.cell * (DVec3::from_array(at.map(|n| n as f64)) + 0.5)
    }

    /// Hauteur du centre de la case au-dessus de son sol.
    pub fn height(&self, at: [usize; 3]) -> f64 {
        self.center(at).z - self.ground[at[0] + self.size[0] * at[1]]
    }

    /// Toutes les cases, dans l'ordre de leur rang.
    pub fn cells(&self) -> impl Iterator<Item = [usize; 3]> + use<> {
        let [x, y, z] = self.size;
        (0..z).flat_map(move |k| (0..y).flat_map(move |j| (0..x).map(move |i| [i, j, k])))
    }

    /// Case au bord de la grille : l'air y entre et en sort librement.
    pub fn is_rim(&self, at: [usize; 3]) -> bool {
        (0..3).any(|a| at[a] == 0 || at[a] + 1 == self.size[a])
    }

    /// Part ouverte entre une case et la suivante ; `at` n'est pas la dernière selon cet axe.
    pub fn open(&self, n: usize, axis: usize) -> f64 {
        if self.still[n] || self.still[n + self.strides()[axis]] {
            return 0.0;
        }
        self.walls[n][axis].open()
    }

    /// Trouve les cases sans air qui bouge : on part du bord et on passe par les ouvertures.
    fn settle(&mut self) {
        let cells: Vec<_> = self.cells().collect();
        let mut reached = vec![false; cells.len()];
        let mut todo = Vec::new();
        for (n, at) in cells.iter().enumerate() {
            if self.is_rim(*at) && self.height(*at) > 0.0 {
                reached[n] = true;
                todo.push(n);
            }
        }
        let strides = self.strides();
        while let Some(n) = todo.pop() {
            let at = cells[n];
            for axis in 0..3 {
                let next = (at[axis] + 1 < self.size[axis]).then(|| (n + strides[axis], n));
                let back = (at[axis] > 0).then(|| (n - strides[axis], n - strides[axis]));
                for (other, wall) in next.into_iter().chain(back) {
                    let free = self.walls[wall][axis].open() > 0.0 && !reached[other];
                    if free && self.height(cells[other]) > 0.0 {
                        reached[other] = true;
                        todo.push(other);
                    }
                }
            }
        }
        self.still = reached.iter().map(|r| !r).collect();
    }

    /// Si cette case est la dernière sous terre avant l'air libre : la case au-dessus.
    pub fn lid(&self, n: usize) -> Option<usize> {
        let layer = self.strides()[2];
        let above = n + layer;
        let buried = self.center([0, 0, n / layer]).z <= self.ground[n % layer];
        (buried && self.still[n] && self.still.get(above) == Some(&false)).then_some(above)
    }

    /// Pièces sans ouverture, et les murs autour : aucun vent n'y entre.
    pub fn closed(&self) -> Vec<bool> {
        let mut closed = vec![false; self.still.len()];
        for (n, at) in self.cells().enumerate() {
            if !self.still[n] || self.solid[n] {
                continue;
            }
            let near = |a: usize| at[a].saturating_sub(1)..(at[a] + 2).min(self.size[a]);
            for k in near(2) {
                for (i, j) in near(1).flat_map(|j| near(0).map(move |i| (i, j))) {
                    let other = self.index([i, j, k]);
                    closed[other] = self.still[other] && self.lid(other).is_none();
                }
            }
        }
        closed
    }

    /// Bâtiment de chaque colonne : colonnes à murs qui se touchent, même par un coin.
    fn blocks(&self) -> (Vec<Option<usize>>, usize) {
        let [x, y, _] = self.size;
        let mut walled = vec![false; x * y];
        for (n, [i, j, k]) in self.cells().enumerate() {
            for (axis, column) in [(0, [i + 1, j]), (1, [i, j + 1])] {
                let wall = self.walls[n][axis];
                if wall.shut >= MOSTLY && self.height([i, j, k]) > 0.0 {
                    let [i, j] = if wall.place < 128 { [i, j] } else { column };
                    walled[i + x * j] = true;
                }
            }
        }
        let (mut block, mut count) = (vec![None; x * y], 0);
        for first in 0..x * y {
            if !walled[first] || block[first].is_some() {
                continue;
            }
            block[first] = Some(count);
            let mut todo = vec![first];
            while let Some(n) = todo.pop() {
                let (i, j) = (n % x, n / x);
                for j in j.saturating_sub(1)..(j + 2).min(y) {
                    for i in i.saturating_sub(1)..(i + 2).min(x) {
                        let other = i + x * j;
                        if walled[other] && block[other].is_none() {
                            block[other] = Some(count);
                            todo.push(other);
                        }
                    }
                }
            }
            count += 1;
        }
        (block, count)
    }

    /// Bâtiments de plus de 2 m, mesurés sur leurs murs, dans les axes du vent.
    pub fn buildings(&self, all: &[Triangle], wind: DVec2) -> Vec<Building> {
        let (block, count) = self.blocks();
        // Un mur posé juste entre deux colonnes appartient à l'une ou à l'autre : voisines comprises.
        let around = [
            (0, 0),
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (-1, 1),
            (1, -1),
            (1, 1),
        ];
        let [wide, deep] = [self.size[0] as i64, self.size[1] as i64];
        let column = |p: DVec3| {
            let at = ((p - self.low) / self.cell).floor();
            around.into_iter().find_map(|(x, y)| {
                let (i, j) = (at.x as i64 + x, at.y as i64 + y);
                let inside = (0..wide).contains(&i) && (0..deep).contains(&j);
                inside.then(|| block[(i + wide * j) as usize]).flatten()
            })
        };
        let mut walls = vec![Vec::new(); count];
        for t in all {
            let [a, b, c] = *t;
            let normal = (b - a).cross(c - a).normalize_or_zero();
            if normal.z.abs() > 0.7 {
                continue; // sol, dalle ou toit
            }
            let middle = (a + b + c) / 3.0;
            if let Some(n) = [middle, a, b, c].into_iter().find_map(column) {
                walls[n].push(t.map(|p| facing(p, wind)));
            }
        }
        let mut found = Vec::new();
        for walls in &walls {
            let Some((low, high)) = bounds(walls) else {
                continue;
            };
            let height = high.z - low.z;
            if height < LOWEST_BUILDING_M {
                continue;
            }
            // Façade vue par le vent, point par point.
            let step = self.cell / RAYS as f64;
            let count = |length: f64| ((length / step).ceil() as usize).max(1);
            let (wide, tall) = (count(high.y - low.y), count(height));
            let mut stopped = vec![false; wide * tall];
            for t in walls {
                scan(t, 0, dvec2(low.y, low.z) + 0.5 * step, step, |i, j, _| {
                    if i < wide && j < tall {
                        stopped[i + wide * j] = true;
                    }
                });
            }
            // Un dernier point peut tomber juste après le bord.
            let within = |n: usize, length: f64| (n as f64 + 0.5) * step <= length;
            let faced = (0..tall).flat_map(|j| (0..wide).map(move |i| (i, j)));
            let faced = faced.filter(|(i, j)| within(*i, high.y - low.y) && within(*j, height));
            let total = faced.count().max(1);
            // De biais, les murs ne remplissent pas le rectangle dans l'axe du vent.
            let mut ends = vec![[f64::INFINITY, f64::NEG_INFINITY]; wide];
            for t in walls {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
                    for (n, ends) in ends.iter_mut().enumerate() {
                        let y = low.y + (n as f64 + 0.5) * step;
                        if (a.y..b.y).contains(&y) {
                            let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                            *ends = [ends[0].min(x), ends[1].max(x)];
                        }
                    }
                }
            }
            found.push(Building {
                low: low.truncate(),
                high: high.truncate(),
                base: low.z,
                height,
                ends,
                row: step,
                shut: stopped.iter().filter(|s| **s).count() as f64 / total as f64,
            });
        }
        found
    }
}
