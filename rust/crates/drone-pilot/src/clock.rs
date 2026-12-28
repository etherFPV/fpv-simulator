//! Horloge commune d'une course : temps réel depuis le signal, pauses exclues. Le jeu et ses
//! adversaires la tiennent chacun de leur côté, à partir des mêmes dates.
use std::fmt;

/// Ce que le jeu dit à un adversaire : une ligne par ordre, sur son entrée. Dates de
/// [`crate::message::now_ns`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// Le signal sera donné à cette date : armer, puis partir.
    Start(u64),
    /// Faux départ : désarmer, et attendre un autre signal.
    Wait,
    Pause(u64),
    Resume(u64),
}

impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(ns) => write!(f, "DEPART {ns}"),
            Self::Wait => write!(f, "ATTENDS"),
            Self::Pause(ns) => write!(f, "PAUSE {ns}"),
            Self::Resume(ns) => write!(f, "REPRISE {ns}"),
        }
    }
}

impl Call {
    pub fn read(line: &str) -> Option<Self> {
        let (name, at) = line.split_once(' ').unwrap_or((line, ""));
        let ns = || at.parse().ok();
        Some(match name {
            "DEPART" => Self::Start(ns()?),
            "ATTENDS" if at.is_empty() => Self::Wait,
            "PAUSE" => Self::Pause(ns()?),
            "REPRISE" => Self::Resume(ns()?),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    /// Date du signal, repoussée par chaque pause finie.
    signal_ns: Option<u64>,
    pause_ns: Option<u64>,
}

impl Clock {
    pub fn hear(&mut self, call: Call) {
        match call {
            Call::Start(ns) => self.signal_ns = Some(ns),
            Call::Wait => self.signal_ns = None,
            Call::Pause(ns) => self.pause_ns = self.pause_ns.or(Some(ns)),
            Call::Resume(ns) => {
                let lasted = self.pause_ns.take().map_or(0, |p| ns.saturating_sub(p));
                self.signal_ns = self.signal_ns.map(|s| s.saturating_add(lasted));
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.pause_ns.is_some()
    }

    /// Temps de course à cette date ; négatif avant le signal, `None` sans signal prévu.
    pub fn time_ns(&self, now: u64) -> Option<i64> {
        let now = self.pause_ns.map_or(now, |p| p.min(now));
        self.signal_ns.map(|s| now.wrapping_sub(s) as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_stops_the_race_before_and_after_the_signal() {
        let mut c = Clock::default();
        assert_eq!(c.time_ns(5), None);
        c.hear(Call::Start(100));
        assert_eq!(c.time_ns(90), Some(-10));
        c.hear(Call::Pause(95));
        // Une seconde demande de pause ne la fait pas repartir.
        c.hear(Call::Pause(97));
        assert_eq!(c.time_ns(500), Some(-5));
        c.hear(Call::Resume(500));
        assert_eq!((c.time_ns(500), c.time_ns(510)), (Some(-5), Some(5)));
        c.hear(Call::Pause(600));
        // Un passage d'avant la pause, daté après coup.
        assert_eq!(c.time_ns(550), Some(45));
        c.hear(Call::Resume(1600));
        c.hear(Call::Resume(9999));
        assert_eq!(c.time_ns(1610), Some(105));
        c.hear(Call::Wait);
        assert_eq!(c.time_ns(1610), None);
    }

    #[test]
    fn each_call_survives_writing_and_noise_is_refused() {
        for call in [
            Call::Start(u64::MAX),
            Call::Wait,
            Call::Pause(0),
            Call::Resume(7),
        ] {
            assert_eq!(Call::read(&call.to_string()), Some(call));
        }
        for noise in ["", "DEPART", "DEPART -1", "DEPART 1 2", "ATTENDS 1", "VOL"] {
            assert_eq!(Call::read(noise), None, "{noise}");
        }
    }
}
