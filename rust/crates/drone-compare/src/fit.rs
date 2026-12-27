//! Ajustement par moindres carrés, et la loi simple qui sert de référence.
use crate::flight::{CUT_HZ, DT, Flight, Six};
use crate::replay::{Setup, replay};
use crate::signal::lowpass;

/// Fils de calcul, sur une machine partagée.
const THREADS: usize = 8;

/// Applique `job` à chaque élément, en parallèle, sans changer l'ordre.
pub fn parallel<T: Sync, R: Send>(items: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|scope| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                match items.get(i) {
                    Some(x) => done.push((i, job(x))),
                    None => return done,
                }
            }
        };
        let threads: Vec<_> = (0..THREADS.min(items.len()))
            .map(|_| scope.spawn(work))
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().expect("calcul interrompu"))
            .collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// Résout `a·x = b` par élimination ; `None` si une direction n'est pas mesurable.
pub fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        let pivot = (i..n).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        if a[pivot][i].abs() < 1e-300 {
            return None;
        }
        a.swap(i, pivot);
        b.swap(i, pivot);
        for r in i + 1..n {
            let k = a[r][i] / a[i][i];
            for c in i..n {
                a[r][c] -= k * a[i][c];
            }
            b[r] -= k * b[i];
        }
    }
    for i in (0..n).rev() {
        b[i] = (b[i] - (i + 1..n).map(|c| a[i][c] * b[c]).sum::<f64>()) / a[i][i];
    }
    Some(b)
}

/// Bornes d'un réglage : la masse à 5 % près, et aucun coefficient physique négatif.
fn limits(name: &str) -> (f64, f64) {
    if name.starts_with("load") {
        (0.95, 1.05)
    } else if ["cg", "delay", "ct", "cq"]
        .iter()
        .any(|s| name.starts_with(s))
    {
        (f64::NEG_INFINITY, f64::INFINITY)
    } else {
        (0.0, f64::INFINITY)
    }
}

/// Écarts d'un vol, un instant sur dix : le filtre laisse peu d'information entre deux.
fn residuals(f: &Flight, setup: &Setup, weight: &[f64; 6]) -> Vec<f64> {
    let model = replay(f, setup).six;
    let mut out = Vec::new();
    for k in (0..f.used.len()).step_by(10).filter(|k| f.used[*k]) {
        out.extend((0..6).map(|i| (model[i][k] - f.target[i][k]) * weight[i]));
    }
    out
}

