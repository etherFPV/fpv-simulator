//! Vent autour des obstacles d'une carte, calculé une fois pour une direction, puis lu en vol.
//!
//! **Comparé à un cube plein seulement** : formules publiées bien recopiées, proches d'une
//! soufflerie, et non prédiction validée (docs/etudes/2026-12-28-vent-obstacles.md). Les
//! ouvertures d'une ruine sont [supposé], non comparé.
//!
//! Limites : aucun tourbillon qui se détache ; terrain traité comme plat ; rafale non déformée ;
//! vent trop fort au ras des toits et le long des côtés ; dans une fenêtre, moyenne sur toute la
//! case, donc jet trop faible ; près d'une arête, vent étalé sur une case, plus que le réel.
//! Le feuillage est ignoré : seuls les troncs freinent.
//! Des bâtiments voisins peuvent être soudés en un seul selon la place de la grille : dans « Bando
//! freestyle », vent jusqu'à trois fois trop fort sous les plafonds par 240°, contre un calcul fin.
use crate::field::spread;
use crate::forest::{Forest, Trunk};
use crate::grid::{Building, Grid, Triangle, Wall, bounds, triangles};
use crate::mean::{friction, profile};
use crate::scenario::{Scenario, wind_vector};
use crate::solve::conserve;
use crate::wake::{around, lost};
use dscol::Scene;
use glam::{DVec2, DVec3, dvec3};
use std::fmt;

/// Côté d'une case.
pub const CELL_M: f64 = 2.0;
/// Au-delà, le calcul durerait trop au chargement [supposé].
const MAX_CELLS: f64 = 2e6;
/// Au bord de la grille, le vent de la carte rejoint celui du scénario sur cette distance.
const JOIN_M: f64 = 4.0;
/// Air libre gardé autour du décor.
const MARGIN_M: f64 = 10.0;
/// Écart type ajouté par mètre par seconde de vent perdu. Contre un bâtiment, intensité verticale
/// de 0,3 pour 0,7 du vent perdu et 0,06 au loin (PMC6145471) ; mêmes écarts dans les deux autres
/// sens [supposé].
const SWIRL: f64 = 0.42;

/// Places de deux passages voisins, sur 255 : au-delà, ce n'est pas le même mur. 1,6 cm.
const SAME_WALL: u8 = 2;

/// Contre le mur d'une pièce fermée, le vent monte sur cette distance [supposé].
const RISE_M: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    wind: [f32; 3],
    swirl: [f32; 3],
    walls: [Wall; 3],
    /// Pièce sans ouverture, ou mur d'une telle pièce : aucun vent, exactement.
    closed: bool,
}

/// Vent pour 1 m/s à 10 m : il se multiplie par celui du scénario.
#[derive(Clone, PartialEq)]
pub struct WindMap {
    low: DVec3,
    cell: f64,
    size: [usize; 3],
    cells: Vec<Cell>,
    simplified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindMapError {
    /// Carte trop grande pour être calculée au chargement.
    TooLarge,
}

impl fmt::Display for WindMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, "carte trop grande : le vent ignore ses obstacles"),
        }
    }
}

impl std::error::Error for WindMapError {}

impl fmt::Debug for WindMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WindMap({:?} cases de {} m)", self.size, self.cell)
    }
}

/// Ce qui gêne le vent, et la grille qui l'entoure avec ses sillages.
struct Site {
    all: Vec<Triangle>,
    trunks: Vec<Trunk>,
    buildings: Vec<Building>,
    low: DVec3,
    size: [usize; 3],
    simplified: bool,
}

