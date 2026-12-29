//! Réseau à part pour Betaflight, qui écoute partout et sans mot de passe.
//!
//! Le jeu ne peut pas s'isoler lui-même : il a plusieurs threads, et il perdrait le réseau local. Un
//! enfant de quelques appels système crée donc l'espace, y ouvre des prises et les lui transmet.
use crate::LinkError;
use crate::msp::{CONFIGURATOR_PORT, GAME_PORT};
use std::fs;
use std::io;
use std::mem::{size_of, zeroed};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::ops::Deref;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub(crate) const MOTORS_PORT: u16 = 9002;
pub(crate) const FDM_PORT: u16 = 9003;
pub(crate) const RC_PORT: u16 = 9004;
/// Connexions MSP prêtes d'avance, qui resservent. En créer une demande un enfant du jeu, donc une copie
/// de sa mémoire : [Mesuré] 44 à 47 ms d'arrêt en vol pour un programme de 4 Go. Cinq au plus servent
/// ensemble : lancement, surveillance, relais.
const STREAMS: usize = 16;
/// Deux espaces, la prise des moteurs, puis les connexions.
const MAX_FDS: usize = 3 + STREAMS;

/// Un enfant garde une copie des prises du jeu, de sa création à son programme. Né pendant le contrôle
/// des ports, il les ferait croire occupés [Mesuré : 3 courses sur 123]. L'un attend donc l'autre.
static BIRTH: Mutex<()> = Mutex::new(());

pub(crate) fn alone() -> MutexGuard<'static, ()> {
    BIRTH.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lance un programme. Dans le jeu, toujours par ici : jamais `Command::spawn` directement.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    let _alone = alone();
    command.spawn()
}

/// Où Betaflight ouvre ses ports.
#[derive(Clone, Debug, Default)]
pub enum Network {
    /// Sur la machine : Configurator peut s'y brancher, et tout le réseau local aussi. Un vol du jeu
    /// ne s'y replie jamais sans le dire au joueur.
    #[default]
    Shared,
    /// Dans un espace que seul le jeu atteint. Un espace par drone : les ports sont fixes.
    /// Configurator n'y entre que par [`crate::SitlProcess::open_to_configurator`].
    Own(Arc<Space>),
}

impl Network {
    /// Refus : le système ne le permet pas, comme Ubuntu 24.04 sans réglage. Une partie à plusieurs
    /// ne continue jamais alors avec `Shared` ; un vol seul le peut, si le joueur en est averti.
    pub fn own() -> io::Result<Self> {
        let space = Space::open().map_err(explain)?;
        Ok(Self::Own(Arc::new(space)))
    }

    /// `Shared` : les ports sont libres. `Own` : aucun Betaflight n'est visible hors d'un espace.
    pub(crate) fn check_ports(&self) -> Result<(), LinkError> {
        let busy = |port| move |source| LinkError::PortBusy { port, source };
        if let Self::Own(_) = self {
            let seen = exposed_ports().map_err(LinkError::io("Lecture des ports ouverts"))?;
            // 5761 peut être notre relais, ou un programme qui ne gêne que lui. Un Betaflight visible
            // se trahit de toute façon par 9003 et 9004, qu'il ouvre toujours.
            return match seen.iter().find(|port| **port != CONFIGURATOR_PORT) {
                Some(&port) => Err(busy(port)(io::Error::other("visible sur la machine"))),
                None => Ok(()),
            };
        }
        // Betaflight partage ses ports UDP sans avertir : contrôle avant le lancement.
        free([FDM_PORT, RC_PORT], [CONFIGURATOR_PORT, GAME_PORT])
            .map_err(|(port, source)| busy(port)(source))
    }

    pub(crate) fn motors(&self) -> io::Result<UdpSocket> {
        match self {
            Self::Shared => UdpSocket::bind((Ipv4Addr::LOCALHOST, MOTORS_PORT)),
            Self::Own(space) => space.motors.try_clone(),
        }
    }

    pub(crate) fn connect(&self, port: u16, timeout: Duration) -> io::Result<Link> {
        match self {
            Self::Shared => {
                let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
                TcpStream::connect_timeout(&address, timeout).map(|s| Link(s.into()))
            }
            Self::Own(space) => connect(Link(space.stream()?), port, timeout),
        }
    }

