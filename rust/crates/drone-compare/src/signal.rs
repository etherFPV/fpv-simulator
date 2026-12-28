//! Filtres sans déphasage et rééchantillonnage à pas fixe.
use std::f64::consts::{PI, SQRT_2};

/// Passe-bas de Butterworth d'ordre 2, passé dans les deux sens : aucun retard.
pub fn lowpass(x: &mut [f64], dt: f64, cut_hz: f64) {
    if x.is_empty() {
        return;
    }
    let k = (PI * cut_hz * dt).tan();
    let norm = 1.0 / (1.0 + SQRT_2 * k + k * k);
    let b = k * k * norm;
    let (a1, a2) = (
        2.0 * (k * k - 1.0) * norm,
        (1.0 - SQRT_2 * k + k * k) * norm,
    );
    let pass = |x: &mut dyn Iterator<Item = &mut f64>, start: f64| {
        // Départ en régime établi sur la première valeur.
        let (mut x1, mut x2, mut y1, mut y2) = (start, start, start, start);
        for v in x {
            let y = b * (*v + 2.0 * x1 + x2) - a1 * y1 - a2 * y2;
            (x2, x1, y2, y1) = (x1, *v, y1, y);
            *v = y;
        }
    };
    let first = x[0];
    pass(&mut x.iter_mut(), first);
    let last = x[x.len() - 1];
    pass(&mut x.iter_mut().rev(), last);
}

/// Valeurs de `(t, x)` aux instants `start + k·dt`, en ligne droite entre deux mesures.
pub fn resample(t: &[f64], x: &[f64], start: f64, dt: f64, n: usize) -> Vec<f64> {
    let mut i = 0;
    (0..n)
        .map(|k| {
            let at = start + k as f64 * dt;
            while i + 2 < t.len() && t[i + 1] < at {
                i += 1;
            }
            let u = ((at - t[i]) / (t[i + 1] - t[i])).clamp(0.0, 1.0);
            x[i] + u * (x[i + 1] - x[i])
        })
        .collect()
}

/// Comme [`resample`], mais par une courbe du troisième degré sur quatre mesures voisines : la
/// ligne droite adoucit ce qui dépasse le dixième de la cadence.
pub fn resample_smooth(t: &[f64], x: &[f64], start: f64, dt: f64, n: usize) -> Vec<f64> {
    let mut i = 1;
    (0..n)
        .map(|k| {
            let at = start + k as f64 * dt;
            while i + 3 < t.len() && t[i + 1] < at {
                i += 1;
            }
            let at = at.clamp(t[i - 1], t[i + 2]);
            (i - 1..i + 3)
                .map(|j| {
                    let others = (i - 1..i + 3).filter(|m| *m != j);
                    x[j] * others.map(|m| (at - t[m]) / (t[j] - t[m])).product::<f64>()
                })
                .sum()
        })
        .collect()
}

/// Dérivée centrée.
pub fn slope(x: &[f64], dt: f64) -> Vec<f64> {
    let last = x.len() - 1;
    (0..=last)
        .map(|k| {
            let (a, b) = (k.saturating_sub(1), (k + 1).min(last));
            (x[b] - x[a]) / ((b - a) as f64 * dt)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 60 Hz noté à 500 Hz, dates irrégulières comprises.
    #[test]
    fn the_smooth_curve_keeps_a_fast_signal() {
        let wave = |t: f64| (2.0 * PI * 60.0 * t).sin();
        let t: Vec<f64> = (0..500)
            .map(|k| 2e-3 * f64::from(k) + 1e-4 * f64::from(k % 3))
            .collect();
        let x: Vec<f64> = t.iter().map(|t| wave(*t)).collect();
        let worst = |y: Vec<f64>| {
            (10..980)
                .map(|k| (y[k] - wave(k as f64 * 1e-3)).abs())
                .fold(0.0, f64::max)
        };
        assert!(worst(resample_smooth(&t, &x, 0.0, 1e-3, 990)) < 0.03);
        assert!(worst(resample(&t, &x, 0.0, 1e-3, 990)) > 0.05);
    }
}
