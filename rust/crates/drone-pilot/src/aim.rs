//! Viser un drone en mode Acro. La caméra est fixée au châssis : viser impose le nez et
//! l'inclinaison, donc la poussée de côté. Le pilote choisit alors sa hauteur : sous la cible, de
//! l'angle de sa caméra, il vise en restant sur place ; plus haut, il avance ; plus bas, il recule.
use crate::hands::Hands;
use crate::sight::{Camera, Seen};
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
/// Un pas de la boucle de vol.
const STEP_S: f64 = 1e-3;
/// Périodes des erreurs de visée : lentes, comme celles d'une main [supposé].
const DRIFT_HZ: [f64; 2] = [0.1, 0.4];

/// Aller quelque part : rappel vers la vitesse voulue, en 1/s, et accélération au plus [supposé].
/// Avec `ARRIVE`, le drone s'arrête sans dépasser.
const GO_DAMP: f64 = 4.0;
const GO_MOST: f64 = 8.0;
const ARRIVE: f64 = 1.0;
/// Le nez tourne vers l'endroit regardé, au plus à cette vitesse [supposé].
const LOOK_RPS: f64 = 3.0;

/// Défauts d'un adversaire de duel. Ils touchent ce qu'il voit et son regard, jamais la stabilisation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eyes {
    /// Entre voir et agir. Des pilotes expérimentés mettent 0,22 s en moyenne (Pfeiffer et
    /// Scaramuzza, 2021, arXiv 2103.04672). Le reste est [supposé].
    pub delay_s: f64,
    /// Erreur de visée, lente, au plus.
    pub error_deg: f64,
    /// Son regard rattrape cette part de l'écart par seconde.
    pub follow: f64,
    /// Et ne tourne pas plus vite que cela.
    pub turn_dps: f64,
    /// Part du mouvement de la cible qu'il anticipe.
    pub lead: f64,
}

impl Eyes {
    pub fn named(name: &str) -> Option<Self> {
        let (delay_s, error_deg, follow, turn_dps, lead) = match name {
            "debutant" => (0.5, 4.0, 1.5, 45.0, 0.3),
            "moyen" => (0.35, 2.5, 2.5, 90.0, 0.6),
            "bon" => (0.25, 1.0, 4.0, 150.0, 0.8),
            _ => return None,
        };
        Some(Self {
            delay_s,
            error_deg,
            follow,
            turn_dps,
            lead,
        })
    }
}

pub struct Gaze {
    hands: Hands,
    camera: Camera,
    eyes: Eyes,
    /// Où il regarde, sans son erreur. Rien : il commence à viser.
    sight: Option<DVec3>,
    /// Fréquence et phase, de côté puis en hauteur.
    drift: [[f64; 2]; 2],
}

impl Gaze {
    /// Même graine, même erreur.
    pub fn new(hands: Hands, camera: Camera, eyes: Eyes, seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut draw = || f64::from(rng.next_u32()) / f64::from(u32::MAX);
        let [slow, fast] = DRIFT_HZ;
        let drift = [(); 2].map(|()| [slow + (fast - slow) * draw(), TAU * draw()]);
        Self {
            hands,
            camera,
            eyes,
            sight: None,
            drift,
        }
    }

    /// Au sol : oublie la correction des gaz.
    pub fn rest(&mut self) {
        self.hands.rest();
        self.sight = None;
    }

    /// Commence à viser : son regard part d'où est tourné le drone.
    pub fn look_again(&mut self) {
        self.sight = None;
    }

    /// Tourne le regard vers `wanted` pendant un pas de 1 ms ; rend la rotation faite, en rad/s.
    fn follow(&mut self, now: DVec3, wanted: DVec3) -> (DVec3, DVec3) {
        let sight = *self.sight.get_or_insert(now);
        let gap = DQuat::from_rotation_arc(sight, wanted).to_scaled_axis();
        let most = self.eyes.turn_dps.to_radians();
        let turn = (gap * self.eyes.follow).clamp_length_max(most);
        let next = (DQuat::from_scaled_axis(turn * STEP_S) * sight).normalize();
        self.sight = Some(next);
        (next, turn)
    }