    /// Pour un processus neuf, entre `fork` et `exec` : appels système seulement.
    pub(crate) fn enter(&self) -> io::Result<()> {
        match self {
            Self::Shared => Ok(()),
            Self::Own(space) => space.enter(),
        }
    }
}

/// Existe tant que cette valeur, ou un Betaflight dedans, existe.
#[derive(Debug)]
pub struct Space {
    user: OwnedFd,
    net: OwnedFd,
    motors: UdpSocket,
    /// Prêtées à un [`Link`], ou libres.
    streams: Mutex<Vec<Arc<TcpStream>>>,
}

/// Connexion. Libérée, elle est coupée, et sa prise peut resservir.
#[derive(Debug)]
pub(crate) struct Link(Arc<TcpStream>);

impl Deref for Link {
    type Target = TcpStream;

    fn deref(&self) -> &TcpStream {
        &self.0
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // SAFETY: une adresse vide est valide, et vit pendant l'appel. Sans famille, elle coupe une
        // prise TCP et la rend neuve : connect(2).
        unsafe {
            let nowhere: libc::sockaddr = zeroed();
            let size = size_of_val(&nowhere) as libc::socklen_t;
            libc::connect(self.0.as_raw_fd(), &nowhere, size);
        }
    }
}

impl Space {
    fn open() -> io::Result<Self> {
        let maps = maps();
        let mut fds = from_child(|| isolate_as(&maps))?.into_iter();
        let mut next = || fds.next().ok_or(io::ErrorKind::UnexpectedEof);
        Ok(Self {
            user: next()?,
            net: next()?,
            motors: next()?.into(),
            streams: Mutex::new(fds.map(|fd| Arc::new(fd.into())).collect()),
        })
    }

    fn enter(&self) -> io::Result<()> {
        // SAFETY: appels système sans pointeur. L'espace utilisateur d'abord : il donne le droit
        // d'entrer dans l'autre.
        unsafe {
            check(libc::setns(self.user.as_raw_fd(), libc::CLONE_NEWUSER))?;
            check(libc::setns(self.net.as_raw_fd(), libc::CLONE_NEWNET))
        }
    }

    /// Une prise que personne ne tient.
    fn stream(&self) -> io::Result<Arc<TcpStream>> {
        let streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        let free = streams.iter().find(|s| Arc::strong_count(s) == 1);
        free.cloned()
            .ok_or_else(|| io::Error::other("toutes les connexions à Betaflight servent déjà"))
    }
}

/// Ports de Betaflight ouverts sur la machine, hors de tout espace à part, relais de Configurator
/// compris. Une partie en réseau exige une liste vide. Erreur : on ne sait pas, donc pas de partie.
pub fn exposed_ports() -> io::Result<Vec<u16>> {
    exposed_in(|name| fs::read_to_string(format!("/proc/thread-self/net/{name}")))
}

fn exposed_in(table: impl Fn(&str) -> io::Result<String>) -> io::Result<Vec<u16>> {
    let read = |name: &str| match table(name) {
        // Sans IPv6, ses tables n'existent pas.
        Err(e) if e.kind() == io::ErrorKind::NotFound && name.ends_with('6') => Ok(String::new()),
        read => read,
    };
    let tcp = [read("tcp")?, read("tcp6")?];
    let udp = [read("udp")?, read("udp6")?];
    Ok(exposed(&tcp, &udp))
}

fn exposed(tcp: &[String], udp: &[String]) -> Vec<u16> {
    let open = |tables: &[String], state, port: &u16| tables.iter().any(|t| has(t, *port, state));
    let mut seen = vec![FDM_PORT, RC_PORT, MOTORS_PORT];
    seen.retain(|port| open(udp, None, port));
    let mut listening = vec![CONFIGURATOR_PORT, GAME_PORT];
    listening.retain(|port| open(tcp, Some(LISTEN), port));
    seen.extend(listening);
    seen
}

const LISTEN: &str = "0A";

