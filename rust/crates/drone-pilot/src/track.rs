//! Suivi d'un tracé au manche, en mode Acro : le vrai Betaflight et les vrais moteurs font le reste.
//! Le mode Angle s'arrête à 60° : il ne sait ni pousser vers le bas, ni freiner une plongée de côté.
use crate::player::Shake;
use crate::pursuit::FASTEST;
use crate::rates::Rates;
use drone_core::State;
use glam::DVec3;
use map_format::TracePoint;

/// Rappel vers le tracé, en 1/s², et vers la vitesse prévue, en 1/s ; rotation demandée par radian
/// d'écart, en 1/s. Réglés en vol sur `bando-freestyle-course`, `bando` et `anneau-10`.
const PULL: f64 = 20.0;
const DAMP: f64 = 7.0;
const TURN: f64 = 12.0;
/// Le drone vise la force moyenne des instants à venir : il a le temps de s'incliner, et ne se
/// retourne pas pour un besoin trop bref. Les moteurs, eux, répondent plus vite.
const LEAN_AHEAD_S: f64 = 0.15;
const PUSH_AHEAD_S: f64 = 0.06;
const GRAVITY: f64 = 9.80665;
/// Sous cette force voulue, la direction compte de moins en moins : elle peut s'inverser d'un coup.
const FAINT: f64 = 0.2 * GRAVITY;
/// Quand il corrige vers le bas, il tourne moins vite, jusqu'à cette part. Gaz au minimum, les
/// moteurs n'ont presque plus de force pour tourner : Betaflight en ajoute, le drone monte, et le
/// pilote visait le sol pour redescendre. La règle agit aussi en plongée, dès
/// qu'il est trop haut ou descend moins vite que prévu : le long de la tour de
/// `bando-freestyle-course`, 83 % du temps, et l'écart au tracé passe de 0,27 à 0,68 m au plus,
/// sans choc [mesuré, trois vols]. Valeur [supposé].
const WEAK_TURN: f64 = 0.2;
/// Moteurs presque au ralenti : la poussée ne descend plus, son écart ne s'accumule pas.
const IDLE: f64 = 0.3 * GRAVITY;
/// Correction de la poussée, à chaque pas de 1 ms.
const TRIM: f64 = 5e-3;
/// Part de la mesure de l'air gardée à chaque pas de 1 ms, soit 30 ms de retard. Une manœuvre
/// accélère les hélices, donc leur traînée ; prise sur l'instant, elle redresse la force voulue,
/// ce qui demande une manœuvre plus forte : le drone se retournait au sommet d'une bosse. [supposé]
const AIR: f64 = 1.0 / 30.0;

struct Step {
    at: DVec3,
    velocity: DVec3,
    /// Vers le centre du virage, en 1/m.
    curvature: DVec3,
    /// Accélération le long du tracé.
    along: DVec3,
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
    /// Poussée ajoutée peu à peu : la table des gaz est faite sur place, pas en vol rapide.
    trim: f64,
    /// Force de l'air de côté, lissée.
    air: DVec3,
    /// Part de la vitesse prévue, voir [`Track::set_pace`]. Rien : toute.
    pace: Option<f64>,
    /// Mains d'un joueur. Rien : parfaites.
    shake: Option<Shake>,
}

/// Arrivée depuis le départ, puis `laps` tours et un de plus pour finir lancé.
pub fn path(approach: &[TracePoint], lap: &[TracePoint], laps: usize) -> Vec<TracePoint> {
    // Le dernier point d'un tour est le premier du suivant.
    let turns = (0..=laps).flat_map(|_| lap.iter().skip(1));
    approach.iter().chain(turns).copied().collect()
}

