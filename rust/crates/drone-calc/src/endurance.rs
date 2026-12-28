//! Régime établi et autonomie.
use crate::drive::{RHO_REF, settle, settle_at};
use drone_params::DroneParams;
use drone_power::{Air, loads};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::cell::OnceCell;
use std::f64::consts::PI;

pub(crate) const G: f64 = 9.80665;
/// Part de la capacité utilisée quand le vol s'arrête.
const USED: f64 = 0.8;
/// Tension d'un élément, sans la chute immédiate, qui arrête le vol.
const LOW_CELL_V: f64 = 3.3;
const DRAWS: usize = 256;
const STEP_S: f64 = 0.5;

/// Cinquième, cinquantième et quatre-vingt-quinzième centiles, en secondes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub p05: f64,
    pub p50: f64,
    pub p95: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steady {
    /// De 0 à 1, celle du moteur le plus sollicité.
    pub command: f64,
    /// Régime de ce moteur.
    pub omega: f64,
    pub bus_a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Hover,
    Cruise,
    Freestyle,
    Race,
}

impl Profile {
    pub const ALL: [Self; 4] = [Self::Hover, Self::Cruise, Self::Freestyle, Self::Race];

    /// Part du temps, puis poussée divisée par le poids.
    pub fn table(self) -> &'static [(f64, f64)] {
        match self {
            Self::Hover => &[(1.0, 1.0)],
            // [Supposé]
            Self::Cruise => &[(0.7, 1.05), (0.3, 1.3)],
            // Figures : chutes, reprises et quelques pleins gaz. [Supposé]
            Self::Freestyle => &[(0.3, 0.3), (0.35, 1.0), (0.25, 1.8), (0.1, 3.5)],
            // [Mesuré] Accéléromètre, filtre de 5 Hz : vols pilotés 13, 14, 17 et 18 du circuit
            // de course, tous de calage. Huit parts égales du temps, moyenne des quatre vols.
            // Bosello et al., « Race Against the Machine », IEEE RA-L 2024, CC BY 4.0.
            Self::Race => &[
                (0.125, 0.94),
                (0.125, 1.45),
                (0.125, 1.82),
                (0.125, 2.31),
                (0.125, 3.08),
                (0.125, 3.78),
                (0.125, 4.32),
                (0.125, 4.98),
            ],
        }
    }

    /// Écart de puissance d'un pilote à l'autre. [Supposé]
    fn sigma(self) -> f64 {
        match self {
            Self::Hover => 0.0,
            Self::Cruise => 0.15,
            Self::Freestyle | Self::Race => 0.2,
        }
    }
}

/// Un moteur qui porte `thrust` : régime, courant et tension demandée.
fn motor_at(p: &DroneParams, rotor: usize, air: &Air, thrust: f64) -> (f64, f64, f64) {
    let r = &p.rotors[rotor];
    let mut omega = 1000.0;
    // Poussée presque proportionnelle au carré du régime : converge en deux ou trois tours.
    for _ in 0..20 {
        let ratio = thrust / loads(&r.prop, air, omega, [0.0; 3]).thrust;
        omega *= ratio.sqrt();
        if (ratio - 1.0).abs() < 1e-12 {
            break;
        }
    }
    let k = 1.0 / r.motor.kv_rad_s_v;
    let current = r.motor.i0_a + loads(&r.prop, air, omega, [0.0; 3]).torque / k;
    (omega, current, omega * k + r.motor.r_eff_ohm * current)
}

/// Puissance prise à la batterie pour une poussée répartie également.
fn power(p: &DroneParams, air: &Air, thrust: f64) -> f64 {
    let one = |i| {
        let (_, current, volt) = motor_at(p, i, air, thrust / 4.0);
        current * volt
    };
    p.battery.electronics_w + (0..4).map(one).sum::<f64>()
}

/// Tension sous une puissance constante, derrière une résistance.
fn bus_volt(source: f64, r: f64, power: f64) -> Option<f64> {
    let square = source * source - 4.0 * r * power;
    (square >= 0.0).then(|| 0.5 * (source + square.sqrt()))
}