/// Le processus `pid` écoute-t-il, dans son réseau ? Lu dans le système sans se connecter : une
/// connexion pendant le démarrage de Betaflight peut rendre un port muet pour toujours.
pub(crate) fn listening(pid: i32, port: u16) -> bool {
    let table = fs::read_to_string(format!("/proc/{pid}/net/tcp"));
    table.is_ok_and(|t| has(&t, port, Some(LISTEN)))
}

/// Prend et rend chaque port. Erreur : le premier déjà pris.
fn free(udp: [u16; 2], tcp: [u16; 2]) -> Result<(), (u16, io::Error)> {
    let _alone = alone();
    let any = Ipv4Addr::UNSPECIFIED;
    for port in udp {
        UdpSocket::bind((any, port)).map_err(|e| (port, e))?;
    }
    for port in tcp {
        TcpListener::bind((any, port)).map_err(|e| (port, e))?;
    }
    Ok(())
}

/// Table de `/proc/net` : numéro, adresse locale, adresse distante, état.
fn has(table: &str, port: u16, state: Option<&str>) -> bool {
    let wanted = format!(":{port:04X}");
    table.lines().any(|line| {
        let mut fields = line.split_whitespace().skip(1);
        let local = fields.next().is_some_and(|f| f.ends_with(&wanted));
        local && state.is_none_or(|s| fields.nth(1) == Some(s))
    })
}

/// Isole tout le programme appelant, avant son premier thread : le système refuse ensuite.
pub fn isolate() -> io::Result<()> {
    isolate_as(&maps()).map_err(explain)
}

/// Refus du système, dit au joueur ; le sien parle de disque plein quand les espaces manquent.
fn explain(e: io::Error) -> io::Error {
    let text = match e.raw_os_error() {
        Some(libc::ENOSPC | libc::EUSERS) => {
            "trop de réseaux isolés déjà ouverts, ou limite du système à zéro"
        }
        Some(libc::EPERM | libc::EACCES) => "ce système ne permet pas d'isoler un programme",
        Some(libc::EMFILE | libc::ENFILE) => "trop de fichiers ouverts",
        _ => return e,
    };
    io::Error::new(e.kind(), text)
}

/// Même identité dedans et dehors : sinon, les fichiers seraient à « nobody ».
fn maps() -> [String; 2] {
    // SAFETY: appels système sans pointeur, qui réussissent toujours.
    let ids = unsafe { [libc::getuid(), libc::getgid()] };
    ids.map(|id| format!("{id} {id} 1"))
}

/// Appels système seulement, sans allocation.
fn isolate_as([user, group]: &[String; 2]) -> io::Result<()> {
    // SAFETY: les chaînes finissent par un zéro ; `lo` et les textes vivent pendant les appels.
    unsafe {
        check(libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET))?;
        for (file, text) in [
            (c"/proc/self/setgroups", "deny"),
            (c"/proc/self/uid_map", user),
            (c"/proc/self/gid_map", group),
        ] {
            let flags = libc::O_WRONLY | libc::O_CLOEXEC;
            let file = owned(libc::open(file.as_ptr(), flags))?;
            let written = libc::write(file.as_raw_fd(), text.as_ptr().cast(), text.len());
            check(written as i32)?;
        }
        let kind = libc::SOCK_DGRAM | libc::SOCK_CLOEXEC;
        let socket = owned(libc::socket(libc::AF_INET, kind, 0))?;
        let mut lo: libc::ifreq = zeroed();
        lo.ifr_name[0] = b'l' as libc::c_char;
        lo.ifr_name[1] = b'o' as libc::c_char;
        lo.ifr_ifru.ifru_flags = libc::IFF_UP as libc::c_short;
        check(libc::ioctl(socket.as_raw_fd(), libc::SIOCSIFFLAGS, &lo))
    }
}

fn check(result: i32) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// # Safety
/// `fd` vient d'un appel système qui l'ouvre, et n'a pas d'autre propriétaire.
unsafe fn owned(fd: RawFd) -> io::Result<OwnedFd> {
    check(fd)?;
    // SAFETY: voir ci-dessus ; `fd` est positif.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn local(port: u16) -> libc::sockaddr_in {
    // SAFETY: une adresse vide est valide.
    let mut to: libc::sockaddr_in = unsafe { zeroed() };
    to.sin_family = libc::AF_INET as libc::sa_family_t;
    to.sin_port = port.to_be();
    to.sin_addr.s_addr = u32::from(Ipv4Addr::LOCALHOST).to_be();
    to
}

