//! Vent sous les arbres : les troncs freinent peu à peu, d'après la forêt de Lee et Black (1993).
//!
//! Le plancher et la turbulence viennent de cette seule forêt. Le feuillage n'est pas dans le
//! décor : il est ignoré.
use crate::grid::{Triangle, bounds};
use crate::mean::profile;
use glam::{DVec2, DVec3, dvec3};

/// Traînée d'un tronc [supposé].
const DRAG: f64 = 1.2;
/// Vent le plus faible sous les arbres, en part du vent libre à 1,38 fois leur hauteur (Lee et
/// Black).
const FLOOR: f64 = 0.40;
const ABOVE: f64 = 1.38;
/// Écarts types divisés par le vent local, à 2 m : long, travers, vertical (Lee et Black).
const SPREADS: DVec3 = dvec3(0.80, 0.86, 0.30);
/// Distance sans tronc au-delà de laquelle la forêt est finie [supposé].
const GAP_M: f64 = 10.0;
/// Après la forêt, le vent revient en autant de hauteurs d'arbre [supposé].
const RETURN: f64 = 5.0;
/// Freinage au-delà duquel le plancher est atteint à toute hauteur.
const MOST: f64 = 1.0;

pub(crate) struct Trunk {
    pub low: DVec3,
    pub high: DVec3,
    /// Largeur moyenne vue par le vent.
    pub width: f64,
    /// Altitude du haut et largeur, sans la suite du tronc.
    alone: Option<(f64, f64)>,
}

impl Trunk {
    /// Rien pour un tronc couché : il ne freine pas le vent d'une forêt.
    pub fn new(wood: &[Triangle], wind: DVec2) -> Option<Self> {
        let (low, high) = bounds(wood)?;
        let size = high - low;
        if size.z <= size.x.max(size.y) {
            return None;
        }
        // Chaque rayon de vent traverse deux faces, et un produit vectoriel vaut deux aires.
        let seen = |[a, b, c]: &Triangle| (b - a).cross(c - a).truncate().dot(wind).abs() / 4.0;
        let width = wood.iter().map(seen).sum::<f64>() / size.z;
        Some(Self {
            low,
            high,
            width,
            alone: None,
        })
    }

    /// Ajoute la suite du tronc. Elle penche : l'arbre reste au pied de son tronc.
    pub fn go_on(&mut self, top: &Self) {
        let seen = |t: &Self| t.width * (t.high.z - t.low.z);
        let whole = seen(self) + seen(top);
        self.alone = Some((self.high.z, self.width));
        self.high.z = self.high.z.max(top.high.z);
        self.width = whole / (self.high.z - self.low.z);
    }

    /// Retire la suite du tronc. Vrai s'il en avait une.
    pub fn cut(&mut self) -> bool {
        let alone = self.alone.take();
        if let Some((top, width)) = alone {
            (self.high.z, self.width) = (top, width);
        }
        alone.is_some()
    }

    /// Hauteurs d'arbre à garder derrière la forêt pour que le vent revienne.
    pub fn reach(&self) -> f64 {
        3.0 * RETURN * (self.high.z - self.low.z) + GAP_M
    }
}

/// Une colonne de la grille.
#[derive(Clone, Copy, Default)]
struct Column {
    /// Freinage accumulé le long du vent.
    brake: f64,
    /// Distance depuis le dernier tronc.
    since: f64,
    /// Altitude du haut des arbres et leur hauteur.
    top: f64,
    height: f64,
}

/// Freinage de chaque colonne de la grille.
pub(crate) struct Forest(Vec<Column>);

impl Forest {
    pub fn new(
        trunks: &[Trunk],
        wind: DVec2,
        low: DVec3,
        cell: f64,
        [wide, deep, _]: [usize; 3],
    ) -> Self {
        let mut columns = vec![Column::default(); wide * deep];
        let mut widths = vec![0.0; wide * deep];
        for t in trunks {
            let at = ((0.5 * (t.low + t.high) - low) / cell).floor();
            let n = at.x as usize + wide * at.y as usize;
            widths[n] += t.width;
            let c = &mut columns[n];
            c.top = if c.height > 0.0 {
                c.top.max(t.high.z)
            } else {
                t.high.z
            };
            c.height = c.height.max(t.high.z - t.low.z);
        }
        // D'une rangée à la suivante, en suivant le vent.
        let turned = wind.y.abs() > wind.x.abs();
        let (main, other, rows, count) = if turned {
            (wind.y, wind.x, deep, wide)
        } else {
            (wind.x, wind.y, wide, deep)
        };
        let rank = |row: usize, k: usize| {
            if turned {
                k + wide * row
            } else {
                row + wide * k
            }
        };
        let step = cell / main.abs();
        for n in 0..rows {
            let row = |n: usize| if main > 0.0 { n } else { rows - 1 - n };
            for k in 0..count {
                // D'où vient l'air de cette colonne : entre deux colonnes de la rangée d'avant.
                let from = k as f64 - other / main.abs();
                let share = from - from.floor();
                let mut air = Column {
                    since: f64::INFINITY,
                    ..Column::default()
                };
                for (at, share) in [(from.floor(), 1.0 - share), (from.floor() + 1.0, share)] {
                    if n > 0 && at >= 0.0 && at < count as f64 && share > 0.0 {
                        let before = columns[rank(row(n - 1), at as usize)];
                        if before.height > 0.0 {
                            air.brake += share * before.brake;
                            air.since = air.since.min(before.since);
                            air.top = if air.height > 0.0 {
                                air.top.max(before.top)
                            } else {
                                before.top
                            };
                            air.height = air.height.max(before.height);
                        }
                    }
                }
                let here = rank(row(n), k);
                if widths[here] > 0.0 {
                    let added = 0.5 * DRAG * widths[here] / (cell * cell) * step;
                    columns[here].brake = (air.brake + added).min(MOST);
                } else if air.height > 0.0 {
                    air.since += step;
                    if air.since > GAP_M {
                        air.brake *= (-step / (RETURN * air.height)).exp();
                    }
                    columns[here] = air;
                }
            }
        }
        Self(columns)
    }

    /// Vent sous les arbres et écarts types, à la place de `free` et `open`. `n` : la colonne.
    pub fn brake(&self, n: usize, z: f64, free: f64, open: DVec3, roughness: f64) -> (f64, DVec3) {
        let c = self.0[n];
        if c.brake == 0.0 || z >= c.top {
            return (free, open);
        }
        let least = free.min(FLOOR * profile(ABOVE * c.height, roughness));
        let left = least.max(free * (-c.brake).exp());
        let share = (free - left) / (free - least).max(1e-9);
        (left, open.lerp(SPREADS * left, share))
    }
}