/// Poussée totale `thrust` tenue immobile, chute lente de tension établie. `None` : impossible.
pub fn steady(p: &DroneParams, air: &Air, thrust_n: f64, soc: f64) -> Option<Steady> {
    let source = f64::from(p.battery.cells) * p.ocv.at(soc);
    let power = power(p, air, thrust_n);
    let vb = bus_volt(source, p.battery.r0_ohm + p.battery.r1_ohm, power)?;
    let mut most = (0.0, 0.0);
    for i in 0..4 {
        let (omega, current, volt) = motor_at(p, i, air, thrust_n / 4.0);
        if current > p.rotors[i].motor.i_drive_max_a {
            return None;
        }
        if volt / vb > most.0 {
            most = (volt / vb, omega);
        }
    }
    (most.0 <= 1.0).then_some(Steady {
        command: most.0,
        omega: most.1,
        bus_a: power / vb,
    })
}

/// Plein gaz immobile, batterie pleine, juste après la mise des gaz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FullThrottle {
    pub thrust_n: f64,
    /// Moteur le plus chargé.
    pub motor_a: f64,
    pub bus_a: f64,
    /// Régime le plus haut.
    pub omega: f64,
    /// Tension de la batterie.
    pub volt: f64,
}

/// `limited` : courant borné par l'ESC, comme en vol. Sinon, ce que les moteurs demanderaient.
pub fn full_throttle(p: &DroneParams, air: &Air, limited: bool) -> FullThrottle {
    full_from(p, air, limited, f64::from(p.battery.cells) * p.ocv.at(1.0))
}

/// `source` : tension de la batterie avant la chute immédiate.
fn full_from(p: &DroneParams, air: &Air, limited: bool, source: f64) -> FullThrottle {
    let at = |vb: f64| {
        let mut f = FullThrottle {
            thrust_n: 0.0,
            motor_a: 0.0,
            bus_a: p.battery.electronics_w / vb,
            omega: 0.0,
            volt: vb,
        };
        for r in &p.rotors {
            let mut m = r.motor.clone();
            if !limited {
                m.i_drive_max_a = f64::INFINITY;
            }
            let s = settle(&m, &r.prop, air, 1.0, vb);
            f.thrust_n += s.thrust_n;
            f.bus_a += s.bus_a;
            f.motor_a = f.motor_a.max(s.current);
            f.omega = f.omega.max(s.omega);
        }
        f
    };
    sagged(p, source, at)
}

/// Régime à la tension que la batterie tient sous son propre courant.
fn sagged(p: &DroneParams, source: f64, at: impl Fn(f64) -> FullThrottle) -> FullThrottle {
    let (mut lo, mut hi) = (0.0, source);
    for _ in 0..40 {
        let vb = 0.5 * (lo + hi);
        if source - p.battery.r0_ohm * at(vb).bus_a > vb {
            lo = vb;
        } else {
            hi = vb;
        }
    }
    at(0.5 * (lo + hi))
}

/// Plein gaz tenu droit, comme en vol : le moteur le plus chargé est à fond, le contrôleur
/// ralentit les autres. `source` : tension de la batterie avant la chute immédiate. `speed` :
/// montée, en m/s. `None` : aucun partage n'équilibre ce drone.
pub fn level_throttle(p: &DroneParams, air: &Air, source: f64, speed: f64) -> Option<FullThrottle> {
    let share = level_share(p)?;
    let moving = [0.0, 0.0, speed];
    let at = |vb: f64| {
        let full = p
            .rotors
            .each_ref()
            .map(|r| settle_at(&r.motor, &r.prop, air, 1.0, vb, speed));
        let thrust = full.iter().zip(&share).map(|(s, share)| s.thrust_n / share);
        let mut f = FullThrottle {
            thrust_n: thrust.fold(f64::INFINITY, f64::min),
            motor_a: 0.0,
            bus_a: p.battery.electronics_w / vb,
            omega: 0.0,
            volt: vb,
        };
        // Tension trop basse pour pousser à cette vitesse : seule l'électronique consomme.
        if f.thrust_n <= 0.0 {
            return f;
        }
        for ((r, full), share) in p.rotors.iter().zip(&full).zip(&share) {
            // La poussée croît avec le régime, tant qu'elle est positive.
            let (mut lo, mut hi) = (0.0, full.omega);
            for _ in 0..60 {
                let w = 0.5 * (lo + hi);
                if loads(&r.prop, air, w, moving).thrust < f.thrust_n * share {
                    lo = w;
                } else {
                    hi = w;
                }
            }
            let k = 1.0 / r.motor.kv_rad_s_v;
            let current = r.motor.i0_a + loads(&r.prop, air, hi, moving).torque / k;
            f.bus_a += current * (hi * k + r.motor.r_eff_ohm * current) / vb;
            f.motor_a = f.motor_a.max(current);
            f.omega = f.omega.max(hi);
        }
        f
    };
    Some(sagged(p, source, at))
}