/// Ses deux espaces, la prise des moteurs, puis les connexions, ouverts par un enfant après `enter`,
/// qui ne fait que des appels système : l'enfant n'a qu'un thread, et un autre
/// pouvait tenir n'importe quel verrou.
fn from_child(enter: impl Fn() -> io::Result<()>) -> io::Result<Vec<OwnedFd>> {
    let (ours, theirs) = UnixStream::pair()?;
    // SAFETY: l'enfant ne fait que des appels système, puis `_exit`.
    let pid = {
        let _alone = alone();
        unsafe { libc::fork() }
    };
    if pid == 0 {
        let done = enter().and_then(|()| give(&theirs));
        let code = done.map_or_else(|e| e.raw_os_error().unwrap_or(libc::EIO), |()| 0);
        // SAFETY: aucun nettoyage du jeu ne doit tourner dans l'enfant.
        unsafe { libc::_exit(code) }
    }
    check(pid)?;
    // Sinon, un enfant mort sans rien donner ferait attendre pour toujours.
    drop(theirs);
    let fds = receive(&ours);
    let mut status = 0;
    // SAFETY: `status` est valide pendant l'appel, et `pid` est notre enfant.
    while unsafe { libc::waitpid(pid, &mut status, 0) } < 0 {
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            break;
        }
    }
    match libc::WEXITSTATUS(status) {
        0 => fds,
        code => Err(io::Error::from_raw_os_error(code)),
    }
}

/// Place pour l'en-tête et les numéros de prises, alignée comme le système le demande.
type Control = [u64; 40];
const _: () = {
    let bytes = (MAX_FDS * size_of::<RawFd>()) as u32;
    // SAFETY: simple calcul de taille.
    assert!(unsafe { libc::CMSG_SPACE(bytes) } as usize <= size_of::<Control>());
};

/// Dans l'enfant : ouvre les prises et les envoie.
fn give(to: &UnixStream) -> io::Result<()> {
    let mut fds = [0; MAX_FDS];
    let mut count = 0;
    let mut add = |fd: RawFd| {
        fds[count] = fd;
        count += 1;
        check(fd)
    };
    // SAFETY: les chaînes finissent par un zéro ; adresse, octet et tampon vivent pendant les appels.
    // Les prises ne sont pas fermées ici : l'enfant finit juste après.
    unsafe {
        for file in [c"/proc/self/ns/user", c"/proc/self/ns/net"] {
            let flags = libc::O_RDONLY | libc::O_CLOEXEC;
            add(libc::open(file.as_ptr(), flags))?;
        }
        let motors = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        add(motors)?;
        let at = local(MOTORS_PORT);
        let size = size_of_val(&at) as libc::socklen_t;
        check(libc::bind(motors, (&raw const at).cast(), size))?;
        for _ in 0..STREAMS {
            let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
            add(libc::socket(libc::AF_INET, kind, 0))?;
        }
        let (mut control, mut byte): (Control, _) = ([0; 40], [0u8]);
        let bytes = (count * size_of::<RawFd>()) as u32;
        let mut data = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut message: libc::msghdr = zeroed();
        message.msg_iov = &raw mut data;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = libc::CMSG_SPACE(bytes) as _;
        let header = libc::CMSG_FIRSTHDR(&message);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(bytes) as _;
        fds.as_ptr()
            .copy_to_nonoverlapping(libc::CMSG_DATA(header).cast(), count);
        check(libc::sendmsg(to.as_raw_fd(), &message, libc::MSG_NOSIGNAL) as i32)
    }
}

