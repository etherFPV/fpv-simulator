//! Viser un drone en mode Acro. La caméra est fixée au châssis : viser impose le nez et
//! l'inclinaison, donc la poussée de côté. Le pilote choisit alors sa hauteur : sous la cible, de
//! l'angle de sa caméra, il vise en restant sur place ; plus haut, il avance ; plus bas, il recule.
use crate::hands::Hands;
use drone_core::State;
use glam::{DMat3, DQuat, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::f64::consts::TAU;

const GRAVITY: f64 = 9.80665;
/// Rotation demandée par radian d'écart, en 1/s : comme pour suivre un tracé.
const TURN: f64 = 12.0;
/// Rappel vers la hauteur voulue, en 1/s², et amortissement, en 1/s [supposé].
const RISE: f64 = 5.0;
const RISE_DAMP: f64 = 3.5;
/// De même pour la distance à la cible, puis pour la vitesse de côté [supposé].
const NEAR: f64 = 0.5;
const NEAR_DAMP: f64 = 1.0;
const SIDE_DAMP: f64 = 0.8;
/// Au plus, vers la cible puis de côté, en m/s² [supposé].
const PULL_MOST: f64 = 2.0;
const SIDE_MOST: f64 = 3.0;
/// Jamais plus bas que cela au-dessus de zéro [supposé].
const LOWEST_M: f64 = 1.0;
/// Périodes des erreurs de visée : lentes, comme celles d'une main [supposé].
const DRIFT_HZ: [f64; 2] = [0.1, 0.4];

/// Défauts d'un adversaire de duel [supposé]. Ils touchent ce qu'il voit, jamais la stabilisation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eyes {
    /// Il voit la cible avec ce retard.
    pub delay_s: f64,
    /// Erreur de visée, au plus.
    pub error_deg: f64,
}

impl Eyes {
    pub fn named(name: &str) -> Option<Self> {
        let (delay_s, error_deg) = match name {
            "debutant" => (0.5, 4.0),
            "moyen" => (0.35, 2.5),
            "bon" => (0.25, 1.0),
            _ => return None,
        };
        Some(Self { delay_s, error_deg })
    }
}

/// Cible telle que le pilote l'a vue, à cet instant du vol.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub at_s: f64,
    pub position: DVec3,
    pub velocity: DVec3,
}

pub struct Gaze {
    hands: Hands,
    camera: DVec3,
    /// Inclinaison de la caméra.
    tilt: f64,
    error_rad: f64,
    /// Fréquence et phase, de côté puis en hauteur.
    drift: [[f64; 2]; 2],
}

impl Gaze {
    /// `camera` : sa place dans le drone. Même graine, même erreur.
    pub fn new(hands: Hands, camera: DVec3, tilt_deg: f64, eyes: &Eyes, seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut draw = || f64::from(rng.next_u32()) / f64::from(u32::MAX);
        let [slow, fast] = DRIFT_HZ;
        let drift = [(); 2].map(|()| [slow + (fast - slow) * draw(), TAU * draw()]);
        Self {
            hands,
            camera,
            tilt: tilt_deg.to_radians(),
            error_rad: eyes.error_deg.to_radians(),
            drift,
        }
    }

    pub fn rest(&mut self) {
        self.hands.rest();
    }

    /// Manches et gaz pour viser `seen` en restant à `range_m`. Appelée à 1 kHz : ni attente ni
    /// allocation.
    pub fn steer(&mut self, s: &State, time_s: f64, seen: &Seen, range_m: f64) -> ([f64; 3], f64) {
        // Il prolonge ce qu'il a vu : tout droit, à la même vitesse.
        let there = seen.position + seen.velocity * (time_s - seen.at_s).max(0.0);
        let to = there - (s.position + s.attitude * self.camera);
        let far = to.length().max(0.5);
        let ahead = to.with_z(0.0).normalize_or(DVec3::X);
        let left = DVec3::Z.cross(ahead);
        let drift = |[hz, phase]: [f64; 2]| libm::sin(TAU * hz * time_s + phase);
        let [aside, above] = self.drift.map(drift);
        // Les deux erreurs réunies ne dépassent pas celle du niveau.
        let wander = (left * aside + DVec3::Z * above) * (self.error_rad / f64::sqrt(2.0));
        let sight = (to / far + wander).normalize_or(ahead);

        // Vers la cible, seule la hauteur agit ; de côté, l'inclinaison.
        let closing = s.velocity - seen.velocity;
        let pull = NEAR * (to.with_z(0.0).length() - range_m) - NEAR_DAMP * closing.dot(ahead);
        let pull = pull.clamp(-PULL_MOST, PULL_MOST);
        let slope = self.tilt - libm::atan2(pull, GRAVITY);
        let height = there.z - to.with_z(0.0).length() * libm::tan(slope);
        let climb = RISE * (height.max(LOWEST_M) - s.position.z) - RISE_DAMP * s.velocity.z;
        let aside = (-SIDE_DAMP * closing.dot(left)).clamp(-SIDE_MOST, SIDE_MOST);
        let lift = GRAVITY + climb.clamp(-0.5 * GRAVITY, GRAVITY);
        let force = DVec3::Z * lift + left * aside;

        // Le haut du drone fait un angle fixe avec l'axe de visée ; il reste à tourner autour.
        let (sin, cos) = libm::sincos(self.tilt);
        let side = (force - sight * force.dot(sight)).normalize_or(DVec3::Z);
        let (up, nose) = (sight * sin + side * cos, sight * cos - side * sin);
        let wanted = DQuat::from_mat3(&DMat3::from_cols(nose, up.cross(nose), up));
        let gap = s.attitude.inverse() * wanted;
        let gap = if gap.w < 0.0 { -gap } else { gap };
        // La ligne de visée tourne avec la cible : la suivre, et non la rattraper.
        let sweep = sight.cross(-closing) / far;
        let turn = TURN * gap.to_scaled_axis() + s.attitude.inverse() * sweep;
        let now = s.attitude * DVec3::Z;
        let push = lift / now.z.max(0.5);
        let throttle = self.hands.throttle(push, s.specific_force.z);
        (self.hands.sticks(turn), throttle)
    }
}