/// Part de la poussée portée par chaque rotor pour ne tourner sur aucun axe, hélices de même
/// rapport entre couple et poussée.
fn level_share(p: &DroneParams) -> Option<[f64; 4]> {
    let mut m = [[0.0; 5]; 4];
    m[0] = [1.0; 5];
    for (i, r) in p.rotors.iter().enumerate() {
        (m[1][i], m[2][i], m[3][i]) = (r.pos_m[0], r.pos_m[1], r.spin);
    }
    // Pivot de Gauss sur [poussée totale ; tangage ; roulis ; lacet].
    for k in 0..4 {
        let best = (k..4).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs()))?;
        m.swap(k, best);
        if m[k][k].abs() < 1e-9 {
            return None;
        }
        let pivot = m[k].map(|v| v / m[k][k]);
        for (i, row) in m.iter_mut().enumerate() {
            let factor = row[k];
            if i != k {
                *row = std::array::from_fn(|j| row[j] - factor * pivot[j]);
            }
        }
        m[k] = pivot;
    }
    let share = m.map(|row| row[4]);
    share.iter().all(|s| *s > 0.0).then_some(share)
}

/// Stationnaire établi, tenu droit : les moteurs du côté lourd portent plus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    /// Par rotor, dans l'ordre de la fiche.
    pub omega: [f64; 4],
    pub command: [f64; 4],
    pub bus_a: f64,
    /// Tension de la batterie.
    pub volt: f64,
}

/// `None` : ne tient pas en l'air, ou droit.
pub fn held(p: &DroneParams, air: &Air, soc: f64) -> Option<Held> {
    let (share, weight) = (level_share(p)?, p.body.mass_kg * G);
    let motors: [_; 4] = std::array::from_fn(|i| motor_at(p, i, air, weight * share[i]));
    let power = motors.iter().map(|(_, current, volt)| current * volt);
    let power = p.battery.electronics_w + power.sum::<f64>();
    let source = f64::from(p.battery.cells) * p.ocv.at(soc);
    let volt = bus_volt(source, p.battery.r0_ohm + p.battery.r1_ohm, power)?;
    let command = motors.map(|(_, _, wanted)| wanted / volt);
    command.iter().all(|c| *c <= 1.0).then_some(Held {
        omega: motors.map(|(omega, _, _)| omega),
        command,
        bus_a: power / volt,
        volt,
    })
}

/// Ce que le vol automatique mesure pendant une seconde de plein gaz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// Après 0,2 s : moteurs lancés. Régime le plus haut, courant et tension de la batterie.
    pub omega: f64,
    pub bus_a: f64,
    pub volt: f64,
    /// Vitesse de montée après 1 s.
    pub climb: f64,
}

