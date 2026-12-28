//! Où passer dans un décor : points libres, liaisons libres, plus court chemin. Tout est trouvé au
//! lancement ; un chemin se cherche ensuite en quelques millisecondes, hors de la boucle de vol.
use drone_core::World;
use drone_rules::DuelMode;
use glam::DVec3;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Écart entre deux points, et place libre autour d'un drone en route [supposé].
const STEP_M: f64 = 2.0;
pub const ROOM_M: f64 = 0.8;
/// Une boule est contrôlée tous les tant de mètres : le trait entier est donc libre, à 3 cm près.
const CHECK_M: f64 = 0.4;
/// Garde contre un décor sans bord.
const MOST_POINTS: usize = 60_000;

/// Rien à moins de `room` du trait entre ces deux points.
pub fn free(world: &World, a: DVec3, b: DVec3, room: f64) -> bool {
    let count = (a.distance(b) / CHECK_M).ceil().max(1.0) as u32;
    (0..=count).all(|k| world.is_clear(a.lerp(b, f64::from(k) / f64::from(count)), room))
}

/// Où un duel peut se jouer : autour des départs et des stands [supposé].
pub fn area(mode: &DuelMode) -> [DVec3; 2] {
    let starts = mode.starts.iter().map(|s| s.ground);
    let all: Vec<_> = starts.chain(mode.stands.map(|s| s.center_m.into())).collect();
    let low = all.iter().copied().fold(all[0], DVec3::min);
    let high = all.iter().copied().fold(all[0], DVec3::max);
    let around = DVec3::new(12.0, 12.0, 0.0);
    [low - around, high + around + DVec3::Z * 8.0]
}

pub struct Routes {
    pub points: Vec<DVec3>,
    links: Vec<Vec<u32>>,
}

impl Routes {
    /// Tous les points qu'un drone peut atteindre depuis `from`, dans la boîte `area`. Le dessous du
    /// sol n'en fait pas partie : aucune liaison n'y mène.
    pub fn new(world: &World, area: [DVec3; 2], from: DVec3) -> Self {
        let mut routes = Self {
            points: vec![],
            links: vec![],
        };
        if !world.is_clear(from, ROOM_M) {
            return routes;
        }
        let mut ranks = HashMap::from([([0i32; 3], 0u32)]);
        let mut cells = vec![[0i32; 3]];
        routes.points.push(from);
        let mut next = 0;
        while next < cells.len() {
            let (cell, at) = (cells[next], routes.points[next]);
            next += 1;
            let mut links = vec![];
            for k in 0..27 {
                let way = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
                // À plat dans huit sens, ou tout droit vers le haut et le bas.
                if way == [0; 3] || way[2] != 0 && way[..2] != [0; 2] {
                    continue;
                }
                let there: [i32; 3] = std::array::from_fn(|i| cell[i] + way[i]);
                let to = from + STEP_M * DVec3::from(there.map(f64::from));
                let inside = to.cmpge(area[0]).all() && to.cmple(area[1]).all();
                if !inside || !free(world, at, to, ROOM_M) {
                    continue;
                }
                let rank = *ranks.entry(there).or_insert_with(|| {
                    cells.push(there);
                    routes.points.push(to);
                    cells.len() as u32 - 1
                });
                links.push(rank);
            }
            routes.links.push(links);
            if cells.len() > MOST_POINTS {
                break;
            }
        }
        routes.links.resize(routes.points.len(), vec![]);
        routes
    }

    /// Point le plus proche où l'on peut aller sans rien toucher, sinon le plus proche.
    pub fn nearest(&self, world: &World, from: DVec3) -> Option<usize> {
        let far = |k: &usize| self.points[*k].distance_squared(from);
        let mut near: Vec<_> = (0..self.points.len())
            .filter(|k| far(k) < (2.0 * STEP_M).powi(2))
            .collect();
        near.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let open = |k: &&usize| free(world, from, self.points[**k], ROOM_M);
        // Trop près du décor pour une route large : au moins sans mur entre les deux.
        let clear = |k: &&usize| world.ray(from, self.points[**k]).is_none();
        let best = near.iter().find(open).or(near.iter().find(clear));
        let best = best.or(near.first()).copied();
        best.or_else(|| (0..self.points.len()).min_by(|a, b| far(a).total_cmp(&far(b))))
    }

    /// Plus court chemin de `from` au premier point qui convient, sans les étapes inutiles. Vide :
    /// aucun.
    pub fn path(&self, world: &World, from: DVec3, good: impl Fn(DVec3) -> bool) -> Vec<DVec3> {
        let Some(start) = self.nearest(world, from) else {
            return vec![];
        };
        let mut cost = vec![u32::MAX; self.points.len()];
        let mut before = vec![usize::MAX; self.points.len()];
        cost[start] = 0;
        // En millimètres : des entiers se rangent sans ambiguïté.
        let mut open = BinaryHeap::from([(Reverse(0u32), start)]);
        while let Some((Reverse(so_far), k)) = open.pop() {
            if so_far > cost[k] {
                continue;
            }
            if good(self.points[k]) {
                let steps = std::iter::successors(Some(k), |k| {
                    Some(before[*k]).filter(|b| *b != usize::MAX)
                });
                let mut all: Vec<_> = steps.map(|k| self.points[k]).collect();
                all.reverse();
                return straighten(world, from, &all);
            }
            for link in &self.links[k] {
                let to = *link as usize;
                let more = 1e3 * self.points[k].distance(self.points[to]);
                let total = so_far.saturating_add(more as u32);
                if total < cost[to] {
                    (cost[to], before[to]) = (total, k);
                    open.push((Reverse(total), to));
                }
            }
        }
        vec![]
    }
}

/// Garde les seuls points où il faut tourner.
fn straighten(world: &World, from: DVec3, all: &[DVec3]) -> Vec<DVec3> {
    let (mut kept, mut here, mut k) = (vec![], from, 0);
    while k < all.len() {
        let mut last = k;
        while last + 1 < all.len() && free(world, here, all[last + 1], ROOM_M) {
            last += 1;
        }
        here = all[last];
        kept.push(here);
        k = last + 1;
    }
    kept
}