impl Site {
    fn new(
        scene: &Scene,
        scenario: &Scenario,
        ground_z_m: f64,
        cell_m: f64,
    ) -> Result<Option<Self>, WindMapError> {
        let wind = wind_vector(1.0, scenario.wind_from_deg).truncate();
        let (all, mut trunks) = triangles(scene, wind);
        let cells = |from: DVec3, to: DVec3| {
            let count = ((to - from) / cell_m).ceil();
            let few = count.x * count.y * count.z <= MAX_CELLS;
            let size = count.to_array().map(|n| n as usize);
            few.then_some(size).ok_or(WindMapError::TooLarge)
        };
        // D'abord tout le décor, pour trouver les bâtiments ; puis seulement ce qui change le vent.
        let mut buildings = Vec::new();
        if let Some((low, high)) = bounds(&all) {
            let low = low - cell_m;
            let size = cells(low, high + cell_m)?;
            buildings = Grid::new(&all, low, cell_m, size, ground_z_m).buildings(&all, wind);
        }
        let zone = |from: DVec2, to: DVec2, base: f64, height: f64| {
            let low = (from - MARGIN_M).extend(base - cell_m);
            let above = height + height.max(MARGIN_M);
            (low, (to + MARGIN_M).extend(base + above))
        };
        let extent = |trunks: &[Trunk]| {
            let built = buildings.iter().map(|b| {
                let (from, to) = around(b, wind);
                zone(from, to, b.base, b.height)
            });
            let wooded = trunks.iter().map(|t| {
                let (low, high, behind) = (t.low.truncate(), t.high.truncate(), wind * t.reach());
                let (from, to) = (low.min(low + behind), high.max(high + behind));
                zone(from, to, t.low.z, t.high.z - t.low.z)
            });
            let zones = built.chain(wooded);
            zones.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        let Some((mut low, high)) = extent(&trunks) else {
            return Ok(None);
        };
        let mut size = cells(low, high);
        // Un arbre entier gêne le vent plus loin que le bas de son tronc : si la grille en devient trop
        // grande, mieux vaut perdre les hauts que tous les obstacles.
        let mut simplified = false;
        if size.is_err() {
            for t in &mut trunks {
                simplified |= t.cut();
            }
            if let Some((from, to)) = extent(&trunks).filter(|_| simplified) {
                (low, size) = (from, cells(from, to));
            }
        }
        let size = size?;
        Ok(Some(Self {
            all,
            trunks,
            buildings,
            low,
            size,
            simplified,
        }))
    }
}

impl WindMap {
    /// Carte trop grande avec les hauts durs de ses arbres : seul le bas de leurs troncs freine.
    pub fn is_simplified(&self) -> bool {
        self.simplified
    }

    /// [`WindMap::new`] donnera un vent, sans le calculer.
    pub fn is_needed(scene: &Scene, scenario: &Scenario, ground_z_m: f64, cell_m: f64) -> bool {
        matches!(Site::new(scene, scenario, ground_z_m, cell_m), Ok(Some(_)))
    }