/// Une seconde de plein gaz tenu droit, depuis un stationnaire établi, batterie à `soc`.
/// Moteurs lancés d'un coup. `None` : ne tient pas en l'air, ou droit.
pub fn pull(p: &DroneParams, air: &Air, mut soc: f64) -> Option<Pull> {
    const STEP_S: f64 = 0.02;
    let b = &p.battery;
    let mut vp = b.r1_ohm * held(p, air, soc)?.bus_a;
    let (mut speed, mut early) = (0.0, None);
    for step in 0..50 {
        let source = f64::from(b.cells) * p.ocv.at(soc) - vp;
        let f = level_throttle(p, air, source, speed)?;
        if step == 10 {
            early = Some(f);
        }
        let density = air.density_ratio * RHO_REF;
        let drag = 0.5 * density * p.body.cda_m2[2] * speed * speed.abs();
        speed += STEP_S * ((f.thrust_n - drag) / p.body.mass_kg - G);
        soc -= f.bus_a * STEP_S / b.capacity_c;
        vp += (b.r1_ohm * f.bus_a - vp) * -(-STEP_S / b.tau1_s).exp_m1();
    }
    early.map(|f| Pull {
        omega: f.omega,
        bus_a: f.bus_a,
        volt: f.volt,
        climb: speed,
    })
}

/// Durée jusqu'à l'arrêt : 80 % de la capacité, ou tension basse. En secondes. `None` : trop
/// lourd pour voler, même batterie pleine.
pub fn flight_time(p: &DroneParams, air: &Air, profile: Profile) -> Option<f64> {
    time(p, air, profile, 1.0)
}

/// Ce qu'une poussée demande à la batterie.
struct Demand {
    power: f64,
    /// Tension du moteur le plus sollicité ; infinie si son courant dépasse la limite.
    volt: f64,
}

impl Demand {
    fn new(p: &DroneParams, air: &Air, thrust: f64) -> Self {
        let volt = |i| {
            let (_, current, volt) = motor_at(p, i, air, thrust / 4.0);
            if current > p.rotors[i].motor.i_drive_max_a {
                f64::INFINITY
            } else {
                volt
            }
        };
        Self {
            power: power(p, air, thrust),
            volt: (0..4).map(volt).fold(0.0, f64::max),
        }
    }

    /// Courant de la batterie, ou `None` si le plein gaz n'y suffit pas.
    fn current(&self, source: f64, r: f64) -> Option<f64> {
        let vb = bus_volt(source, r, self.power)?;
        (self.volt <= vb).then_some(self.power / vb)
    }
}

/// `effort` multiplie le courant de tout le profil.
fn time(p: &DroneParams, air: &Air, profile: Profile, effort: f64) -> Option<f64> {
    let weight = p.body.mass_kg * G;
    steady(p, air, weight, 1.0)?;
    let slice = |(share, ratio): &(f64, f64)| (*share, Demand::new(p, air, ratio * weight));
    let slices: Vec<_> = profile.table().iter().map(slice).collect();
    let hover = Demand::new(p, air, weight);
    let b = &p.battery;
    let cells = f64::from(b.cells);
    // Courant à plein gaz, presque proportionnel à la tension : deux points suffisent.
    let ends = [3.0, p.ocv.at(1.0)].map(|cell| cells * cell);
    let full = OnceCell::new();
    let full = |source: f64| {
        let [a, b] = full.get_or_init(|| ends.map(|v| full_from(p, air, true, v).bus_a));
        a + (b - a) * (source - ends[0]) / (ends[1] - ends[0])
    };
    let (mut soc, mut vp, mut t, mut low) = (1.0, 0.0, 0.0, 0.0);
    loop {
        let source = cells * p.ocv.at(soc) - vp;
        // Le drone ne tient plus en l'air.
        if hover.current(source, b.r0_ohm).is_none() {
            return Some(t);
        }
        let mut current = 0.0;
        for (share, demand) in &slices {
            // Poussée hors de portée : le pilote est à plein gaz.
            let drawn = demand.current(source, b.r0_ohm);
            current += share * effort * drawn.unwrap_or_else(|| full(source));
        }
        let used = current * STEP_S / b.capacity_c;
        let left = soc - (1.0 - USED);
        if used >= left {
            return Some(t + STEP_S * left / used);
        }
        soc -= used;
        vp += (b.r1_ohm * current - vp) * -(-STEP_S / b.tau1_s).exp_m1();
        t += STEP_S;
        // Moyenne glissante de 5 s.
        let cell = p.ocv.at(soc) - vp / cells;
        low += (cell - low) * STEP_S / t.min(5.0);
        if t > 5.0 && low < LOW_CELL_V {
            return Some(t);
        }
    }
}

