//! Le port de Configurator d'un Betaflight isolé, rendu à cet ordinateur seulement.
//!
//! Un thread à part, à priorité normale : la boucle de vol ne l'attend jamais. Un client à la fois,
//! comme Betaflight. Rien d'autre que 5761 ne passe. Le logiciel de bureau y parle MSP, le site
//! officiel y parle MSP dans un WebSocket.
use crate::msp::CONFIGURATOR_PORT;
use crate::space::{Network, alone, listening};
use crate::web::{Frames, frame, goodbye, welcome};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};

/// Attente la plus longue avant de voir une demande d'arrêt.
const TICK: Duration = Duration::from_millis(50);
/// Un client qui ne lit plus est coupé : il retarderait la fermeture du vol.
const STUCK: Duration = Duration::from_millis(500);
/// Betaflight refuse un client tant qu'il n'a pas oublié le précédent ; il regarde cent fois par
/// seconde.
const FORGET: Duration = Duration::from_millis(100);
/// Débuts permis, MSP v1 et v2. Une page web peut faire envoyer une demande HTTP à cet ordinateur ;
/// Betaflight en sauterait l'en-tête et obéirait au reste. Ni ses en-têtes ni sa méthode, même
/// choisie par la page, ne commencent ainsi : `<` y est interdit (RFC 9110, 5.6.2).
///
/// Configurator demande toujours `MSP_API_VERSION` d'abord : `onOpen` dans `src/js/serial_backend`,
/// `encode_message_v1` dans `src/js/msp`, lus en 10.10.0, 2025.12.2 et 2026.12.2. `#` et l'octet 2 ne
/// viennent qu'ensuite ; seule la copie d'avant un flash commence par `#`, sans objet ici.
const OPENINGS: [&[u8; 3]; 2] = [b"$M<", b"$X<"];
/// Début du site officiel ; `web` vérifie ensuite que c'est bien lui.
const WEB_OPENING: &[u8; 3] = b"GET";
/// Demande du navigateur et premier MSP, page encore en chargement [supposé].
const WEB_PATIENCE: Duration = Duration::from_secs(5);

struct Control {
    stop: AtomicBool,
    /// Dernier Betaflight déclaré prêt. Se connecter pendant un démarrage peut rendre le port muet
    /// pour toujours : celui d'avant est alors mort, et Configurator attend dans la file du système.
    ready: AtomicI32,
    /// Un client parle à Betaflight.
    taken: AtomicBool,
}

