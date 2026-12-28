//! Drone de tête d'une poursuite : une pose calculée le long du tracé, sans physique ni collision.
//! Fonction pure du temps écoulé depuis son départ : le nombre d'images n'y change rien.
use glam::{DMat3, DQuat, DVec3};

const GRAVITY: f64 = 9.80665;
/// Part de la vitesse possible en virage : le joueur garde de quoi le rattraper.
const TURN_SHARE: f64 = 0.7;
/// Changement de vitesse, en m/s² [Supposé].
const CHANGE: f64 = 4.0;
/// Durée sur laquelle l'attitude est lissée [Supposé].
const SMOOTH_S: f64 = 0.1;
const SMOOTH_SAMPLES: i32 = 5;
/// Tours de calcul au plus ; deux ou trois suffisent.
const PASSES: usize = 16;
/// Bornes larges : elles écartent un fichier absurde, dont le départ ne finirait pas [Supposé].
const MOST_MPS: f64 = 100.0;
const LEAST_LAP_M: f64 = 10.0;
/// Deux points plus proches n'en font qu'un.
const SAME_M: f64 = 1e-6;

/// Un point du tracé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub at: DVec3,
    /// Unitaire.
    pub direction: DVec3,
    /// Vers le centre du virage, en 1/m.
    pub curvature: DVec3,
}

/// Le chemin de la poursuite : l'approche depuis le départ, puis la boucle, sans fin.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    dots: Vec<Dot>,
    /// Distance de chaque point depuis le début de l'approche.
    along: Vec<f64>,
    /// Rang du premier point de la boucle ; le dernier est au même endroit.
    lap: usize,
}

impl Route {
    /// `None` : tracé trop court, ou nombre impossible.
    pub fn new(approach: &[Dot], lap: &[Dot]) -> Option<Self> {
        let fine = |d: &Dot| d.at.is_finite() && d.direction.is_finite() && d.curvature.is_finite();
        if !approach.iter().chain(lap).all(fine) {
            return None;
        }
        let first = lap.first()?;
        let mut dots: Vec<Dot> = Vec::with_capacity(approach.len() + lap.len());
        let add = |d: &Dot, dots: &mut Vec<Dot>| {
            if dots.last().is_none_or(|l| l.at.distance(d.at) > SAME_M) {
                dots.push(*d);
            }
        };
        for d in approach.iter().filter(|d| d.at.distance(first.at) > SAME_M) {
            add(d, &mut dots);
        }
        let start = dots.len();
        for d in lap {
            add(d, &mut dots);
        }
        if dots.len() < start + 3 {
            return None;
        }
        let mut along = vec![0.0; dots.len()];
        for i in 1..dots.len() {
            along[i] = along[i - 1] + dots[i - 1].at.distance(dots[i].at);
        }
        Some(Self {
            dots,
            along,
            lap: start,
        })
    }

    /// L'approche et la boucle, telles que [`Route::new`] les relit.
    pub fn parts(&self) -> (&[Dot], &[Dot]) {
        self.dots.split_at(self.lap)
    }

    /// Longueur de l'approche : la boucle commence là.
    pub fn approach_m(&self) -> f64 {
        self.along[self.lap]
    }

    pub fn lap_m(&self) -> f64 {
        self.along[self.along.len() - 1] - self.approach_m()
    }

    /// Ramène une distance, tours compris, au premier tour.
    fn folded(&self, along: f64) -> f64 {
        let (first, lap) = (self.approach_m(), self.lap_m());
        if along < first + lap {
            return along.max(0.0);
        }
        first + (along - first) % lap
    }

    /// Rang du point qui commence le segment, et part de ce segment déjà faite.
    fn segment(&self, along: f64) -> (usize, f64) {
        let s = self.folded(along);
        let k = self.along.partition_point(|a| *a <= s);
        let k = k.clamp(1, self.along.len() - 1) - 1;
        let length = self.along[k + 1] - self.along[k];
        (k, ((s - self.along[k]) / length).clamp(0.0, 1.0))
    }