/// Fourchette de [`flight_time`], chaque grandeur tirée selon l'incertitude de sa fiche.
/// Même graine, même fourchette. Un tirage trop lourd pour voler compte pour zéro seconde.
pub fn endurance(p: &DroneParams, air: &Air, profile: Profile, seed: [u8; 32]) -> Option<Range> {
    flight_time(p, air, profile)?;
    let draws = draws(p, profile.sigma(), seed);
    let time = |(q, effort): &(DroneParams, f64)| time(q, air, profile, *effort).unwrap_or(0.0);
    let [p05, p50, p95] = percentiles(draws.iter().map(time).collect());
    Some(Range { p05, p50, p95 })
}

/// Commande de stationnaire, 5 à 95 % des tirages. Un tirage qui ne tient pas en l'air compte
/// pour le plein gaz. `None` : le calcul lui-même ne tient pas.
pub fn hover_range(p: &DroneParams, air: &Air, soc: f64, seed: [u8; 32]) -> Option<[f64; 2]> {
    let command = |p: &DroneParams| steady(p, air, p.body.mass_kg * G, soc).map(|s| s.command);
    command(p)?;
    let draws = draws(p, 0.0, seed);
    let all = draws.iter().map(|(q, _)| command(q).unwrap_or(1.0));
    let [low, _, high] = percentiles(all.collect());
    Some([low, high])
}

fn percentiles(mut all: Vec<f64>) -> [f64; 3] {
    all.sort_by(f64::total_cmp);
    [0.05, 0.5, 0.95].map(|share| all[(share * (all.len() - 1) as f64).round() as usize])
}

/// Drones possibles selon les incertitudes de la fiche, et l'effort du pilote.
fn draws(p: &DroneParams, effort: f64, seed: [u8; 32]) -> Vec<(DroneParams, f64)> {
    let mut rng = ChaCha8Rng::from_seed(seed);
    // Facteur toujours positif, médiane 1.
    let mut factor = |sigma: f64| {
        let mut unit = || (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        let (u, v) = (1.0 - unit(), unit());
        (sigma * (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()).exp()
    };
    // Les moteurs et hélices du même drone se trompent ensemble : le plus incertain compte.
    let sigma = |group: &str, field: &str| {
        let of = |(k, v): (&String, &drone_params::Provenance)| {
            let (head, tail) = k.split_once('.')?;
            let last = tail.rsplit('.').next()?;
            (head == group && last == field).then_some(v.sigma)
        };
        p.provenance.iter().filter_map(of).fold(0.0, f64::max)
    };
    let sigmas = [
        sigma("body", "mass_kg"),
        sigma("battery", "capacity_c"),
        sigma("battery", "r0_ohm"),
        sigma("battery", "r1_ohm"),
        sigma("battery", "electronics_w"),
        sigma("motor", "kv_rad_s_v"),
        sigma("motor", "r_eff_ohm"),
        sigma("motor", "i0_a"),
        sigma("prop", "kf_n_s2"),
        sigma("prop", "kq_n_m_s2"),
        effort,
    ];
    (0..DRAWS)
        .map(|_| {
            let [
                mass,
                capacity,
                r0,
                r1,
                electronics,
                kv,
                r,
                i0,
                kf,
                kq,
                effort,
            ] = sigmas.map(&mut factor);
            let mut q = p.clone();
            q.body.mass_kg *= mass;
            q.battery.capacity_c *= capacity;
            q.battery.r0_ohm *= r0;
            q.battery.r1_ohm *= r1;
            q.battery.electronics_w *= electronics;
            for rotor in &mut q.rotors {
                rotor.motor.kv_rad_s_v *= kv;
                rotor.motor.r_eff_ohm *= r;
                rotor.motor.i0_a *= i0;
                rotor.prop.kf *= kf;
                rotor.prop.kq *= kq;
            }
            (q, effort)
        })
        .collect()
}
