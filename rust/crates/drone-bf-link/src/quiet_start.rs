//! Ports MSP perdus au démarrage : la cause, et ce qui l'évite sans modifier Betaflight.
//!
//! Son thread principal crée chaque port en deux temps : une connexion d'abord « fermée », puis
//! ouverte. Son thread TCP détruit toutes les connexions fermées, 100 fois par seconde et sans
//! verrou. S'il passe entre les deux, le port est fermé ou muet pour toujours.
//!
//! Sur un seul cœur, à priorité temps réel égale, le thread TCP ne passe que si l'autre attend.
//! Il n'attend qu'une fois dans cet intervalle : la bibliothèque C interroge le cache de noms du
//! système (`nscd`), par une prise Unix dont Betaflight n'a aucun besoin.
use std::fs;
use std::io;
use std::mem::{offset_of, size_of, zeroed};

/// Pour le processus appelant, entre `fork` et `exec` : appels système seulement, sans allocation.
pub fn confine() -> io::Result<()> {
    // SAFETY: les structures vivent pendant les appels ; `CPU_SET` reçoit un numéro du système.
    unsafe {
        let mut one: libc::cpu_set_t = zeroed();
        libc::CPU_SET(libc::sched_getcpu().max(0) as usize, &mut one);
        let load = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
        let differs = (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16;
        let give = (libc::BPF_RET | libc::BPF_K) as u16;
        let number = offset_of!(libc::seccomp_data, nr) as u32;
        let family = offset_of!(libc::seccomp_data, args) as u32;
        // `socket(AF_UNIX, …)` est refusé ; tout le reste passe.
        let mut rules = [
            libc::BPF_STMT(load, number),
            libc::BPF_JUMP(differs, libc::SYS_socket as u32, 0, 3),
            libc::BPF_STMT(load, family),
            libc::BPF_JUMP(differs, libc::AF_UNIX as u32, 0, 1),
            libc::BPF_STMT(give, libc::SECCOMP_RET_ERRNO | libc::EACCES as u32),
            libc::BPF_STMT(give, libc::SECCOMP_RET_ALLOW),
        ];
        let filter = libc::sock_fprog {
            len: rules.len() as u16,
            filter: rules.as_mut_ptr(),
        };
        let done = libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &one) == 0
            && libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &filter) == 0;
        if done {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

/// Rend à Betaflight, une fois prêt, les cœurs du thread appelant.
pub fn release(pid: i32) {
    let threads = fs::read_dir(format!("/proc/{pid}/task"));
    let ids = threads.into_iter().flatten().flatten();
    let ids = ids.filter_map(|t| t.file_name().to_str()?.parse().ok());
    // SAFETY: `all` est valide pendant les appels ; un thread disparu donne une erreur sans effet.
    unsafe {
        let mut all: libc::cpu_set_t = zeroed();
        let size = size_of::<libc::cpu_set_t>();
        if libc::sched_getaffinity(0, size, &mut all) == 0 {
            ids.for_each(|id| {
                libc::sched_setaffinity(id, size, &all);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::UdpSocket;
    use std::os::unix::net::UnixDatagram;
    use std::sync::mpsc;
    use std::thread::{available_parallelism, spawn};

    /// Les deux conditions sans lesquelles un port MSP sur six était perdu. Elles ne touchent
    /// que le thread de cet essai.
    #[test]
    fn a_confined_start_has_one_core_and_no_unix_socket() {
        let before = available_parallelism().unwrap();
        let (tell, told) = mpsc::channel();
        let (free, freed) = mpsc::channel();
        let confined = spawn(move || {
            confine().unwrap();
            assert_eq!(available_parallelism().unwrap().get(), 1);
            let refused = UnixDatagram::unbound().unwrap_err();
            assert_eq!(refused.raw_os_error(), Some(libc::EACCES));
            UdpSocket::bind("127.0.0.1:0").unwrap();
            tell.send(()).unwrap();
            freed.recv().unwrap();
            assert_eq!(available_parallelism().unwrap(), before);
        });
        if told.recv().is_ok() {
            release(std::process::id() as i32);
            free.send(()).unwrap();
        }
        confined.join().unwrap();
    }
}
