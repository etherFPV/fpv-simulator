//! Suivi d'un tracé au manche, en mode Angle : le vrai Betaflight et les vrais moteurs font le reste.
use crate::rates::Rates;
use drone_core::State;
use glam::{DVec3, dvec3};
use map_check::Line;

/// Rappel vers le tracé, en 1/s², et vers la vitesse prévue, en 1/s : réglés pour ne pas osciller.
const PULL: f64 = 6.0;
const DAMP: f64 = 3.5;
/// Le drone met ce temps à s'incliner : la consigne prend cette avance.
const LEAD_S: f64 = 0.1;
/// Inclinaison la plus forte demandée ; Betaflight s'arrête à 60°, réglage d'usine.
const LEAN_DEG: f64 = 55.0;
const ANGLE_LIMIT_DEG: f64 = 60.0;
const GRAVITY: f64 = 9.80665;

struct Step {
    at: DVec3,
    velocity: DVec3,
    accel: DVec3,
    time: f64,
}

/// Le chemin à suivre, et la commande des gaz du drone.
#[derive(Default)]
pub struct Track {
    steps: Vec<Step>,
    /// Point du tracé le plus proche ; n'avance que vers la fin.
    next: usize,
    /// Poussée par kilo et manche des gaz, croissants.
    throttle: Vec<[f64; 2]>,
    rates: Option<Rates>,
    trim: f64,
}

impl Track {
    /// Arrivée depuis le départ, puis `laps` tours et un de plus pour finir lancé.
    pub fn new(line: &Line, laps: usize, pace: f64, throttle: Vec<[f64; 2]>, rates: Rates) -> Self {
        let lap = || line.points.iter().skip(1);
        let points = line
            .approach
            .iter()
            .chain((0..=laps).flat_map(|_| lap()))
            .collect::<Vec<_>>();
        let mut time = 0.0;
        let mut steps: Vec<Step> = Vec::with_capacity(points.len());
        for (i, p) in points.iter().enumerate() {
            let after = points.get(i + 1).unwrap_or(p);
            let gap = after.position_m.distance(p.position_m);
            let speed = pace * p.speed_mps;
            let gain = pace * pace * (after.speed_mps.powi(2) - p.speed_mps.powi(2));
            let along = if gap > 0.0 { gain / (2.0 * gap) } else { 0.0 };
            steps.push(Step {
                at: p.position_m,
                // Jamais nulle : sinon, le drone ne partirait pas.
                velocity: p.direction * speed.max(0.5),
                accel: p.curvature * speed * speed + p.direction * along,
                time,
            });
            time += gap / (0.5 * pace * (p.speed_mps + after.speed_mps)).max(0.5);
        }
        Self {
            steps,
            next: 0,
            throttle,
            rates: Some(rates),
            trim: 0.0,
        }
    }

    /// Manches et gaz. Appelée à 1 kHz : ni attente ni allocation.
    pub fn steer(&mut self, s: &State) -> ([f64; 3], f64) {
        let Some(rates) = self.rates.as_ref().filter(|_| !self.steps.is_empty()) else {
            return ([0.0; 3], 0.0);
        };
        let last = self.steps.len() - 1;
        let far = |i: usize| self.steps[i].at.distance_squared(s.position);
        while self.next < last && far(self.next + 1) <= far(self.next) {
            self.next += 1;
        }
        let here = &self.steps[self.next];
        let mut ahead = self.next;
        while ahead < last && self.steps[ahead].time < here.time + LEAD_S {
            ahead += 1;
        }
        let direction = here.velocity.normalize();
        let gap = here.at - s.position;
        let gap = (gap - direction * gap.dot(direction)).clamp_length_max(1.0);
        let accel = self.steps[ahead].accel + PULL * gap + DAMP * (here.velocity - s.velocity);

        // Force voulue par kilo, limitée à l'inclinaison permise.
        let up = (accel.z + GRAVITY).max(0.3 * GRAVITY);
        let most = up * libm::tan(LEAN_DEG.to_radians());
        let flat = dvec3(accel.x, accel.y, 0.0).clamp_length_max(most);
        let force = flat + DVec3::Z * up;

        let forward = s.attitude * DVec3::X;
        let nose = dvec3(forward.x, forward.y, 0.0).normalize_or(DVec3::X);
        let right = nose.cross(DVec3::Z);
        let roll = libm::asin(force.dot(right) / force.length());
        let pitch = libm::atan2(force.dot(nose), up);
        let stick = |axis, angle: f64| rates.stick(axis, angle.to_degrees() / ANGLE_LIMIT_DEG);

        // Ce que les moteurs doivent donner vers le haut du drone, penché comme il l'est.
        self.trim = (self.trim + 1e-3 * (gap.z + 0.3 * (here.velocity.z - s.velocity.z)))
            .clamp(-0.3 * GRAVITY, 0.3 * GRAVITY);
        let push = force.dot(s.attitude * DVec3::Z) + self.trim;
        ([stick(0, roll), stick(1, pitch), 0.0], self.throttle(push))
    }

    fn throttle(&self, push: f64) -> f64 {
        let k = self.throttle.partition_point(|t| t[0] < push);
        match (
            k.checked_sub(1).map(|k| &self.throttle[k]),
            self.throttle.get(k),
        ) {
            (Some([a, x]), Some([b, y])) => x + (y - x) * (push - a) / (b - a),
            (None, Some([_, x])) | (Some([_, x]), None) => *x,
            (None, None) => 0.0,
        }
    }
}