fn receive(from: &UnixStream) -> io::Result<Vec<OwnedFd>> {
    let mut control: Control = [0; 40];
    let mut byte = [0u8];
    let mut fds = Vec::with_capacity(MAX_FDS);
    // SAFETY: `message` ne désigne que des variables qui vivent pendant l'appel, avec leurs tailles ;
    // les numéros lus sont ceux que le système vient d'ouvrir pour nous.
    unsafe {
        let mut data = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut message: libc::msghdr = zeroed();
        message.msg_iov = &raw mut data;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&control) as _;
        while libc::recvmsg(from.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) < 0 {
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
        let header = libc::CMSG_FIRSTHDR(&message);
        if !header.is_null() && (*header).cmsg_type == libc::SCM_RIGHTS {
            let bytes = (*header).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
            let numbers = libc::CMSG_DATA(header).cast::<RawFd>();
            for i in 0..bytes / size_of::<RawFd>() {
                fds.push(OwnedFd::from_raw_fd(numbers.add(i).read_unaligned()));
            }
        }
        // Le jeu a trop de fichiers ouverts : le système en a gardé une partie.
        if message.msg_flags & libc::MSG_CTRUNC != 0 {
            return Err(io::Error::from_raw_os_error(libc::EMFILE));
        }
    }
    Ok(fds)
}

