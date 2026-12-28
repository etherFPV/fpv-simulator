//! Ce que tout pilote en mode Acro partage : une rotation et une poussée voulues donnent des manches.
use crate::rates::Rates;
use glam::DVec3;

const GRAVITY: f64 = 9.80665;
/// Moteurs presque au ralenti : la poussée ne descend plus, son écart ne s'accumule pas.
const IDLE: f64 = 0.3 * GRAVITY;
/// Correction de la poussée, à chaque pas de 1 ms.
const TRIM: f64 = 5e-3;

#[derive(Clone)]
pub struct Hands {
    /// Poussée par kilo et manche des gaz, croissants.
    throttle: Vec<[f64; 2]>,
    rates: Rates,
    /// Poussée ajoutée peu à peu : la table des gaz est faite sur place, pas en vol rapide.
    trim: f64,
}

impl Hands {
    /// `throttle` : voir [`crate::hover::table`].
    pub fn new(throttle: Vec<[f64; 2]>, rates: Rates) -> Self {
        Self {
            throttle,
            rates,
            trim: 0.0,
        }
    }

    pub fn rest(&mut self) {
        self.trim = 0.0;
    }

    /// Roulis, tangage et lacet qui donnent cette rotation, en radians par seconde dans le repère du
    /// drone.
    pub fn sticks(&self, turn: DVec3) -> [f64; 3] {
        let stick = |axis, rate: f64| {
            let share = rate / self.rates.requested(axis, 1.0);
            self.rates.stick(axis, share.clamp(-1.0, 1.0))
        };
        let [roll, pitch, left] = turn.to_array().map(f64::to_degrees);
        let yaw = if left == 0.0 { 0.0 } else { stick(2, -left) };
        [stick(0, roll), stick(1, pitch), yaw]
    }

    /// Gaz pour cette poussée par kilo ; `felt` : celle que le drone ressent maintenant.
    pub fn throttle(&mut self, push: f64, felt: f64) -> f64 {
        if push > IDLE {
            let trim = self.trim + TRIM * (push - felt);
            self.trim = trim.clamp(-GRAVITY, GRAVITY);
        }
        let push = push + self.trim;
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
