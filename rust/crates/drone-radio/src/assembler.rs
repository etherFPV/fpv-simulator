//! Reconstruit l'état brut à partir des événements Linux, sans appareil.

use crate::raw::RawState;

// Codes du noyau Linux (input-event-codes.h).
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;

/// Ce que l'appelant doit faire après un événement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    /// Rapport incomplet : attendre.
    Pending,
    /// Rapport complet : l'état est cohérent.
    Report,
    /// Des événements ont été perdus : relire l'état complet de l'appareil.
    Resync,
}

#[derive(Default)]
pub struct Assembler {
    pub raw: RawState,
    dropped: bool,
}

impl Assembler {
    pub fn feed(&mut self, kind: u16, code: u16, value: i32) -> Feed {
        match (kind, code) {
            (EV_SYN, SYN_REPORT) if std::mem::take(&mut self.dropped) => return Feed::Resync,
            (EV_SYN, SYN_REPORT) => return Feed::Report,
            (EV_SYN, SYN_DROPPED) => self.dropped = true,
            _ if self.dropped => {}
            (EV_KEY, _) => self.raw.set_button(code, value != 0),
            (EV_ABS, _) => self.raw.set_axis(code, value),
            _ => {}
        }
        Feed::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_grouped_by_report() {
        let mut a = Assembler::default();
        assert_eq!(a.feed(3, 1, 42), Feed::Pending);
        assert_eq!(a.feed(1, 0x130, 1), Feed::Pending);
        assert_eq!(a.feed(0, 0, 0), Feed::Report);
        assert_eq!((a.raw.axis(1), a.raw.button(0x130)), (42, true));
    }

    #[test]
    fn lost_events_ask_for_a_full_read() {
        let mut a = Assembler::default();
        assert_eq!(a.feed(0, 3, 0), Feed::Pending);
        // Le reste du rapport tronqué ne compte pas.
        assert_eq!(a.feed(3, 1, 42), Feed::Pending);
        assert_eq!(a.feed(0, 0, 0), Feed::Resync);
        assert_eq!(a.raw.axis(1), 0);
        assert_eq!(a.feed(0, 0, 0), Feed::Report);
    }
}