/// Ajuste les réglages `names` sur `flights`. `weight` : poids de chaque grandeur, rapporté à sa
/// valeur quadratique moyenne. Chaque vol compte autant, quelle que soit sa durée.
pub fn fit(
    flights: &[&Flight],
    start: &Setup,
    names: &[&str],
    weight: &[f64; 6],
) -> Result<Setup, String> {
    let mut real = [0.0; 6];
    let mut count = 0.0;
    for f in flights {
        for k in (0..f.used.len()).filter(|k| f.used[*k]) {
            count += 1.0;
            (0..6).for_each(|i| real[i] += f.target[i][k].powi(2));
        }
    }
    let weight: [f64; 6] = std::array::from_fn(|i| weight[i] / (real[i] / count).sqrt());
    // Recalcule les vols d'un montage, ou tous ; les autres restent comme dans `before`.
    let some = |s: &Setup, rig: Option<usize>, before: &[Vec<f64>]| -> Vec<Vec<f64>> {
        parallel(&(0..flights.len()).collect::<Vec<_>>(), |i| {
            let f = flights[*i];
            if rig.is_some_and(|r| r != f.rig) {
                return before[*i].clone();
            }
            let mut r = residuals(f, s, &weight);
            let k = 1.0 / (r.len() as f64).sqrt();
            r.iter_mut().for_each(|x| *x *= k);
            r
        })
    };
    let all = |s: &Setup| some(s, None, &[]);
    let cost = |r: &[Vec<f64>]| r.iter().flatten().map(|x| x * x).sum::<f64>();
    let scales = names
        .iter()
        .map(|n| Setup::scale(n))
        .collect::<Result<Vec<_>, _>>()?;
    let n = names.len();
    let mut best = start.clone();
    let mut here = all(&best);
    let mut damping = 1e-3;
    for _ in 0..12 {
        let mut slopes = Vec::new();
        for (name, scale) in names.iter().zip(&scales) {
            let mut moved = best.clone();
            let h = 0.01 * scale;
            moved.set(name, best.get(name)? + h)?;
            // Le centrage, le retard et la masse d'un montage ne changent que ses vols.
            let rig = name.split_at(name.len() - 1);
            let own = ["cgx", "cgy", "cgz", "delay", "load"].contains(&rig.0);
            let there = some(&moved, own.then(|| rig.1.parse().unwrap_or(0)), &here);
            let slope = there
                .iter()
                .flatten()
                .zip(here.iter().flatten())
                .map(|(a, b)| (a - b) * 0.01f64.recip());
            slopes.push(slope.collect::<Vec<f64>>());
        }
        let dot = |a: &[f64], b: &mut dyn Iterator<Item = f64>| {
            a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>()
        };
        let normal: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| dot(&slopes[i], &mut slopes[j].iter().copied()))
                    .collect()
            })
            .collect();
        let right: Vec<f64> = (0..n)
            .map(|i| -dot(&slopes[i], &mut here.iter().flatten().copied()))
            .collect();
        let values = names
            .iter()
            .map(|n| best.get(n))
            .collect::<Result<Vec<_>, _>>()?;
        let before = cost(&here);
        let mut gain = 0.0;
        while damping < 1e3 {
            let mut m = normal.clone();
            // Un réglage en butée, que les vols pousseraient plus loin, ne bouge plus.
            let stuck = |i: usize| {
                let (low, high) = limits(names[i]);
                (values[i] <= low && right[i] < 0.0) || (values[i] >= high && right[i] > 0.0)
            };
            (0..n).for_each(|i| m[i][i] *= if stuck(i) { 1e12 } else { 1.0 + damping });
            let Some(move_by) = solve(m, right.clone()) else {
                return Err("un réglage n'a aucun effet sur ces vols".into());
            };
            let mut trial = best.clone();
            for (i, x) in move_by.iter().enumerate() {
                let new = values[i] + x * scales[i];
                trial.set(names[i], new.clamp(limits(names[i]).0, limits(names[i]).1))?;
            }
            let there = all(&trial);
            if cost(&there) < before {
                gain = 1.0 - cost(&there) / before;
                (best, here) = (trial, there);
                damping *= 0.2;
                break;
            }
            damping *= 5.0;
        }
        if gain < 2e-4 {
            break;
        }
    }
    Ok(best)
}

/// Loi `a·Σu + b·Σu²` pour la force selon l'axe, sans physique, avec son meilleur retard.
#[derive(Clone, Copy, Debug)]
pub struct SimpleLaw {
    pub a: f64,
    pub b: f64,
    pub delay_s: f64,
}

fn sums(f: &Flight, delay_s: f64) -> [Vec<f64>; 2] {
    let u = f.commands(delay_s);
    [1, 2].map(|power| {
        let mut x: Vec<f64> = u
            .iter()
            .map(|u| u.iter().map(|u| u.powi(power)).sum::<f64>())
            .collect();
        lowpass(&mut x, DT, CUT_HZ);
        x
    })
}

impl SimpleLaw {
    pub fn fit(flights: &[&Flight]) -> Self {
        let laws = parallel(
            &(0..12).map(|i| f64::from(i) * 5e-3).collect::<Vec<_>>(),
            |delay| {
                let (mut m, mut r, mut square) = ([[0.0; 2]; 2], [0.0; 2], 0.0);
                for f in flights {
                    let [x, y] = sums(f, *delay);
                    let k = 1.0 / f.used.iter().filter(|u| **u).count() as f64;
                    for i in (0..f.used.len()).filter(|i| f.used[*i]) {
                        let (v, z) = ([x[i], y[i]], f.target[2][i]);
                        for p in 0..2 {
                            r[p] += k * v[p] * z;
                            (0..2).for_each(|q| m[p][q] += k * v[p] * v[q]);
                        }
                        square += k * z * z;
                    }
                }
                let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
                let a = (r[0] * m[1][1] - r[1] * m[0][1]) / det;
                let b = (r[1] * m[0][0] - r[0] * m[1][0]) / det;
                (
                    square - a * r[0] - b * r[1],
                    Self {
                        a,
                        b,
                        delay_s: *delay,
                    },
                )
            },
        );
        laws.into_iter()
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .expect("douze retards essayés")
            .1
    }

    /// Prédiction de la seule force axiale ; zéro ailleurs.
    pub fn predict(&self, f: &Flight) -> Six {
        let [x, y] = sums(f, self.delay_s);
        let mut six: Six = std::array::from_fn(|_| vec![0.0; x.len()]);
        six[2] = x
            .iter()
            .zip(&y)
            .map(|(x, y)| self.a * x + self.b * y)
            .collect();
        six
    }
}
