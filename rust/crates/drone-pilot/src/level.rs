//! Niveau d'un adversaire : ses défauts sont écrits dans le chemin avant le départ, tirés d'une
//! graine. Ni horloge, ni place du joueur : rien ne les change ensuite. Toutes les valeurs [supposé].
use glam::DVec3;
use map_format::TracePoint;
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// Part de la vitesse estimée par le contrôle de la carte.
    pub pace: f64,
    /// Retard au départ, et à la reprise après une faute. Jamais dans la stabilisation.
    pub reaction_s: f64,
    /// Écart de côté, lent, au plus.
    pub drift_m: f64,
    pub faults_per_lap: f64,
    /// Rafales de la météo la plus dure qu'on lui permet, parmi celles où il finit trois tours
    /// d'`anneau-10` au moins 18 fois sur 20. Mesuré le 28/12/2026, air lissé : 20 fois à 5 m/s ;
    /// à 13 m/s, 19 fois pour le moyen et pour le bon, dont la limite n'est pas encore relevée.
    pub max_gust_mps: f64,
}

/// Longueur des deux vagues de l'écart : assez lentes pour ne pas demander de virage.
const WAVES_M: [f64; 2] = [61.0, 37.0];
/// L'écart naît peu à peu après le départ.
const SETTLE_M: f64 = 10.0;
/// L'écart prend au plus cette part de la place libre au portique ; le reste est pour le suivi.
const ROOM_SHARE: f64 = 1.0 / 3.0;
/// Une faute est un ralentissement : de cette part, pendant ce temps plus la réaction.
const FAULT_LOSS: f64 = 0.4;
const FAULT_S: f64 = 1.5;

impl Level {
    pub const fn named(name: &str) -> Option<Self> {
        let (pace, reaction_s, drift_m, faults_per_lap, max_gust_mps) = match name.as_bytes() {
            b"debutant" => (0.45, 0.5, 0.3, 1.0, 13.0),
            b"moyen" => (0.65, 0.35, 0.2, 0.5, 5.0),
            b"bon" => (0.85, 0.25, 0.1, 0.2, 5.0),
            _ => return None,
        };
        Some(Self {
            pace,
            reaction_s,
            drift_m,
            faults_per_lap,
            max_gust_mps,
        })
    }

    /// Met les défauts dans `points`, voir [`crate::track::path`], et rend le retard au départ, en
    /// secondes. `lap_m` : longueur d'un tour. `room_m` : place au portique le plus étroit, entre
    /// son bord et un drone au milieu.
    pub fn spoil(&self, points: &mut [TracePoint], lap_m: f64, room_m: f64, seed: u64) -> f64 {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut draw = || f64::from(rng.next_u32()) / f64::from(u32::MAX);
        let delay = self.reaction_s * (0.8 + 0.4 * draw());
        let phases = [draw(), draw()].map(|x| TAU * x);
        let drift = self.drift_m.min(ROOM_SHARE * room_m).max(0.0);

        let mut along = vec![0.0; points.len()];
        for i in 1..points.len() {
            let [a, b] = [i - 1, i].map(|k| DVec3::from(points[k].position_m));
            along[i] = along[i - 1] + a.distance(b);
        }
        // Une faute par tour au plus.
        let laps = (along.last().unwrap_or(&0.0) / lap_m).ceil() as u32;
        let faults: Vec<_> = (0..laps)
            .filter_map(|lap| {
                let (happens, place) = (draw() < self.faults_per_lap, draw());
                happens.then_some((f64::from(lap) + place) * lap_m)
            })
            .map(|start| {
                let k = along.partition_point(|a| *a < start).min(points.len() - 1);
                let speed = (self.pace * points[k].speed_mps).max(1.0);
                (start, speed * (FAULT_S + self.reaction_s))
            })
            .collect();

        for (p, along) in points.iter_mut().zip(along) {
            let waves = WAVES_M.iter().zip(phases);
            let wave: f64 = waves
                .map(|(l, phase)| (TAU * along / l + phase).sin())
                .sum();
            let side = DVec3::Z.cross(p.direction.into());
            let shift = side * (0.5 * drift * wave * (along / SETTLE_M).min(1.0));
            p.position_m = (DVec3::from(p.position_m) + shift).into();
            for (start, length) in &faults {
                let share = (along - start) / length;
                if (0.0..1.0).contains(&share) {
                    p.speed_mps *= 1.0 - FAULT_LOSS * (PI * share).sin().powi(2);
                }
            }
        }
        delay
    }
}