/// Arrêté, port rendu, quand la valeur est libérée.
pub(crate) struct Relay {
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Relay {
    /// `pid` : Betaflight, prêt. Erreur : le port est déjà pris sur cet ordinateur, en général.
    pub fn open(network: &Network, pid: i32) -> io::Result<Self> {
        let listener = {
            let _alone = alone();
            TcpListener::bind((Ipv4Addr::LOCALHOST, CONFIGURATOR_PORT))?
        };
        listener.set_nonblocking(true)?;
        let control = Arc::new(Control {
            stop: AtomicBool::new(false),
            ready: AtomicI32::new(pid),
            taken: AtomicBool::new(false),
        });
        let (shared, network) = (control.clone(), network.clone());
        let thread = std::thread::Builder::new()
            .name("configurator".into())
            .spawn(move || serve(&listener, &network, &shared))?;
        Ok(Self {
            control,
            thread: Some(thread),
        })
    }

    pub fn is_taken(&self) -> bool {
        self.control.taken.load(Relaxed)
    }

    /// Betaflight relancé, et prêt.
    pub fn follow(&self, pid: i32) {
        self.control.ready.store(pid, Relaxed);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.control.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn serve(listener: &TcpListener, network: &Network, control: &Control) {
    while !control.stop.load(Relaxed) {
        if !wait([(listener.as_raw_fd(), libc::POLLIN)], TICK)[0] {
            continue;
        }
        if !listening(control.ready.load(Relaxed), CONFIGURATOR_PORT) {
            sleep(TICK);
            continue;
        }
        // Parti pendant l'attente : ne pas déranger Betaflight pour lui.
        let Some(mut client) = accept(listener).filter(|c| !has_left(c)) else {
            continue;
        };
        // Rien n'atteint Betaflight avant ; il a pu redémarrer pendant l'attente.
        let Some(mut speech) = opening(listener, &mut client, control) else {
            continue;
        };
        if !listening(control.ready.load(Relaxed), CONFIGURATOR_PORT) {
            continue;
        }
        if let Ok(inside) = network.connect(CONFIGURATOR_PORT, STUCK) {
            // Coupé d'un côté, coupé de l'autre : Configurator voit Betaflight redémarrer.
            control.taken.store(true, Relaxed);
            let _ = carry(listener, &client, &inside, control, &mut speech);
            control.taken.store(false, Relaxed);
        }
        drop(client);
        sleep(FORGET);
    }
}

fn accept(listener: &TcpListener) -> Option<TcpStream> {
    listener.accept().ok().map(|(client, _)| client)
}

fn has_left(client: &TcpStream) -> bool {
    wait([(client.as_raw_fd(), libc::POLLRDHUP)], Duration::ZERO)[0]
}

/// Comment parle le client.
enum Speech {
    /// MSP nu, comme le logiciel de bureau.
    Plain,
    /// Site officiel : messages en cours, et premiers octets déjà reçus pour Betaflight.
    Web(Frames, Vec<u8>),
}

/// Attend le début du client. `None` : à couper.
fn opening(listener: &TcpListener, client: &mut TcpStream, control: &Control) -> Option<Speech> {
    let known = |seen: &[u8]| {
        let msp = OPENINGS.iter().any(|o| o.starts_with(seen));
        msp || WEB_OPENING.starts_with(seen)
    };
    let start = first_bytes(listener, client, control, known)?;
    if &start == WEB_OPENING {
        greet(listener, client, control).ok().flatten()
    } else {
        Some(Speech::Plain)
    }
}

/// Accueille le site officiel, et attend son premier MSP. Aucune autre page n'a de réponse.
fn greet(
    listener: &TcpListener,
    mut client: &TcpStream,
    control: &Control,
) -> io::Result<Option<Speech>> {
    client.set_nodelay(true)?;
    client.set_write_timeout(Some(STUCK))?;
    let end = Instant::now() + WEB_PATIENCE;
    let (mut request, mut frames, mut first) = (vec![], None::<Frames>, vec![]);
    let mut bytes = [0; 4096];
    while !control.stop.load(Relaxed) && Instant::now() < end {
        let all = [
            (client.as_raw_fd(), libc::POLLIN),
            (listener.as_raw_fd(), libc::POLLIN),
        ];
        let [asked, other] = wait(all, TICK);
        if other {
            drop(accept(listener));
        }
        if !asked {
            continue;
        }
        let n = client.read(&mut bytes)?;
        if n == 0 {
            return Ok(None);
        }
        let mut back = vec![];
        let goes_on = if let Some(frames) = &mut frames {
            frames.take(&bytes[..n], &mut first, &mut back)
        } else {
            request.extend(&bytes[..n]);
            match welcome(&request) {
                Err(()) => return Ok(None),
                Ok(None) => true,
                Ok(Some((answer, used))) => {
                    back = answer;
                    let next = frames.insert(Frames::default());
                    next.take(&request[used..], &mut first, &mut back)
                }
            }
        };
        client.write_all(&back)?;
        let seen = &first[..first.len().min(3)];
        if !goes_on || !OPENINGS.iter().any(|o| o.starts_with(seen)) {
            return Ok(None);
        }
        if seen.len() == 3 {
            return Ok(frames.map(|f| Speech::Web(f, first)));
        }
    }
    Ok(None)
}

/// Trois premiers octets du client, laissés dans sa prise. Ils peuvent venir en plusieurs paquets.
/// `None` dès qu'ils ne sont plus un début connu.
fn first_bytes(
    listener: &TcpListener,
    client: &mut TcpStream,
    control: &Control,
    known: impl Fn(&[u8]) -> bool,
) -> Option<[u8; 3]> {
    let mut start = [0; 3];
    while !control.stop.load(Relaxed) {
        let all = [
            (client.as_raw_fd(), libc::POLLIN),
            (listener.as_raw_fd(), libc::POLLIN),
        ];
        let [asked, other] = wait(all, TICK);
        if let Some(newer) = other.then(|| accept(listener)).flatten()
            && !asked
        {
            // Un client muet ne garde pas la place : le suivant la prend.
            *client = newer;
            continue;
        }
        if !asked {
            continue;
        }
        let n = client.peek(&mut start).unwrap_or(0);
        let seen = &start[..n];
        if seen.is_empty() || !known(seen) {
            return None;
        }
        if seen.len() == start.len() {
            return Some(start);
        }
        if has_left(client) {
            return None;
        }
        // La suite ne réveille pas : le début est déjà là.
        sleep(Duration::from_millis(5));
    }
    None
}

/// Passe les octets dans les deux sens, jusqu'à la fin d'un des côtés.
fn carry(
    listener: &TcpListener,
    mut client: &TcpStream,
    mut inside: &TcpStream,
    control: &Control,
    speech: &mut Speech,
) -> io::Result<()> {
    for side in [client, inside] {
        side.set_nodelay(true)?;
        side.set_write_timeout(Some(STUCK))?;
    }
    if let Speech::Web(_, first) = speech {
        inside.write_all(first)?;
    }
    let mut bytes = [0; 4096];
    while !control.stop.load(Relaxed) {
        let all = [
            (client.as_raw_fd(), libc::POLLIN),
            (inside.as_raw_fd(), libc::POLLIN),
            (listener.as_raw_fd(), libc::POLLIN),
        ];
        let [asked, answered, other] = wait(all, TICK);
        if asked {
            let n = client.read(&mut bytes)?;
            if n == 0 {
                return Ok(());
            }
            if let Speech::Web(frames, _) = speech {
                let (mut to_inside, mut back) = (vec![], vec![]);
                let goes_on = frames.take(&bytes[..n], &mut to_inside, &mut back);
                if inside.write_all(&to_inside).is_err() {
                    return client.write_all(&goodbye());
                }
                client.write_all(&back)?;
                if !goes_on {
                    return Ok(());
                }
            } else {
                inside.write_all(&bytes[..n])?;
            }
        }
        if answered {
            let n = inside.read(&mut bytes).unwrap_or(0);
            match speech {
                Speech::Web(..) if n == 0 => client.write_all(&goodbye())?,
                Speech::Web(..) => client.write_all(&frame(&bytes[..n]))?,
                Speech::Plain => client.write_all(&bytes[..n])?,
            }
            if n == 0 {
                return Ok(());
            }
        }
        if other {
            // Refusé tout de suite, comme par Betaflight.
            drop(accept(listener));
        }
    }
    Ok(())
}

/// Attend un de ces événements ; dit lesquels sont arrivés, une coupure comprise.
fn wait<const N: usize>(all: [(RawFd, i16); N], limit: Duration) -> [bool; N] {
    let mut all = all.map(|(what, events)| libc::pollfd {
        fd: what,
        events,
        revents: 0,
    });
    // SAFETY: `all` vit pendant l'appel, avec sa taille.
    let seen = unsafe { libc::poll(all.as_mut_ptr(), N as _, limit.as_millis() as i32) };
    all.map(|one| seen > 0 && one.revents != 0)
}
