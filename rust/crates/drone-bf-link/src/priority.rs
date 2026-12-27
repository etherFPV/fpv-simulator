//! Priorité élevée, si le système l'autorise.

const REALTIME_LEVEL: i32 = 10;
const NICE_LEVEL: i32 = -11;

/// Niveau obtenu, du moins bon au meilleur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Le système refuse toute priorité : des trous sont possibles sous forte charge.
    Normal,
    /// Nice négatif.
    Nice,
    /// Temps réel (`SCHED_FIFO`).
    Realtime,
}

/// Élève le thread appelant et rend le niveau obtenu.
///
/// N'alloue pas : utilisable entre `fork` et `exec`.
pub fn raise_current_thread() -> Priority {
    let param = libc::sched_param {
        sched_priority: REALTIME_LEVEL,
    };
    // SAFETY: `param` est valide pendant l'appel ; 0 désigne le thread appelant.
    unsafe {
        if libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) == 0 {
            Priority::Realtime
        } else if libc::setpriority(libc::PRIO_PROCESS, 0, NICE_LEVEL) == 0 {
            Priority::Nice
        } else {
            Priority::Normal
        }
    }
}

/// Niveau du thread `pid` ; 0 : thread appelant. Un processus disparu est dit `Normal`.
pub fn priority_of(pid: i32) -> Priority {
    // SAFETY: ces deux fonctions lisent un nombre, sans condition sur `pid`.
    unsafe {
        if libc::sched_getscheduler(pid) == libc::SCHED_FIFO {
            Priority::Realtime
        } else if libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t) <= NICE_LEVEL {
            Priority::Nice
        } else {
            Priority::Normal
        }
    }
}
