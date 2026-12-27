//! Priorité élevée, si le système l'autorise.

/// Processus ou thread `pid` (0 : appelant). Rend 2 : temps réel, 1 : nice -11, 0 : normale.
/// N'alloue pas : utilisable entre `fork` et `exec`.
pub fn raise(pid: i32) -> u32 {
    let p = libc::sched_param { sched_priority: 10 };
    // SAFETY: `p` est valide pendant l'appel ; les deux fonctions n'ont pas d'autre condition.
    unsafe {
        if libc::sched_setscheduler(pid, libc::SCHED_FIFO, &p) == 0 {
            2
        } else if libc::setpriority(libc::PRIO_PROCESS, pid as u32, -11) == 0 {
            1
        } else {
            0
        }
    }
}