impl Track {
    /// `points` : voir [`path`]. `throttle` : voir [`crate::hover::table`].
    pub fn new(points: &[TracePoint], pace: f64, throttle: Vec<[f64; 2]>, rates: Rates) -> Self {
        let mut time = 0.0;
        let mut steps: Vec<Step> = Vec::with_capacity(points.len());
        for (i, p) in points.iter().enumerate() {
            let after = points.get(i + 1).unwrap_or(p);
            let at = DVec3::from(p.position_m);
            let direction = DVec3::from(p.direction);
            let gap = at.distance(after.position_m.into());
            let speed = pace * p.speed_mps;
            let gain = pace * pace * (after.speed_mps.powi(2) - p.speed_mps.powi(2));
            let along = if gap > 0.0 { gain / (2.0 * gap) } else { 0.0 };
            steps.push(Step {
                at,
                // Jamais nulle : sinon, le drone ne partirait pas.
                velocity: direction * speed.max(0.5),
                curvature: p.curvature.into(),
                along: direction * along,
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
            air: DVec3::ZERO,
            pace: None,
            shake: None,
        }
    }

    /// Reprend le tracé du début.
    pub fn restart(&mut self) {
        (self.next, self.trim, self.air) = (0, 0.0, DVec3::ZERO);
    }

    pub fn shake(&mut self, shake: Shake) {
        self.shake = Some(shake);
    }

    /// Part de la vitesse prévue au départ, un peu plus d'un au plus. Le chemin ne change pas.
    pub fn set_pace(&mut self, pace: f64) {
        self.pace = Some(pace.clamp(0.05, FASTEST));
    }

    /// Reprend le tracé à cette distance de son début.
    pub fn seek(&mut self, along_m: f64) {
        let mut left = along_m;
        let gone = self.steps.windows(2).take_while(|w| {
            left -= w[0].at.distance(w[1].at);
            left >= 0.0
        });
        self.next = gone.count();
        (self.trim, self.air) = (0.0, DVec3::ZERO);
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
        let pace = self.pace.unwrap_or(1.0);
        let direction = here.velocity.normalize();
        let gap = here.at - s.position;
        let gap = (gap - direction * gap.dot(direction)).clamp_length_max(1.0);
        let back = PULL * gap + DAMP * (here.velocity * pace - s.velocity) + DVec3::Z * GRAVITY;

        let up = s.attitude * DVec3::Z;
        let felt = s.attitude * s.specific_force;
        // L'air donne déjà cette part de la force, ou s'y oppose.
        self.air += AIR * (felt - up * felt.dot(up) - self.air);
        let air = self.air;
        let speed2 = s.velocity.length_squared();
        let aim = self.planned(LEAN_AHEAD_S, speed2) + back - air;
        let force = self.planned(PUSH_AHEAD_S, speed2) + back - air;

        // Rotation la plus courte vers la force voulue, dans le repère du drone.
        let to = s.attitude.inverse() * aim.normalize_or(up);
        let axis = DVec3::Z.cross(to);
        let angle = libm::atan2(axis.length(), to.z);
        let sure = (aim.length() / FAINT).min(1.0);
        let sure = sure * ((back.z - air.z) / GRAVITY).clamp(WEAK_TURN, 1.0);
        let turn = axis.normalize_or(DVec3::Y) * (TURN * angle * sure).to_degrees();
        let stick = |axis, rate: f64| {
            let share = rate / rates.requested(axis, 1.0);
            rates.stick(axis, share.clamp(-1.0, 1.0))
        };
        let sticks = [stick(0, turn.x), stick(1, turn.y), 0.0];

        let push = force.dot(up).max(0.0);
        if push > IDLE {
            let trim = self.trim + TRIM * (push - s.specific_force.z);
            self.trim = trim.clamp(-GRAVITY, GRAVITY);
        }
        let throttle = self.throttle(push + self.trim);
        let Some([roll, pitch, lift]) = self.shake.as_mut().map(Shake::step) else {
            return (sticks, throttle);
        };
        let sticks = [sticks[0] + roll, sticks[1] + pitch, sticks[2]];
        (sticks, (throttle + lift).clamp(0.0, 1.0))
    }

    /// Accélération moyenne du tracé sur ces prochaines secondes, à la vitesse réelle.
    fn planned(&self, seconds: f64, speed2: f64) -> DVec3 {
        let pace = self.pace.unwrap_or(1.0);
        let steps = &self.steps[self.next..];
        // Plus lent, il voit moins loin dans le même temps.
        let end = steps[0].time + seconds * pace;
        let count = steps.partition_point(|k| k.time <= end);
        let sum: DVec3 = steps[..count]
            .iter()
            .map(|k| k.curvature * speed2 + k.along * (pace * pace))
            .sum();
        sum / count as f64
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
