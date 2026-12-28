//! Mesures d'une étape de leçon, et suivi de leurs conditions.
use crate::lesson::{AXES, Condition, LessonZone, Measure, Shape};
use arrayvec::ArrayVec;
use glam::{DQuat, DVec3};

/// En contact : une impulsion depuis moins de tant de pas [Supposé].
const CONTACT_STEPS: u32 = 20;
/// Posé : sous cette vitesse, en contact, pendant tant de pas.
const LANDED_MPS: f64 = 0.1;
const LANDED_STEPS: u32 = 500;
/// Inversion des gaz : changement de sens de plus de 5 % de la course, compté sur 2 s [Supposé].
const REVERSAL: f64 = 0.05;
const WINDOW_STEPS: u32 = 2_000;
const WINDOW_S: f64 = 2.0;

/// Le drone à la fin d'un pas.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sight {
    /// Depuis le départ.
    pub position: DVec3,
    pub velocity: DVec3,
    pub attitude: DQuat,
    pub sticks: Option<[f64; 4]>,
    /// Pas de suite sans contact.
    pub free_steps: u32,
}

impl Sight {
    fn touches(&self) -> bool {
        self.free_steps < CONTACT_STEPS
    }
}

/// Plan d'un portique attendu, coupé dans le bon sens. Vu du pilote.
#[derive(Clone, Copy)]
pub(crate) struct Crossed {
    pub inside: bool,
    /// Du bord du drone à celui de l'ouverture. `None` : drapeau ou haie.
    pub margin_m: Option<f64>,
    pub left_m: f64,
    pub up_m: f64,
}

pub(crate) struct Meter {
    now: Sight,
    path_m: f64,
    passed: u32,
    margin_m: Option<f64>,
    last_gate: Option<Crossed>,
    touchdown_mps: Option<f64>,
    still_steps: u32,
    throttle: Throttle,
}

impl Meter {
    /// Une étape commence : tout repart de ce que l'on voit.
    pub fn new(now: Sight) -> Self {
        Self {
            now,
            path_m: 0.0,
            passed: 0,
            margin_m: None,
            last_gate: None,
            touchdown_mps: None,
            still_steps: 0,
            throttle: Throttle::default(),
        }
    }

    pub fn restart(&mut self) {
        *self = Self::new(self.now);
    }

    pub fn see(&mut self, s: Sight, gates: &[Crossed]) {
        let before = std::mem::replace(&mut self.now, s);
        self.path_m += s.position.distance(before.position);
        for g in gates {
            self.passed += u32::from(g.inside);
            self.last_gate = Some(*g);
            if let Some(m) = g.margin_m {
                self.margin_m = Some(self.margin_m.map_or(m, |old| old.min(m)));
            }
        }
        if s.touches() && !before.touches() {
            // Le contact change déjà la vitesse de ce pas : celle d'avant compte.
            let down = (-before.velocity.z).max(0.0);
            self.touchdown_mps = Some(self.touchdown_mps.map_or(down, |old| old.max(down)));
        }
        let still = s.touches() && s.velocity.length() < LANDED_MPS;
        self.still_steps = if still { self.still_steps + 1 } else { 0 };
        self.throttle.see(s.sticks.map(|s| (s[2] + 1.0) / 2.0));
    }

    /// `None` : rien à mesurer encore. Une mesure sans borne vaut 1 quand elle est vraie.
    fn value(&self, rule: &Rule, zones: &[LessonZone]) -> Option<f64> {
        let s = &self.now;
        let from_zone = || s.position - zones[rule.target].center_m;
        let yes = |on: bool| on.then_some(1.0);
        match rule.measure {
            Measure::Inside => yes(match zones[rule.target].shape {
                Shape::Sphere { radius_m } => from_zone().length() <= radius_m,
                Shape::Box { half_m } => from_zone().abs().cmple(half_m).all(),
            }),
            Measure::DistanceM => Some(from_zone().length()),
            Measure::HeightM => Some(s.position.z),
            Measure::SpeedMps => Some(s.velocity.length()),
            Measure::VerticalSpeedMps => Some(s.velocity.z),
            Measure::TiltDeg => {
                let up = s.attitude * DVec3::Z;
                Some(up.x.hypot(up.y).atan2(up.z).to_degrees())
            }
            Measure::PathM => Some(self.path_m),
            Measure::GatesPassed => Some(f64::from(self.passed)),
            Measure::GateMarginM => self.margin_m,
            Measure::GateOffsetUpM => self.last_gate.map(|g| g.up_m),
            Measure::GateOffsetSideM => self.last_gate.map(|g| g.left_m),
            Measure::TouchdownSpeedMps => self.touchdown_mps,
            Measure::ThrottleReversalsPerS => Some(self.throttle.per_s()),
            Measure::AxisMoved => s.sticks.map(|s| s[rule.target]),
            Measure::Landed => yes(self.still_steps >= LANDED_STEPS),
        }
    }
}

/// Changements de sens des gaz, de 0 à 1.
#[derive(Default)]
struct Throttle {
    /// Extrêmes depuis le dernier changement de sens.
    range: Option<(f64, f64)>,
    rising: Option<bool>,
    step: u32,
    /// Pas de chaque changement. Plein à 32 par seconde : bien au-delà d'une main.
    turns: ArrayVec<u32, 64>,
}

impl Throttle {
    fn see(&mut self, x: Option<f64>) {
        self.step += 1;
        let step = self.step;
        self.turns.retain(|at| step - *at < WINDOW_STEPS);
        let Some(x) = x else { return };
        let (low, high) = self.range.map_or((x, x), |(l, h)| (l.min(x), h.max(x)));
        self.range = Some((low, high));
        let rising = if x - low > REVERSAL && self.rising != Some(true) {
            true
        } else if high - x > REVERSAL && self.rising != Some(false) {
            false
        } else {
            return;
        };
        if self.rising.replace(rising).is_some() {
            if self.turns.is_full() {
                self.turns.remove(0);
            }
            self.turns.push(step);
        }
        self.range = Some((x, x));
    }

    fn per_s(&self) -> f64 {
        self.turns.len() as f64 / WINDOW_S
    }
}

/// Une condition, prête à suivre un vol.
pub(crate) struct Rule {
    measure: Measure,
    /// Rang de la zone ou du manche.
    target: usize,
    min: f64,
    max: f64,
    /// Pas de suite où elle doit être vraie, puis où elle l'a été.
    needed: u32,
    held: u32,
}

impl Rule {
    /// `c` et `zones` viennent d'une leçon contrôlée.
    pub fn new(c: &Condition, zones: &[LessonZone]) -> Self {
        let name = c.target.as_deref();
        let target = match c.measure {
            Measure::AxisMoved => AXES.iter().position(|a| Some(*a) == name),
            _ => zones.iter().position(|z| Some(&*z.id) == name),
        };
        Self {
            measure: c.measure,
            target: target.unwrap_or(0),
            min: c.min.unwrap_or(f64::NEG_INFINITY),
            max: c.max.unwrap_or(f64::INFINITY),
            needed: ((c.for_s * 1e3).round() as u32).max(1),
            held: 0,
        }
    }

    pub fn restart(&mut self) {
        self.held = 0;
    }

    pub fn see(&mut self, meter: &Meter, zones: &[LessonZone]) -> bool {
        let value = meter.value(self, zones);
        let on = value.is_some_and(|v| (self.min..=self.max).contains(&v));
        self.held = if on { self.held.saturating_add(1) } else { 0 };
        self.held >= self.needed
    }
}
