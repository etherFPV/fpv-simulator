//! Réseau propre au programme : Betaflight garde ses ports habituels sans gêner celui du joueur.
use std::fs;
use std::io;
use std::mem::zeroed;

/// À appeler avant de créer le moindre thread : le système refuse ensuite. Un refus peut aussi venir
/// du réglage de la machine (Ubuntu 24.04).
pub fn isolate() -> io::Result<()> {
    // SAFETY: appels système sans pointeur.
    let (user, group, done) = unsafe {
        let (user, group) = (libc::getuid(), libc::getgid());
        (
            user,
            group,
            libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET),
        )
    };
    if done != 0 {
        return Err(io::Error::last_os_error());
    }
    // Garde la même identité : sinon, les fichiers seraient à « nobody ».
    fs::write("/proc/self/setgroups", "deny")?;
    fs::write("/proc/self/uid_map", format!("{user} {user} 1"))?;
    fs::write("/proc/self/gid_map", format!("{group} {group} 1"))?;
    // SAFETY: `lo` est valide pendant l'appel, et la prise est fermée après.
    unsafe {
        let socket = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if socket < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut lo: libc::ifreq = zeroed();
        lo.ifr_name[0] = b'l' as libc::c_char;
        lo.ifr_name[1] = b'o' as libc::c_char;
        lo.ifr_ifru.ifru_flags = libc::IFF_UP as libc::c_short;
        let up = libc::ioctl(socket, libc::SIOCSIFFLAGS, &lo);
        let error = io::Error::last_os_error();
        libc::close(socket);
        if up == 0 { Ok(()) } else { Err(error) }
    }
}
