//! Erreurs relatives par régime de vol : 100 % équivaut à prédire zéro.
use crate::flight::{Flight, G, Six};

pub const CHANNELS: [&str; 6] = ["avant", "gauche", "axe", "roulis", "tangage", "lacet"];
pub const REGIMES: [&str; 6] = [
    "tout",
    "stationnaire",
    "vitesse",
    "virage serré",
    "plein gaz",
    "bas régime",
];

/// Sommes des carrés de l'écart et de la mesure, par régime et par grandeur.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    pub count: [usize; REGIMES.len()],
    error: [[f64; 6]; REGIMES.len()],
    real: [[f64; 6]; REGIMES.len()],
    /// Force axiale autour de sa moyenne sur le vol, au carré.
    swing: f64,
}

/// Régimes auxquels appartient l'instant `k`, fixés dans le plan avant la mesure.
fn regimes(f: &Flight, command: &[f64; 4], k: usize) -> [bool; REGIMES.len()] {
    let speed = f.velocity[k].length();
    let force = [0, 1, 2].map(|i| f.target[i][k]);
    let total = force.iter().map(|x| x * x).sum::<f64>().sqrt();
    let mean = command.iter().sum::<f64>() / 4.0;
    [
        true,
        speed < 1.0 && (force[2] - G).abs() < 0.1 * G,
        speed > 12.0,
        total > 3.0 * G,
        mean > 0.8,
        mean < 0.15,
    ]
}

impl Score {
    pub fn new(f: &Flight, model: &Six) -> Self {
        let mut s = Self::default();
        let command = f.commands(0.0);
        for k in (0..f.used.len()).filter(|k| f.used[*k]) {
            for (r, inside) in regimes(f, &command[k], k).into_iter().enumerate() {
                if inside {
                    s.count[r] += 1;
                    for i in 0..6 {
                        s.error[r][i] += (model[i][k] - f.target[i][k]).powi(2);
                        s.real[r][i] += f.target[i][k].powi(2);
                    }
                }
            }
        }
        let n = s.count[0] as f64;
        let sum: f64 = (0..f.used.len())
            .filter(|k| f.used[*k])
            .map(|k| f.target[2][k])
            .sum();
        s.swing = s.real[0][2] - sum * sum / n;
        s
    }

    pub fn add(&mut self, other: &Self) {
        self.swing += other.swing;
        for r in 0..REGIMES.len() {
            self.count[r] += other.count[r];
            for i in 0..6 {
                self.error[r][i] += other.error[r][i];
                self.real[r][i] += other.real[r][i];
            }
        }
    }

    /// Erreur de la force axiale en pour cent de sa variation : la gravité, toujours présente, ne
    /// flatte plus le résultat.
    pub fn swing_percent(&self) -> f64 {
        100.0 * (self.error[0][2] / self.swing).sqrt()
    }

    /// Erreur relative en pour cent.
    pub fn percent(&self, regime: usize, channel: usize) -> f64 {
        100.0 * (self.error[regime][channel] / self.real[regime][channel]).sqrt()
    }

    /// Avant et gauche ensemble.
    pub fn side_percent(&self, regime: usize) -> f64 {
        let (e, r) = (self.error[regime], self.real[regime]);
        100.0 * ((e[0] + e[1]) / (r[0] + r[1])).sqrt()
    }

    /// Écart quadratique moyen, dans l'unité de la grandeur.
    pub fn rms(&self, regime: usize, channel: usize) -> f64 {
        (self.error[regime][channel] / self.count[regime] as f64).sqrt()
    }

    pub fn real_rms(&self, regime: usize, channel: usize) -> f64 {
        (self.real[regime][channel] / self.count[regime] as f64).sqrt()
    }
}
