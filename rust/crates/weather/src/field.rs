//! Turbulence : échelles de Dryden à basse altitude (MIL-F-8785C, 3.7.3.4), intensités publiées de
//! l'air neutre, dans un champ d'ondes horizontales. Il donne le vent partout, donc à chaque hélice.
//! Constantes publiées, non calée. Terrain dégagé, ou ville au-dessus des toits ; ni forêt, ni rue.
//!
//! Limites acceptées : même vent à toute hauteur, intensité à part ; la composante perpendiculaire
//! au trajet a moins d'énergie que Dryden aux basses fréquences ; sans les ondes de moins de 0,5 m,
//! l'écart de vent vertical entre deux hélices de 5 pouces est un tiers trop faible ; vents vertical
//! et horizontal sans lien, alors que l'air réel qui descend va plus vite (u'w' < 0).
use crate::mean::LOWEST_M;
use glam::{DVec2, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::array::from_fn;
use std::f64::consts::{PI, TAU};

const WAVES: usize = 64;
/// À caler.
const SHORTEST_M: f64 = 0.5;
const FOOT_M: f64 = 0.3048;

/// Écarts types près du sol, divisés par la vitesse de frottement : le long du vent, de travers,
/// vertical. Panofsky et Dutton (1984), air neutre.
pub(crate) const NEUTRAL: DVec3 = DVec3::new(2.39, 1.92, 1.25);
/// Rotation de la Terre à une latitude moyenne, en 1/s [supposé].
const CORIOLIS: f64 = 1e-4;

/// Écarts types à cette hauteur. Décroissance de Hanna (1982), prévue pour d'autres constantes :
/// l'assemblage est supposé.
pub(crate) fn spread(height_m: f64, friction_mps: f64) -> DVec3 {
    let fall = CORIOLIS * height_m.max(LOWEST_M) / friction_mps;
    let (along, other) = ((-3.0 * fall).exp(), (-2.0 * fall).exp());
    NEUTRAL * friction_mps * DVec3::new(along, other, other)
}

/// Échelles Lu et Lw, en mètres. La norme ne vaut que de 10 à 1 000 pieds.
fn dryden(height_m: f64) -> (f64, f64) {
    let feet = (height_m / FOOT_M).clamp(10.0, 1000.0);
    let base = 0.177 + 0.000823 * feet;
    (feet / base.powf(1.2) * FOOT_M, feet * FOOT_M)
}

/// Tirage dans [0 ; 1[ : 53 bits, tout ce qu'un `f64` garde exactement.
fn uniform(rng: &mut ChaCha8Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// Part de la variance portée par les ondes plus longues que celle où `s = 1/√(1 + (kL)²)`.
/// La même pour le vent vertical et pour les deux composantes horizontales réunies.
fn share(s: f64) -> f64 {
    1.0 - 1.5 * s + 0.5 * s * s * s
}

/// Nombre d'onde, multiplié par l'échelle, sous lequel se trouve cette part de la variance.
fn wave_number(part: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let s = 0.5 * (low + high);
        if share(s) > part {
            low = s;
        } else {
            high = s;
        }
    }
    (1.0 / (high * high) - 1.0).sqrt()
}

/// Une famille d'ondes, de vecteur d'onde horizontal.
struct Waves {
    kx: [f64; WAVES],
    ky: [f64; WAVES],
    phase: [f64; WAVES],
    /// Direction de l'onde.
    way: [DVec2; WAVES],
}

impl Waves {
    /// L'ordre des tirages est fixe : en ajouter un changerait tous les vents.
    fn draw(scale_m: f64, rng: &mut ChaCha8Rng) -> Self {
        // L'énergie des ondes trop courtes va aux autres : la variance reste exacte.
        let all = share(1.0 / (1.0 + (TAU / SHORTEST_M * scale_m).powi(2)).sqrt());
        let part = 1.0 / WAVES as f64;
        let length: [f64; WAVES] =
            from_fn(|n| wave_number(part * (n as f64 + uniform(rng)) * all) / scale_m);
        // Sur un demi-tour : deux ondes opposées seraient sur le même axe.
        let turn = uniform(rng);
        let mut way = from_fn(|n| DVec2::from_angle(PI * part * (n as f64 + turn)));
        for i in (1..WAVES).rev() {
            way.swap(i, (uniform(rng) * (i + 1) as f64) as usize);
        }
        Self {
            kx: from_fn(|n| length[n] * way[n].x),
            ky: from_fn(|n| length[n] * way[n].y),
            phase: from_fn(|_| TAU * uniform(rng)),
            way,
        }
    }

    fn cos(&self, n: usize, at: DVec2) -> f64 {
        (self.kx[n] * at.x + self.ky[n] * at.y + self.phase[n]).cos()
    }
}

/// Vent turbulent d'écart type 1.
pub(crate) struct Field {
    horizontal: Waves,
    vertical: Waves,
}

impl Field {
    pub(crate) fn new(seed: u64, reference_height_m: f64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (lu, lw) = dryden(reference_height_m);
        Self {
            horizontal: Waves::draw(lu, &mut rng),
            vertical: Waves::draw(lw, &mut rng),
        }
    }

    /// `at` : position dans le champ, déplacement retiré.
    pub(crate) fn unit(&self, at: DVec2) -> DVec3 {
        let (mut across, mut up) = (DVec2::ZERO, 0.0);
        for n in 0..WAVES {
            across += self.horizontal.way[n] * self.horizontal.cos(n, at);
            up += self.vertical.cos(n, at);
        }
        // Vent perpendiculaire à chaque onde : sans divergence, tant que les deux axes horizontaux
        // gardent la même intensité. Ce n'est plus vrai du vent final.
        let across = across.perp() * 2.0 / (WAVES as f64).sqrt();
        across.extend(up * (2.0 / WAVES as f64).sqrt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hauteur des portiques.
    const LU: f64 = 23.05480061160221;
    const LW: f64 = 3.048;

    fn fields(count: u64) -> impl Iterator<Item = Field> {
        (0..count).map(|seed| Field::new(seed, 3.0))
    }

    /// Points d'un carré de 10 km.
    fn points(seed: u64, count: usize) -> Vec<DVec2> {
        let mut rng = ChaCha8Rng::seed_from_u64(1_000 + seed);
        let mut side = || 10_000.0 * (uniform(&mut rng) - 0.5);
        (0..count).map(|_| DVec2::new(side(), side())).collect()
    }

    #[test]
    fn variance_matches() {
        let mut mean = DVec3::ZERO;
        for (seed, field) in fields(100).enumerate() {
            let winds: Vec<_> = points(seed as u64, 1_000)
                .into_iter()
                .map(|p| field.unit(p))
                .collect();
            let average = winds.iter().sum::<DVec3>() / 1e3;
            let square = |w: &DVec3| (w - average) * (w - average);
            mean += winds.iter().map(square).sum::<DVec3>() / 1e5;
        }
        assert!((mean - DVec3::ONE).abs().max_element() < 0.05, "{mean}");
    }

    /// Moyenne de `f` sur 100 champs et 1 000 paires de points séparés de `gap` le long de x.
    fn pairs(gap: f64, f: impl Fn(DVec3, DVec3) -> f64) -> f64 {
        let mut sum = 0.0;
        for (seed, field) in fields(100).enumerate() {
            for p in points(seed as u64, 1_000) {
                sum += f(field.unit(p), field.unit(p + gap * DVec2::X));
            }
        }
        sum / 1e5
    }

    #[test]
    fn coherence_along_the_wind() {
        for r in [1.0, 5.0, 20.0] {
            let (got, theory) = (pairs(r, |a, b| a.x * b.x), (-r / LU).exp());
            assert!((got - theory).abs() < 0.05, "u à {r} m : {got}, {theory}");
        }
        for r in [1.0, 5.0, 10.0] {
            let got = pairs(r, |a, b| a.z * b.z);
            let theory = (-r / LW).exp() * (1.0 - r / (2.0 * LW));
            assert!((got - theory).abs() < 0.05, "w à {r} m : {got}, {theory}");
        }
    }

    /// Moins que Dryden, qui donne 0,385 : les ondes plus courtes que 0,5 m manquent.
    #[test]
    fn neighbours_differ_a_little() {
        let got = pairs(0.156, |a, b| (a.z - b.z).powi(2)).sqrt();
        assert!((got / 0.259 - 1.0).abs() < 0.1, "{got}");
    }

    #[test]
    fn spectrum_by_octave() {
        let u = |x: f64| 2.0 / PI * x.atan();
        let w = |x: f64| (2.0 * x.atan() - x / (1.0 + x * x)) / PI;
        let (mut got_u, mut got_w) = ([0.0; 5], [0.0; 5]);
        // Rang de l'octave, de 0,25 à 8 fois 1/L.
        let octave = |kx: f64, scale: f64| {
            let x = kx.abs() * scale;
            (0.25..8.0).contains(&x).then(|| (x / 0.25).log2() as usize)
        };
        for f in fields(400) {
            for n in 0..WAVES {
                if let Some(i) = octave(f.horizontal.kx[n], LU) {
                    got_u[i] += 2.0 * f.horizontal.way[n].y.powi(2) / (64.0 * 400.0);
                }
                if let Some(i) = octave(f.vertical.kx[n], LW) {
                    got_w[i] += 1.0 / (64.0 * 400.0);
                }
            }
        }
        for i in 0..5 {
            let (low, high) = (0.25 * f64::from(1 << i), 0.5 * f64::from(1 << i));
            for (name, got, theory) in [
                ("u", got_u[i], u(high) - u(low)),
                ("w", got_w[i], w(high) - w(low)),
            ] {
                assert!(
                    (got / theory - 1.0).abs() < 0.1,
                    "{name}, octave {i} : {got}, {theory}"
                );
            }
        }
    }

    #[test]
    fn same_seed_same_bits() {
        let at = DVec2::new(12.3, -45.6);
        let bits = |seed| Field::new(seed, 3.0).unit(at).to_array().map(f64::to_bits);
        assert_eq!(bits(7), bits(7));
        assert_ne!(bits(7), bits(8));
    }

    #[test]
    fn dryden_values() {
        for (height, expected) in [
            (3.0, [23.05480061160221, 3.048]),
            (10.0, [67.365951224315, 10.0]),
            (400.0, [304.8, 304.8]),
        ] {
            let (lu, lw) = dryden(height);
            for (got, expected) in [lu, lw].into_iter().zip(expected) {
                assert!((got / expected - 1.0).abs() < 1e-9, "{height} m : {got}");
            }
        }
        assert_eq!(dryden(400.0), dryden(304.8));
    }
}
