//! Le port de Configurator d'un Betaflight isolé, rendu à cet ordinateur seulement.
//!
//! Un thread à part, à priorité normale : la boucle de vol ne l'attend jamais. Un client à la fois,
//! comme Betaflight. Rien d'autre que 5761 ne passe.
use crate::msp::CONFIGURATOR_PORT;
use crate::space::{Network, alone, listening};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::thread::{JoinHandle, sleep};
use std::time::Duration;

/// Attente la plus longue avant de voir une demande d'arrêt.
const TICK: Duration = Duration::from_millis(50);
/// Un client qui ne lit plus est coupé : il retarderait la fermeture du vol.
const STUCK: Duration = Duration::from_millis(500);
/// Betaflight refuse un client tant qu'il n'a pas oublié le précédent ; il regarde cent fois par
/// seconde.
const FORGET: Duration = Duration::from_millis(100);

struct Control {
    stop: AtomicBool,
    /// Dernier Betaflight déclaré prêt. Se connecter pendant un démarrage peut rendre le port muet
    /// pour toujours : celui d'avant est alors mort, et Configurator attend dans la file du système.
    ready: AtomicI32,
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
        let Some(client) = accept(listener).filter(|c| !has_left(c)) else {
            continue;
        };
        if let Ok(inside) = network.connect(CONFIGURATOR_PORT, STUCK) {
            // Coupé d'un côté, coupé de l'autre : Configurator voit Betaflight redémarrer.
            let _ = carry(listener, &client, &inside, control);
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

/// Passe les octets dans les deux sens, jusqu'à la fin d'un des côtés.
fn carry(
    listener: &TcpListener,
    client: &TcpStream,
    inside: &TcpStream,
    control: &Control,
) -> io::Result<()> {
    for side in [client, inside] {
        side.set_nodelay(true)?;
        side.set_write_timeout(Some(STUCK))?;
    }
    let mut bytes = [0; 4096];
    while !control.stop.load(Relaxed) {
        let all = [
            (client.as_raw_fd(), libc::POLLIN),
            (inside.as_raw_fd(), libc::POLLIN),
            (listener.as_raw_fd(), libc::POLLIN),
        ];
        let [asked, answered, other] = wait(all, TICK);
        for (_, mut from, mut to) in [(asked, client, inside), (answered, inside, client)]
            .into_iter()
            .filter(|(is_ready, ..)| *is_ready)
        {
            let n = from.read(&mut bytes)?;
            if n == 0 {
                return Ok(());
            }
            to.write_all(&bytes[..n])?;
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