    /// Manches et gaz pour viser `seen` en restant à `range_m`, jamais sous `floor_m`. Appelée à
    /// 1 kHz : ni attente ni allocation.
    pub fn steer(
        &mut self,
        s: &State,
        time_s: f64,
        seen: &Seen,
        range_m: f64,
        floor_m: f64,
    ) -> ([f64; 3], f64) {
        // Il n'anticipe qu'en partie : sa réaction, puis le temps que son regard met à suivre.
        // S'il se déplace avec la cible, son regard n'a rien à rattraper.
        let late = (time_s - seen.at_s).clamp(0.0, self.eyes.delay_s);
        let slide = (seen.velocity - s.velocity) / self.eyes.follow;
        let there = seen.position + (seen.velocity * late + slide) * self.eyes.lead;
        let to = there - (s.position + s.attitude * self.camera.place);
        let (up_sin, up_cos) = libm::sincos(self.camera.tilt);
        let axis = s.attitude * DVec3::new(up_cos, 0.0, up_sin);
        let (gaze, sweep) = self.follow(axis, to.normalize_or(axis));
        let ahead = gaze.with_z(0.0).normalize_or(DVec3::X);
        let left = DVec3::Z.cross(ahead);
        let drift = |[hz, phase]: [f64; 2]| libm::sin(TAU * hz * time_s + phase);
        let [aside, above] = self.drift.map(drift);
        // Les deux erreurs réunies ne dépassent pas celle du niveau.
        let error = self.eyes.error_deg.to_radians() / f64::sqrt(2.0);
        let sight = (gaze + (left * aside + DVec3::Z * above) * error).normalize_or(ahead);

        // Vers la cible, seule la hauteur agit ; de côté, l'inclinaison.
        let closing = s.velocity - seen.velocity;
        let far = to.with_z(0.0).length();
        let pull = NEAR * (far - range_m) - NEAR_DAMP * closing.dot(ahead);
        let pull = pull.clamp(-PULL_MOST, PULL_MOST);
        let slope = self.camera.tilt - libm::atan2(pull, GRAVITY);
        let height = there.z - far * libm::tan(slope);
        let climb = RISE * (height.max(floor_m) - s.position.z) - RISE_DAMP * s.velocity.z;
        let aside = (-SIDE_DAMP * closing.dot(left)).clamp(-SIDE_MOST, SIDE_MOST);
        let lift = GRAVITY + climb.clamp(-0.5 * GRAVITY, GRAVITY);
        let force = DVec3::Z * lift + left * aside;

        // Le haut du drone fait un angle fixe avec l'axe de visée ; il reste à tourner autour.
        let side = (force - sight * force.dot(sight)).normalize_or(DVec3::Z);
        let (up, nose) = (
            sight * up_sin + side * up_cos,
            sight * up_cos - side * up_sin,
        );
        // Le regard tourne : le suivre, et non le rattraper.
        self.turn(s, up, nose, sweep, lift)
    }

    /// Manches et gaz pour aller à `to`, au plus à `pace_mps`, et s'y arrêter en regardant `look`.
    pub fn go(&mut self, s: &State, to: DVec3, pace_mps: f64, look: DVec3) -> ([f64; 3], f64) {
        let wanted = (ARRIVE * (to - s.position)).clamp_length_max(pace_mps);
        let push = (GO_DAMP * (wanted - s.velocity)).clamp_length_max(GO_MOST);
        let force = DVec3::Z * GRAVITY + push;
        let up = force.normalize_or(DVec3::Z);
        let now = (s.attitude * DVec3::X).with_z(0.0).normalize_or(DVec3::X);
        let ahead = (look - s.position).with_z(0.0).normalize_or(now);
        // Le nez tourne d'un peu à la fois : la poussée reste où il faut.
        let gap = libm::atan2(now.cross(ahead).z, now.dot(ahead));
        let step = gap.clamp(-LOOK_RPS / TURN, LOOK_RPS / TURN);
        let ahead = DQuat::from_rotation_z(step) * now;
        let nose = (ahead - up * ahead.dot(up)).normalize_or(now);
        self.turn(s, up, nose, DVec3::ZERO, force.z)
    }

    /// Met le drone dans cette attitude, qui tourne déjà de `sweep`, avec cette force vers le haut.
    fn turn(
        &mut self,
        s: &State,
        up: DVec3,
        nose: DVec3,
        sweep: DVec3,
        lift: f64,
    ) -> ([f64; 3], f64) {
        let wanted = DQuat::from_mat3(&DMat3::from_cols(nose, up.cross(nose), up));
        let gap = s.attitude.inverse() * wanted;
        let gap = if gap.w < 0.0 { -gap } else { gap };
        let turn = TURN * gap.to_scaled_axis() + s.attitude.inverse() * sweep;
        let push = lift / (s.attitude * DVec3::Z).z.max(0.5);
        let throttle = self.hands.throttle(push, s.specific_force.z);
        (self.hands.sticks(turn), throttle)
    }
}
