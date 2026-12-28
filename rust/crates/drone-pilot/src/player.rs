//! Fautes d'un joueur, pour les parties d'essai : tirées d'une graine, elles ne connaissent ni le
//! niveau, ni la place du drone de tête. Toutes les valeurs [supposé], choisies avant les vols.
use glam::DVec3;
use map_format::TracePoint;
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::f64::consts::{PI, TAU};

/// Retard entre ce qu'il voit et ce qu'il fait, selon le joueur.
const REACTION_S: [f64; 2] = [0.25, 0.6];
/// Après le décollage, il cherche le drone de tête avant de partir.
const LATE_S: [f64; 2] = [0.2, 1.5];
/// Virage pris trop large : à tant de tours sur dix, de tant de mètres, sur cette longueur, en
/// perdant cette part de sa vitesse.
const WIDE_PER_LAP: f64 = 0.7;
const WIDE_M: [f64; 2] = [0.5, 2.0];
const WIDE_LENGTH_M: f64 = 20.0;
const WIDE_LOSS: f64 = 0.4;
/// Tremblement de chaque manche, au plus, en part de sa course, et ses fréquences.
const SHAKE: f64 = 0.03;
const SHAKE_HZ: [f64; 2] = [0.7, 3.0];
const WAVES: usize = 3;

pub struct Player {
    rng: ChaCha8Rng,
    pub reaction_s: f64,
    pub late_s: f64,
}

/// Tremblement des manches, appelé à 1 kHz.
#[derive(Clone, Debug, Default)]
pub struct Shake {
    /// Fréquence et phase, pour le roulis, le tangage et les gaz. Fréquence nulle : rien.
    waves: [[[f64; 2]; WAVES]; 3],
    calls: u32,
}

impl Shake {
    pub(crate) fn step(&mut self) -> [f64; 3] {
        let time_s = f64::from(self.calls) * 1e-3;
        self.calls = self.calls.wrapping_add(1);
        self.waves.map(|waves| {
            let sum: f64 = waves
                .iter()
                .filter(|w| w[0] > 0.0)
                .map(|[hz, phase]| libm::sin(TAU * hz * time_s + phase))
                .sum();
            SHAKE * sum / WAVES as f64
        })
    }
}

impl Player {
    pub fn new(seed: u64) -> Self {
        let mut p = Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
            reaction_s: 0.0,
            late_s: 0.0,
        };
        (p.reaction_s, p.late_s) = (p.draw(REACTION_S), p.draw(LATE_S));
        p
    }

    fn draw(&mut self, [low, high]: [f64; 2]) -> f64 {
        low + (high - low) * f64::from(self.rng.next_u32()) / f64::from(u32::MAX)
    }

    pub fn shake(&mut self) -> Shake {
        let waves = [[(); WAVES]; 3];
        let waves = waves.map(|w| w.map(|()| [self.draw(SHAKE_HZ), self.draw([0.0, TAU])]));
        Shake { waves, calls: 0 }
    }

    /// Met les virages trop larges dans `points`, voir [`crate::track::path`]. `lap_m` : longueur
    /// d'un tour. `gates` : distance des portiques au premier tour, croissante. Un écart naît et
    /// finit entre deux portiques : manqué, le portique arrêterait la partie, pas le joueur.
    pub fn spoil(&mut self, points: &mut [TracePoint], lap_m: f64, gates: &[f64]) {
        let mut along = vec![0.0; points.len()];
        for i in 1..points.len() {
            let [a, b] = [i - 1, i].map(|k| DVec3::from(points[k].position_m));
            along[i] = along[i - 1] + a.distance(b);
        }
        let end = along.last().copied().unwrap_or(0.0);
        let laps = (end / lap_m).ceil() as u32;
        let gates: Vec<_> = (0..=laps)
            .flat_map(|k| gates.iter().map(move |g| g + f64::from(k) * lap_m))
            .collect();
        for lap in 0..laps {
            // Tout est tiré à chaque tour : une faute de plus ne change pas les suivantes.
            let (happens, place) = (self.draw([0.0, 1.0]), self.draw([0.0, 1.0]));
            let wide = self.draw(WIDE_M);
            if happens >= WIDE_PER_LAP {
                continue;
            }
            // Le virage le plus serré des alentours.
            let near = (f64::from(lap) + place) * lap_m;
            let bend = |k: &usize| DVec3::from(points[*k].curvature).length();
            let around = (0..points.len()).filter(|k| (along[*k] - near).abs() < WIDE_LENGTH_M);
            let Some(turn) = around.max_by(|a, b| bend(a).total_cmp(&bend(b))) else {
                continue;
            };
            let k = gates.partition_point(|g| *g <= along[turn]);
            let from = k.checked_sub(1).map_or(0.0, |k| gates[k]);
            let to = gates.get(k).copied().unwrap_or(end);
            let length = WIDE_LENGTH_M.min(to - from);
            let start = (along[turn] - 0.5 * length).clamp(from, to - length);
            // Moins large si la place manque : même virage à tenir.
            let wide = wide * (length / WIDE_LENGTH_M).powi(2);
            let inward = DVec3::from(points[turn].curvature);
            bulge(points, &along, [start, length], -wide, inward);
        }
    }
}

/// Écarte le chemin vers `side`, à plat, sur cette longueur, et y ralentit.
fn bulge(
    points: &mut [TracePoint],
    along: &[f64],
    [start, length]: [f64; 2],
    size: f64,
    side: DVec3,
) {
    for (p, along) in points.iter_mut().zip(along) {
        let share = (along - start) / length;
        if !(0.0..1.0).contains(&share) {
            continue;
        }
        let direction = DVec3::from(p.direction);
        let left = DVec3::Z.cross(direction).normalize_or_zero();
        let left = if side.dot(left) < 0.0 { -left } else { left };
        // Une bosse en sin², avec sa pente et sa courbure.
        let bump = libm::sin(PI * share).powi(2);
        let slope = PI / length * libm::sin(TAU * share);
        let bend = TAU * PI / (length * length) * libm::cos(TAU * share);
        p.position_m = (DVec3::from(p.position_m) + left * (size * bump)).into();
        p.direction = (direction + left * (size * slope)).normalize().into();
        p.curvature = (DVec3::from(p.curvature) + left * (size * bend)).into();
        p.speed_mps *= 1.0 - WIDE_LOSS * bump;
    }
}