    /// `scene` doit être valide. Rien si aucun bâtiment ni aucun arbre ne gêne le vent.
    /// `cell_m` : [`CELL_M`], sauf pour une étude.
    pub fn new(
        scene: &Scene,
        scenario: &Scenario,
        ground_z_m: f64,
        cell_m: f64,
    ) -> Result<Option<Self>, WindMapError> {
        let site = Site::new(scene, scenario, ground_z_m, cell_m)?;
        let Some(Site {
            all,
            trunks,
            buildings,
            low,
            size,
            simplified,
        }) = site
        else {
            return Ok(None);
        };
        let wind = wind_vector(1.0, scenario.wind_from_deg).truncate();
        let roughness = scenario.roughness_m;
        let grid = Grid::new(&all, low, cell_m, size, ground_z_m);
        let forest = Forest::new(&trunks, wind, low, cell_m, grid.size);
        let rubbing = friction(1.0, roughness);
        // Vent et écarts types sans bâtiment, mais sous les arbres.
        let open = |at: [usize; 3]| {
            let free = profile(grid.height(at), roughness);
            let spread = spread(grid.height(at), rubbing);
            let column = at[0] + grid.size[0] * at[1];
            let (left, moved) = forest.brake(column, grid.center(at).z, free, spread, roughness);
            (free, left, moved / spread)
        };
        let lost = lost(&grid, &buildings, wind, roughness);
        let wanted: Vec<_> = grid
            .cells()
            .zip(&lost)
            .map(|(at, lost)| {
                let (free, left, _) = open(at);
                let share = if free > 0.0 { left / free } else { 0.0 };
                (wind * (left - lost * share)).extend(0.0)
            })
            .collect();
        let winds = conserve(&grid, &wanted);
        let closed = grid.closed();
        let cells = grid.cells().enumerate().map(|(n, at)| {
            let swirl = if grid.still[n] {
                DVec3::ZERO
            } else {
                let (_, left, trees) = open(at);
                let missing = (left - winds[n].truncate().dot(wind)).max(0.0);
                let added = SWIRL * missing / spread(grid.height(at), rubbing);
                (added * added + trees * trees).map(f64::sqrt)
            };
            Cell {
                wind: winds[n].as_vec3().to_array(),
                swirl: swirl.as_vec3().to_array(),
                walls: grid.walls[n],
                closed: closed[n],
            }
        });
        let mut cells: Vec<Cell> = cells.collect();
        // Sous le sol, le vent de la case au-dessus : sinon il s'éteindrait trop tôt en descendant.
        for n in 0..cells.len() {
            if let Some(above) = grid.lid(n) {
                (cells[n].wind, cells[n].swirl) = (cells[above].wind, cells[above].swirl);
            }
        }
        Ok(Some(Self {
            low,
            cell: cell_m,
            size: grid.size,
            cells,
            simplified,
        }))
    }

    /// Part du vent de la carte en ce point : 0 au bord de la grille et dehors, 1 à 4 m du bord.
    /// Le dessous n'est pas un bord : le sol y est.
    pub(crate) fn share(&self, p: DVec3) -> f64 {
        let low = self.low + 0.5 * self.cell;
        let size = DVec3::from_array(self.size.map(|n| n as f64 - 1.0));
        let (from, to) = (p - low, low + size * self.cell - p);
        let edge = from.truncate().min_element().min(to.min_element());
        (edge / JOIN_M).clamp(0.0, 1.0)
    }

