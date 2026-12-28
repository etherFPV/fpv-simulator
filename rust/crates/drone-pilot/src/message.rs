//! Ce qu'un adversaire dit au jeu : une ligne de texte par message, sur sa sortie. En duel, le jeu lui
//! répond de la même façon, sur son entrée.
use crate::seat::Shape;
use drone_runtime::MAX_LASER;
use glam::{DQuat, DVec3};
use std::fmt;

/// À augmenter quand une ligne change de sens.
pub const VERSION: u32 = 2;
/// Fin de ligne comprise. Une pose en prend 200 au plus.
pub const MAX_LINE: usize = 512;
/// Comme pour les tracés [supposé].
const MAX_PLACE_M: f64 = 10_000.0;
const MAX_TIME_S: f64 = 86_400.0;
const MAX_SPEED_MPS: f64 = 1_000.0;
/// Caractères d'une explication.
const MAX_WHY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Horloge de la machine, voir [`now_ns`].
    pub at_ns: u64,
    pub position: DVec3,
    pub attitude: DQuat,
}

impl fmt::Display for Pose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ([x, y, z], [a, b, c, w]) = (self.position.to_array(), self.attitude.to_array());
        write!(f, "{} {x:.4} {y:.4} {z:.4} ", self.at_ns)?;
        write!(f, "{a:.6} {b:.6} {c:.6} {w:.6}")
    }
}

impl Pose {
    fn read(text: &str) -> Option<Self> {
        let (at, numbers) = text.split_once(' ')?;
        let numbers = numbers.split(' ').map(|n| n.parse::<f64>().ok());
        let numbers: Vec<f64> = numbers.collect::<Option<_>>()?;
        let [x, y, z, a, b, c, w] = numbers[..] else {
            return None;
        };
        let attitude = DQuat::from_xyzw(a, b, c, w);
        let unit = (attitude.length_squared() - 1.0).abs() < 1e-3;
        (near([x, y, z]) && unit).then_some(Self {
            at_ns: at.parse().ok()?,
            position: DVec3::new(x, y, z),
            attitude: attitude.normalize(),
        })
    }
}

/// Écrit ainsi, ce contrôle refuse aussi NaN et l'infini.
fn near(place: [f64; 3]) -> bool {
    place.iter().all(|n| n.abs() <= MAX_PLACE_M)
}

/// Ce que le jeu dit à son adversaire de duel. Une pose peut se perdre, jamais le reste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    /// Le drone du joueur.
    Pose(Pose),
    /// Une hélice de l'adversaire porte maintenant ce nombre de touches.
    Laser {
        rotor: u8,
        hits: u8,
    },
    /// D'où est venu le tir qu'il vient de recevoir.
    Shot(DVec3),
    /// Se poser au départ de ce rang.
    Respawn(usize),
    /// Tout s'arrête, puis repart. Il continue de donner sa pose : muet, il serait perdu.
    Pause,
    Resume,
}

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pose(p) => write!(f, "POSE {p}"),
            Self::Laser { rotor, hits } => write!(f, "HELICE {rotor} {hits}"),
            Self::Shot(from) => write!(f, "TIR {:.3} {:.3} {:.3}", from.x, from.y, from.z),
            Self::Respawn(start) => write!(f, "DEPART {start}"),
            Self::Pause => write!(f, "PAUSE"),
            Self::Resume => write!(f, "REPRISE"),
        }
    }
}