fn connect(stream: Link, port: u16, timeout: Duration) -> io::Result<Link> {
    // Réglages de celui qui la tenait avant.
    stream.set_nonblocking(true)?;
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(None)?;
    let to = local(port);
    let mut wait = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: `to` et `wait` vivent pendant les appels, avec leurs tailles.
    unsafe {
        let size = size_of_val(&to) as libc::socklen_t;
        let begun = check(libc::connect(wait.fd, (&raw const to).cast(), size));
        match begun {
            Err(e) if e.raw_os_error() == Some(libc::EINPROGRESS) => {
                let ready = libc::poll(&mut wait, 1, timeout.as_millis() as i32);
                check(ready)?;
                if ready == 0 {
                    return Err(io::ErrorKind::TimedOut.into());
                }
            }
            done => done?,
        }
    }
    if let Some(e) = stream.take_error()? {
        return Err(e);
    }
    stream.set_nonblocking(false)?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    const LIMIT: Duration = Duration::from_millis(500);

    /// Une ligne comme le système les écrit.
    fn table(local: &str, state: &str) -> Vec<String> {
        let title = "  sl  local_address rem_address   st tx_queue rx_queue";
        vec![format!(
            "{title}\n   0: {local} 00000000:0000 {state} 00000000:00000000 00:0"
        )]
    }

    #[test]
    fn a_port_is_seen_in_each_table() {
        let v6 = "00000000000000000000000000000000";
        for at in ["00000000", "0100007F", v6] {
            for (port, hex) in [(9002, "232A"), (9003, "232B"), (9004, "232C")] {
                let udp = table(&format!("{at}:{hex}"), "07");
                assert_eq!(exposed(&[], &udp), [port]);
                assert!(exposed(&udp, &[]).is_empty(), "UDP lu comme du TCP");
            }
            for (port, hex) in [(5761, "1681"), (5762, "1682")] {
                let tcp = |state| table(&format!("{at}:{hex}"), state);
                assert_eq!(exposed(&tcp("0A"), &[]), [port]);
                // Connexion finie, encore dans la table une minute après un vol en solo.
                assert!(exposed(&tcp("06"), &[]).is_empty());
            }
        }
        assert!(exposed(&table("00000000:1683", "0A"), &table("00000000:232D", "07")).is_empty());
    }

    /// Ne pas savoir n'est pas « rien d'ouvert ».
    #[test]
    fn an_unreadable_table_is_an_error() {
        for bad in ["tcp", "tcp6", "udp", "udp6"] {
            let without = |kind: io::ErrorKind| {
                exposed_in(|name| {
                    if name == bad {
                        Err(kind.into())
                    } else {
                        Ok(String::new())
                    }
                })
            };
            let refused = without(io::ErrorKind::PermissionDenied).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{bad}");
            // Un noyau sans IPv6 n'a pas ses tables.
            let absent = without(io::ErrorKind::NotFound);
            assert_eq!(absent.is_ok(), bad.ends_with('6'), "{bad}");
        }
    }

    /// Les programmes adverses naissent pendant que le vol du joueur contrôle ses ports.
    #[test]
    fn a_program_starting_never_makes_a_port_look_busy() {
        // Ports de cet essai seul, sous ceux que le système distribue.
        let first = 10_000 + (std::process::id() % 5_000) as u16 * 4;
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..500 {
                    let child = spawn(Command::new("true").stdout(Stdio::piped()));
                    child.unwrap().wait().unwrap();
                }
                done.store(true, Relaxed);
            });
            let mut refused = 0;
            while !done.load(Relaxed) {
                refused += u32::from(free([first, first + 1], [first + 2, first + 3]).is_err());
                // Laisse le verrou à l'autre.
                std::thread::sleep(Duration::from_micros(20));
            }
            assert_eq!(refused, 0);
        });
    }

    #[test]
    fn a_refusal_is_said_in_plain_words() {
        for code in [
            libc::ENOSPC,
            libc::EUSERS,
            libc::EPERM,
            libc::EACCES,
            libc::EMFILE,
        ] {
            let text = explain(io::Error::from_raw_os_error(code)).to_string();
            assert!(!text.contains("os error"), "{text}");
        }
        let full = explain(io::Error::from_raw_os_error(libc::ENOSPC)).to_string();
        assert!(full.contains("réseaux isolés"), "{full}");
    }

    /// Héritée, une prise de l'espace donnerait les moteurs à tout programme lancé par le jeu.
    #[test]
    #[ignore = "réseau isolé"]
    fn no_program_of_the_game_inherits_the_space() {
        let Network::Own(space) = Network::own().unwrap() else {
            unreachable!()
        };
        let all: Vec<_> = (0..STREAMS).map(|_| space.stream().unwrap()).collect();
        // Toutes prêtées : un refus, jamais une copie du jeu.
        assert!(space.stream().is_err());
        let more = [
            space.user.as_raw_fd(),
            space.net.as_raw_fd(),
            space.motors.as_raw_fd(),
        ];
        let copy = Network::Own(space.clone()).motors().unwrap();
        let fds = all
            .iter()
            .map(|s| s.as_raw_fd())
            .chain(more)
            .chain([copy.as_raw_fd()]);
        for fd in fds {
            // SAFETY: appel système sans pointeur.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert_eq!(
                flags & libc::FD_CLOEXEC,
                libc::FD_CLOEXEC,
                "prise {fd} : {flags}"
            );
        }
    }

    #[test]
    fn a_refusal_in_the_child_comes_back() {
        let refused = || Err(io::Error::from_raw_os_error(libc::EPERM));
        let e = from_child(refused).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EPERM));
    }

    /// Écoute dans l'espace, sur un port libre.
    fn listen(space: &Space) -> (TcpListener, u16) {
        // Retirée de la réserve : elle ne sera plus prêtée.
        let taken = space.streams.lock().unwrap().pop().unwrap();
        let fd = OwnedFd::from(Arc::into_inner(taken).unwrap());
        let at = local(0);
        // SAFETY: `at` vit pendant l'appel, avec sa taille.
        unsafe {
            let size = size_of_val(&at) as libc::socklen_t;
            check(libc::bind(fd.as_raw_fd(), (&raw const at).cast(), size)).unwrap();
            check(libc::listen(fd.as_raw_fd(), 200)).unwrap();
        }
        let server = TcpListener::from(fd);
        server.set_nonblocking(false).unwrap();
        let port = server.local_addr().unwrap().port();
        (server, port)
    }

    #[test]
    #[ignore = "réseau isolé"]
    fn only_the_game_reaches_the_space() {
        let network = Network::own().unwrap();
        let Network::Own(space) = &network else {
            unreachable!()
        };
        let (server, port) = listen(space);
        // Plus que la réserve : chaque prise ressert, neuve.
        for _ in 0..4 * STREAMS {
            let game = network.connect(port, LIMIT).unwrap();
            let (mut inside, _) = server.accept().unwrap();
            inside.write_all(b"oui").unwrap();
            let mut answer = [0; 3];
            (&*game).read_exact(&mut answer).unwrap();
            assert_eq!(&answer, b"oui");
        }
        let outside = Network::Shared.connect(port, LIMIT).unwrap_err();
        assert_eq!(outside.kind(), io::ErrorKind::ConnectionRefused);
        // Un autre drone a les mêmes ports, dans son propre espace.
        let other = Network::own().unwrap();
        let refused = other.connect(port, LIMIT).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::ConnectionRefused);
        let at = |n: &Network| n.motors().unwrap().local_addr().unwrap().port();
        assert_eq!([at(&network), at(&other)], [MOTORS_PORT; 2]);
    }
}
