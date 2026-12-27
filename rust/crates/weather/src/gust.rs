//! Rafales isolées, en « 1 - cosinus » (MIL-F-8785C, 3.7.1.3, double rampe), portées par le vent.
use std::f64::consts::TAU;

/// Une rafale par case de même longueur, à une place tirée au sort dans la case : elles ne se
/// superposent jamais, et chaque endroit se calcule sans connaître les autres.
pub(crate) struct Gusts {
    seed: u64,
    spacing_m: f64,
    length_m: f64,
}

impl Gusts {
    pub(crate) fn new(seed: u64, spacing_m: f64, length_m: f64) -> Self {
        Self {
            // Mélangée une première fois : sinon deux graines voisines auraient les mêmes rafales.
            seed: splitmix64(seed),
            spacing_m,
            length_m,
        }
    }

    /// Force de 0 à 1, à l'abscisse `s` du champ, le long du vent.
    pub(crate) fn shape(&self, s: f64) -> f64 {
        let cell = (s / self.spacing_m).floor();
        let luck = (splitmix64(self.seed ^ cell as i64 as u64) >> 11) as f64 / (1u64 << 53) as f64;
        let start = cell * self.spacing_m + luck * (self.spacing_m - self.length_m);
        let inside = (s - start) / self.length_m;
        if (0.0..1.0).contains(&inside) {
            0.5 * (1.0 - (TAU * inside).cos())
        } else {
            0.0
        }
    }
}

/// Mélange public de Vigna et autres (SplitMix64).
fn splitmix64(x: u64) -> u64 {
    let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gusts(seed: u64) -> Gusts {
        Gusts::new(seed, 140.0, 40.0)
    }

    #[test]
    fn splitmix_reference() {
        assert_eq!(splitmix64(0), 0xe220_a839_7b1d_cdaf);
    }

    #[test]
    fn gusts_never_overlap_and_never_jump() {
        let g = gusts(48213);
        let steepest = 0.5 * TAU * 0.01 / 40.0;
        let mut before = g.shape(-50_000.0);
        // Début de chaque rafale.
        let mut starts = vec![];
        for k in -4_999_999..5_000_000 {
            let s = f64::from(k) * 0.01;
            let now = g.shape(s);
            assert!((0.0..=1.0).contains(&now));
            assert!((now - before).abs() <= steepest, "à {s} m");
            if before == 0.0 && now > 0.0 {
                starts.push(s);
            }
            before = now;
        }
        let cells: Vec<_> = starts.iter().map(|s| (s / 140.0).floor()).collect();
        assert!(cells.windows(2).all(|c| c[1] == c[0] + 1.0));
        assert!(cells.len() >= 713, "{}", cells.len());
    }

    #[test]
    fn average_wind_includes_gusts() {
        let g = gusts(48213);
        // 700 cases entières.
        let count = 980_000;
        let sum: f64 = (0..count).map(|k| g.shape(f64::from(k) * 0.1)).sum();
        let mean = sum / f64::from(count);
        assert!((mean / (40.0 / 280.0) - 1.0).abs() < 0.005, "{mean}");
    }

    #[test]
    fn neighbour_seeds_have_their_own_gusts() {
        let same = (0..14_000)
            .map(f64::from)
            .filter(|s| gusts(6).shape(*s) == gusts(7).shape(s + 140.0))
            .count();
        // Seulement les endroits sans rafale des deux côtés, environ la moitié.
        assert!(same < 9_000, "{same}");
    }
}