impl Told {
    pub fn read(line: &str) -> Option<Self> {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        Some(match name {
            "PAUSE" if rest.is_empty() => Self::Pause,
            "REPRISE" if rest.is_empty() => Self::Resume,
            "POSE" => Self::Pose(Pose::read(rest)?),
            "HELICE" => {
                let (rotor, hits) = rest.split_once(' ')?;
                let (rotor, hits) = (rotor.parse().ok()?, hits.parse().ok()?);
                (rotor < 4 && hits <= MAX_LASER).then_some(Self::Laser { rotor, hits })?
            }
            "TIR" => {
                let place = rest.split(' ').map(|n| n.parse::<f64>().ok());
                let place: Vec<f64> = place.collect::<Option<_>>()?;
                let place: [f64; 3] = place.try_into().ok()?;
                near(place).then_some(Self::Shot(place.into()))?
            }
            "DEPART" => Self::Respawn(rest.parse().ok()?),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Toujours le premier.
    Hello(u32),
    Pose(Pose),
    /// En duel, après chaque pose.
    Shape(Shape),
    /// Posé au départ d'une course, Betaflight prêt à armer : attend le signal.
    Ready,
    /// Parti. Les temps suivants partent d'ici : en temps simulé pour un vol seul, sur l'horloge
    /// commune ([`crate::clock::Clock`]) dans une course.
    Flying,
    /// Sa machine ne suit pas : retard sur le temps réel depuis le signal, dit une fois.
    Late {
        time_s: f64,
    },
    /// Passages franchis depuis le départ.
    Pass {
        count: u32,
        time_s: f64,
    },
    Arrived {
        time_s: f64,
    },
    Abandoned(String),
    /// Pas sur cette machine : prendre un vol enregistré.
    Impossible(String),
}

/// Horloge commune aux programmes de la machine ; ne recule jamais.
pub fn now_ns() -> u64 {
    // SAFETY: `t` est valide pendant l'appel, et cette horloge existe toujours sous Linux.
    let t = unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
        t
    };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Une seule ligne, courte, quelle que soit la raison.
        let short = |why: &str| -> String {
            let clean = why.chars().map(|c| if c.is_control() { ' ' } else { c });
            clean.take(MAX_WHY).collect()
        };
        match self {
            Self::Hello(version) => write!(f, "PILOTE {version}"),
            Self::Pose(p) => {
                write!(f, "POSE {p}")
            }
            Self::Shape(s) => {
                let flags = [s.armed, s.contact, s.crashed, s.empty_battery, s.ready];
                write!(f, "ETAT {:.3}", s.speed_mps)?;
                let all = flags.map(u8::from).into_iter().chain(s.laser);
                all.into_iter().try_for_each(|n| write!(f, " {n}"))
            }
            Self::Ready => write!(f, "PRET"),
            Self::Flying => write!(f, "VOL"),
            Self::Late { time_s } => write!(f, "RETARD {time_s:.3}"),
            Self::Pass { count, time_s } => write!(f, "PASSAGE {count} {time_s:.6}"),
            Self::Arrived { time_s } => write!(f, "ARRIVEE {time_s:.6}"),
            Self::Abandoned(why) => write!(f, "ABANDON {}", short(why)),
            Self::Impossible(why) => write!(f, "IMPOSSIBLE {}", short(why)),
        }
    }
}

impl Message {
    /// `None` : ligne inconnue, ou valeur non finie ou hors limites.
    pub fn read(line: &str) -> Option<Self> {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        let time = |text: &str| {
            let time_s: f64 = text.parse().ok()?;
            (0.0..=MAX_TIME_S).contains(&time_s).then_some(time_s)
        };
        let why = || (!rest.chars().any(char::is_control)).then(|| rest.to_owned());
        Some(match name {
            "PILOTE" => Self::Hello(rest.parse().ok()?),
            "POSE" => Self::Pose(Pose::read(rest)?),
            "ETAT" => {
                let (speed, flags) = rest.split_once(' ')?;
                let speed_mps: f64 = speed.parse().ok()?;
                let flags = flags.split(' ').map(|n| n.parse::<u8>().ok());
                let flags: Vec<u8> = flags.collect::<Option<_>>()?;
                let [armed, contact, crashed, empty, ready, a, b, c, d] = flags[..] else {
                    return None;
                };
                let known = [armed, contact, crashed, empty, ready]
                    .iter()
                    .all(|n| *n <= 1)
                    && [a, b, c, d].iter().all(|n| *n <= MAX_LASER)
                    && (0.0..=MAX_SPEED_MPS).contains(&speed_mps);
                known.then_some(Self::Shape(Shape {
                    speed_mps,
                    armed: armed == 1,
                    contact: contact == 1,
                    crashed: crashed == 1,
                    empty_battery: empty == 1,
                    ready: ready == 1,
                    laser: [a, b, c, d],
                }))?
            }
            "PRET" if rest.is_empty() => Self::Ready,
            "VOL" if rest.is_empty() => Self::Flying,
            "RETARD" => Self::Late {
                time_s: time(rest)?,
            },
            "PASSAGE" => {
                let (count, at) = rest.split_once(' ')?;
                Self::Pass {
                    count: count.parse().ok()?,
                    time_s: time(at)?,
                }
            }
            "ARRIVEE" => Self::Arrived {
                time_s: time(rest)?,
            },
            "ABANDON" => Self::Abandoned(why()?),
            "IMPOSSIBLE" => Self::Impossible(why()?),
            _ => return None,
        })
    }
}