    /// Le tracé à cette distance de son début, tours compris.
    pub fn dot(&self, along: f64) -> Dot {
        let (k, t) = self.segment(along);
        let (a, b) = (&self.dots[k], &self.dots[k + 1]);
        Dot {
            at: a.at.lerp(b.at, t),
            direction: a.direction.lerp(b.direction, t).normalize_or(a.direction),
            curvature: a.curvature.lerp(b.curvature, t),
        }
    }
}

/// Vitesse la plus grande dans ce virage quand le pilote ressent `felt_g` au plus.
fn turn_limit(curvature: DVec3, felt_g: f64) -> f64 {
    let bend2 = curvature.length_squared();
    if bend2 < 1e-12 {
        return f64::INFINITY;
    }
    // |v²·κ + g·z| = f·g, une équation du second degré en v².
    let up = GRAVITY * curvature.z;
    let room = bend2 * (felt_g * felt_g - 1.0) * GRAVITY * GRAVITY;
    ((up * up + room).sqrt() - up).max(0.0).sqrt() / bend2.sqrt()
}

/// Un instant prévu du drone de tête.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    along: f64,
    time_s: f64,
    speed: f64,
}

/// Où il est, sa vitesse et son changement de vitesse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Depuis le début du tracé, tours compris.
    pub along_m: f64,
    pub speed_mps: f64,
    pub change_mps2: f64,
}

/// Entre deux marques, la vitesse change régulièrement.
fn read(marks: &[Mark], time_s: f64) -> Motion {
    let k = marks.partition_point(|m| m.time_s <= time_s);
    let k = k.clamp(1, marks.len() - 1);
    let (a, b) = (&marks[k - 1], &marks[k]);
    let span = b.time_s - a.time_s;
    let change = (b.speed - a.speed) / span;
    let t = (time_s - a.time_s).clamp(0.0, span);
    Motion {
        along_m: a.along + t * (a.speed + 0.5 * change * t),
        speed_mps: a.speed + change * t,
        change_mps2: change,
    }
}

/// Passe d'une suite de vitesses à des instants.
fn timed(along: &[f64], speeds: &[f64]) -> Vec<Mark> {
    let mut time_s = 0.0;
    let mut marks = Vec::with_capacity(along.len());
    for i in 0..along.len() {
        if i > 0 {
            time_s += 2.0 * (along[i] - along[i - 1]) / (speeds[i - 1] + speeds[i]);
        }
        marks.push(Mark {
            along: along[i],
            time_s,
            speed: speeds[i],
        });
    }
    marks
}

/// Drone de tête sur un tracé, à une vitesse choisie. Tout est calculé d'avance.
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    route: Route,
    /// Vol lancé : tout le tracé, une fois.
    steady: Vec<Mark>,
    /// Pour chaque place de départ : de l'arrêt jusqu'au vol lancé.
    starts: Vec<Vec<Mark>>,
}

impl Lead {
    /// `from` : ses places de départ, en mètres depuis le début du tracé. `None` : valeur
    /// impossible.
    pub fn new(route: Route, speed_mps: f64, felt_g: f64, from: &[f64]) -> Option<Self> {
        let sound = speed_mps > 0.0
            && speed_mps <= MOST_MPS
            && felt_g > 1.0
            && felt_g.is_finite()
            && route.lap_m() >= LEAST_LAP_M;
        if !sound || !from.iter().all(|s| s.is_finite() && *s >= 0.0) {
            return None;
        }
        let along = &route.along;
        let cap = |d: &Dot| speed_mps.min(TURN_SHARE * turn_limit(d.curvature, felt_g));
        let mut speeds: Vec<f64> = route.dots.iter().map(cap).collect();
        // Il freine avant le virage, et accélère après. Plusieurs fois : la boucle n'a pas de bout.
        let last = speeds.len() - 1;
        let eased = |from: f64, gap: f64| (from * from + 2.0 * CHANGE * gap).sqrt();
        for _ in 0..PASSES {
            let before = speeds.clone();
            let joined = speeds[last].min(speeds[route.lap]);
            (speeds[last], speeds[route.lap]) = (joined, joined);
            for i in (0..last).rev() {
                let gap = along[i + 1] - along[i];
                speeds[i] = speeds[i].min(eased(speeds[i + 1], gap));
            }
            for i in 1..=last {
                let gap = along[i] - along[i - 1];
                speeds[i] = speeds[i].min(eased(speeds[i - 1], gap));
            }
            if speeds == before {
                break;
            }
        }
        // Un virage impossible l'arrêterait pour toujours.
        if !speeds.iter().all(|v| *v > 0.1) {
            return None;
        }
        let steady = timed(along, &speeds);
        let mut lead = Self {
            route,
            steady,
            starts: vec![],
        };
        lead.starts = from.iter().map(|s| lead.start(*s)).collect();
        Some(lead)
    }