    /// Vent pour 1 m/s à 10 m, et facteurs de la turbulence : le long du vent, en travers,
    /// vertical. Rien hors de la grille ; dessous, comme dans sa couche la plus basse.
    pub fn at(&self, p: DVec3) -> Option<(DVec3, DVec3)> {
        let mut q = (p - self.low) / self.cell - 0.5;
        q.z = q.z.max(0.0);
        let last = DVec3::from_array(self.size.map(|n| n as f64 - 1.0));
        if !(q.cmpge(DVec3::ZERO).all() && q.cmplt(last).all()) {
            return None;
        }
        let first = q.floor();
        let (between, first) = ((q - first).to_array(), first.to_array().map(|n| n as usize));
        let strides = [1, self.size[0], self.size[0] * self.size[1]];
        let base = first[0] * strides[0] + first[1] * strides[1] + first[2] * strides[2];
        // Coin `c` du cube de huit cases : un bit par axe.
        let rank = |c: usize| base + (0..3).map(|a| (c >> a & 1) * strides[a]).sum::<usize>();
        // Les deux autres axes, et le passage selon `axis` qui part du coin `c`.
        let others = |axis: usize| [(axis + 1) % 3, (axis + 2) % 3];
        let wall = |axis: usize, c: usize| self.cells[rank(c)].walls[axis];
        // De quel côté des murs est ce point : selon chaque axe, le mur du passage le plus proche.
        let own: usize = (0..3)
            .map(|axis| {
                let near = others(axis).map(|a| usize::from(between[a] >= 0.5) << a);
                let wall = wall(axis, near[0] | near[1]);
                let place = match wall.shut {
                    0 => 0.5,
                    _ => f64::from(wall.place) / 255.0,
                };
                usize::from(between[axis] >= place) << axis
            })
            .sum();
        // Part de la case suivante selon chaque axe. Un mur mince et plein entre deux airs la fait
        // passer d'un coup à 0 ou 1, mais seulement devant lui : cet effet s'éteint avant son bout,
        // et avant un mur placé ailleurs, sinon le vent sauterait dans l'air libre. Une couche
        // entre deux vents a donc au moins l'épaisseur d'une case.
        let steps: [f64; 3] = std::array::from_fn(|axis| {
            let [one, two] = others(axis);
            // Loin du coin `c` selon cet axe : 1 au coin d'en face, 0 dès le dernier rayon qui a vu le
            // mur, à un tiers de case de ce coin.
            let away = |a: usize, c: usize| {
                let corner = (c >> a & 1) as f64;
                (3.0 * (between[a] - corner).abs() - 2.0).max(0.0)
            };
            let mut step = 1.0f64;
            for c in [0, 1 << one, 1 << two, 1 << one | 1 << two] {
                if !wall(axis, c).full {
                    step = step.min(away(one, c).max(away(two, c)));
                    continue;
                }
                for (along, aside) in [(one, two), (two, one)] {
                    let other = c ^ 1 << along;
                    if wall(axis, c).place.abs_diff(wall(axis, other).place) > SAME_WALL {
                        let middle = away(along, c).max(away(along, other));
                        step = step.min(middle.max(away(aside, c)));
                    }
                }
            }
            step
        });
        // Part du vent qui reste près d'une pièce fermée : 0 jusqu'à la dernière surface de son mur,
        // puis de plus en plus sur [`RISE_M`], ou tout de suite devant un mur plein.
        // La place moyenne du mur ne suffit pas : elle peut tomber dans la pièce.
        let kept = |c: usize| {
            let past = |axis: usize| {
                let up = c >> axis & 1 == 1;
                let far = if up {
                    1.0 - between[axis]
                } else {
                    between[axis]
                };
                let wall = wall(axis, c & !(1 << axis));
                let [first, last] = wall.ends.map(|e| f64::from(e) / 255.0);
                let end = match (first > last, up) {
                    (true, _) => 0.5,
                    (_, true) => 1.0 - first,
                    (_, false) => last,
                };
                // Deux cases fermées se partagent au moins le chemin.
                let shared = self.cells[rank(c ^ 1 << axis)].closed;
                let end = if shared { end.max(0.5) } else { end };
                if far <= end {
                    return 0.0;
                }
                let rise = ((far - end) / (1.0 - end).min(RISE_M / self.cell)).min(1.0);
                let step = if wall.full && !shared {
                    steps[axis]
                } else {
                    0.0
                };
                rise + step * (1.0 - rise)
            };
            (0..3).map(past).fold(0.0, f64::max)
        };
        let closed = (0..8).filter(|c| self.cells[rank(*c)].closed);
        let kept = closed.map(kept).fold(1.0, f64::min);
        if kept == 0.0 {
            return Some((DVec3::ZERO, DVec3::ZERO));
        }
        let next: [f64; 3] = std::array::from_fn(|axis| {
            let beyond = (own >> axis & 1) as f64;
            between[axis] + steps[axis] * (beyond - between[axis])
        });
        let (mut wind, mut swirl) = (DVec3::ZERO, DVec3::ZERO);
        for c in 0..8 {
            let cell = &self.cells[rank(c)];
            let share = (0..3).map(|a| {
                if c >> a & 1 == 1 {
                    next[a]
                } else {
                    1.0 - next[a]
                }
            });
            let share: f64 = share.product();
            let [x, y, z] = cell.wind.map(f64::from);
            wind += share * dvec3(x, y, z);
            let [x, y, z] = cell.swirl.map(f64::from);
            swirl += share * dvec3(x, y, z);
        }
        Some((kept * wind, kept * swirl))
    }
}
