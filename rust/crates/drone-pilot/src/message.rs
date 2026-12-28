//! Ce qu'un adversaire dit au jeu : une ligne de texte par message, sur sa sortie.
use glam::{DQuat, DVec3};
use std::fmt;

/// À augmenter quand une ligne change de sens.
pub const VERSION: u32 = 2;
/// Fin de ligne comprise. Une pose en prend 200 au plus.
pub const MAX_LINE: usize = 512;
/// Comme pour les tracés [supposé].
const MAX_PLACE_M: f64 = 10_000.0;
const MAX_TIME_S: f64 = 86_400.0;
/// Caractères d'une explication.
const MAX_WHY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Horloge de la machine, voir [`now_ns`].
    pub at_ns: u64,
    pub position: DVec3,
    pub attitude: DQuat,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Toujours le premier.
    Hello(u32),
    Pose(Pose),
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
                let ([x, y, z], [a, b, c, w]) = (p.position.to_array(), p.attitude.to_array());
                write!(f, "POSE {} {x:.4} {y:.4} {z:.4} ", p.at_ns)?;
                write!(f, "{a:.6} {b:.6} {c:.6} {w:.6}")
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
            "POSE" => {
                let (at, numbers) = rest.split_once(' ')?;
                let numbers = numbers.split(' ').map(|n| n.parse::<f64>().ok());
                let numbers: Vec<f64> = numbers.collect::<Option<_>>()?;
                let [x, y, z, a, b, c, w] = numbers[..] else {
                    return None;
                };
                // Écrits ainsi, ces contrôles refusent aussi NaN et l'infini.
                let near = [x, y, z].iter().all(|n| n.abs() <= MAX_PLACE_M);
                let attitude = DQuat::from_xyzw(a, b, c, w);
                let unit = (attitude.length_squared() - 1.0).abs() < 1e-3;
                (near && unit).then_some(Self::Pose(Pose {
                    at_ns: at.parse().ok()?,
                    position: DVec3::new(x, y, z),
                    attitude: attitude.normalize(),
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