    /// De l'arrêt à cette place jusqu'à la vitesse prévue. Les distances comptent les tours.
    fn start(&self, from: f64) -> Vec<Mark> {
        let (mut along, mut speeds) = (vec![from], vec![0.0]);
        let (first, lap) = (self.route.approach_m(), self.route.lap_m());
        let turns = ((from - first) / lap).floor().max(0.0);
        let mut k = self.route.segment(from).0 + 1;
        let mut shift = turns * lap;
        loop {
            let m = &self.steady[k];
            let at = m.along + shift;
            if at > along[along.len() - 1] {
                let speed = (2.0 * CHANGE * (at - from)).sqrt();
                along.push(at);
                speeds.push(speed.min(m.speed));
                if speed >= m.speed {
                    return timed(&along, &speeds);
                }
            }
            k += 1;
            if k == self.steady.len() {
                (k, shift) = (self.route.lap + 1, shift + lap);
            }
        }
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    /// Temps mis pour atteindre sa première vitesse prévue.
    pub fn launch_s(&self, start: usize) -> f64 {
        let marks = &self.starts[start];
        marks[marks.len() - 1].time_s
    }

    /// `time_s` depuis son départ ; avant, il attend.
    pub fn motion(&self, start: usize, time_s: f64) -> Motion {
        let marks = &self.starts[start];
        if time_s <= 0.0 {
            return Motion {
                along_m: marks[0].along,
                speed_mps: 0.0,
                change_mps2: 0.0,
            };
        }
        let launched = marks[marks.len() - 1];
        if time_s < launched.time_s {
            return read(marks, time_s);
        }
        // Vol lancé : le même instant à chaque tour.
        let lap_m = self.route.lap_m();
        let end = self.steady[self.steady.len() - 1];
        let lap_s = end.time_s - self.steady[self.route.lap].time_s;
        let folded = self.route.folded(launched.along);
        let mut turns = ((launched.along - folded) / lap_m).round();
        let from = self.steady.partition_point(|m| m.along < folded - SAME_M);
        let mut clock = self.steady[from].time_s + time_s - launched.time_s;
        let over = ((clock - end.time_s) / lap_s).floor() + 1.0;
        if over > 0.0 {
            clock -= over * lap_s;
            turns += over;
        }
        let mut m = read(&self.steady, clock);
        m.along_m += turns * lap_m;
        m
    }

    /// Place et attitude, `time_s` après son départ.
    pub fn pose(&self, start: usize, time_s: f64) -> (DVec3, DQuat) {
        let (mut push, mut ahead) = (DVec3::ZERO, DVec3::ZERO);
        for k in 0..SMOOTH_SAMPLES {
            let shift = f64::from(k) / f64::from(SMOOTH_SAMPLES - 1) - 0.5;
            let m = self.motion(start, time_s + SMOOTH_S * shift);
            let d = self.route.dot(m.along_m);
            push += d.direction * m.change_mps2 + d.curvature * (m.speed_mps * m.speed_mps);
            ahead += d.direction;
        }
        // Un quadrimoteur pousse vers son haut : il se penche dans le virage.
        let up = push / f64::from(SMOOTH_SAMPLES) + DVec3::Z * GRAVITY;
        let up = up.normalize_or(DVec3::Z);
        let side = up.cross(ahead);
        let left = side.normalize_or(up.any_orthonormal_vector());
        let turn = DQuat::from_mat3(&DMat3::from_cols(left.cross(up), left, up));
        let at = self.route.dot(self.motion(start, time_s).along_m).at;
        (at, turn.normalize())
    }
}
