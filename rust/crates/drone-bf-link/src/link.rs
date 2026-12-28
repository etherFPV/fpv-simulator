//! Échanges UDP avec Betaflight, appelés à 1 kHz : ni attente, ni allocation.
use crate::packets::{decode_motors, encode_fdm, encode_rc};
use crate::space::{FDM_PORT, MOTORS_PORT, Network, RC_PORT};
use crate::{Fdm, FlightController, LinkError};
use std::io;
use std::mem::zeroed;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::os::fd::AsRawFd;
use std::time::{SystemTime, UNIX_EPOCH};

/// Borne de lecture par appel, bien au-dessus de ce que la file du système peut contenir.
const MAX_READS: usize = 2048;

/// Cadence des mesures, en ns.
const PERIOD_NS: i64 = 1_000_000;
/// Temps mis à corriger l'essentiel d'un écart de phase. Pris dix fois plus long que le dixième de
/// seconde sur lequel Betaflight lisse sa vitesse d'horloge, par prudence : limite non cherchée.
const LOCK_NS: f64 = 1e9;

/// Compteurs depuis la création.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkStats {
    pub fdm_sent: u64,
    pub motors_received: u64,
    /// Paquets moteur refusés : taille fausse ou valeur hors de 0 à 1.
    pub motors_rejected: u64,
    /// Paquets non envoyés : refus du système, ou mesure qui n'est pas un nombre fini.
    pub send_failures: u64,
}

/// Liaison UDP. Une seule sert à plusieurs lancements successifs de Betaflight.
pub struct SitlLink {
    socket: UdpSocket,
    fdm_to: SocketAddrV4,
    rc_to: SocketAddrV4,
    anchor: Option<[f64; 2]>,
    /// Envoi de la dernière mesure, à l'heure du système, en ns.
    sent_ns: i64,
    /// Délai de la dernière réponse après cet envoi, en ns.
    phase_ns: Option<i64>,
    /// Vitesse donnée à l'horloge de Betaflight, 1 à l'heure juste.
    rate: f64,
    /// Temps simulé de la dernière mesure, puis temps annoncé à Betaflight.
    times_s: Option<[f64; 2]>,
    stats: LinkStats,
}

impl SitlLink {
    /// `network` : le même que celui de Betaflight.
    pub fn new(network: &Network) -> Result<Self, LinkError> {
        let port = MOTORS_PORT;
        let busy = |source| LinkError::PortBusy { port, source };
        let socket = network.motors().map_err(busy)?;
        Self::with(socket, FDM_PORT, RC_PORT)
    }

    fn with(socket: UdpSocket, fdm_port: u16, rc_port: u16) -> Result<Self, LinkError> {
        socket
            .set_nonblocking(true)
            .map_err(LinkError::io("Port des moteurs"))?;
        stamp_arrivals(&socket).map_err(LinkError::io("Heure d'arrivée des commandes"))?;
        let to = |port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let mut link = Self {
            socket,
            fdm_to: to(fdm_port),
            rc_to: to(rc_port),
            anchor: None,
            sent_ns: 0,
            phase_ns: None,
            rate: 1.0,
            times_s: None,
            stats: LinkStats::default(),
        };
        // Un espace isolé garde sa prise d'un vol à l'autre : les ordres du vol d'avant y attendent.
        link.poll_motors();
        link.stats = LinkStats::default();
        Ok(link)
    }

    /// À appeler après chaque relance de Betaflight : il reprend le premier paquet comme origine
    /// GPS, et les commandes de l'ancien processus ne comptent plus.
    pub fn on_restart(&mut self) {
        self.anchor = None;
        self.poll_motors();
    }

    pub fn stats(&self) -> LinkStats {
        self.stats
    }

    /// Temps à écrire dans le paquet pour que Betaflight réponde au milieu du pas.
    ///
    /// Sa boucle suit sa propre horloge, plus lente d'environ 45 µs par seconde. Sans correction,
    /// elle finit par croiser nos envois : il lit alors deux mesures pour un calcul, ou une
    /// mesure pour deux, et des réponses manquent. Il règle cette horloge sur l'heure des
    /// paquets, et ne s'en sert à rien d'autre : on l'avance ou la retarde de 0,05 % au plus.
    fn announced(&mut self, time_s: f64) -> f64 {
        if let Some(phase) = self.phase_ns.take() {
            let late = phase.rem_euclid(PERIOD_NS) - PERIOD_NS / 2;
            self.rate = 1.0 + late as f64 / LOCK_NS;
        }
        let [last, told] = self.times_s.unwrap_or([time_s; 2]);
        let told = told + (time_s - last) * self.rate;
        self.times_s = Some([time_s, told]);
        told
    }

    fn send(&mut self, bytes: &[u8], to: SocketAddrV4) -> bool {
        let sent = self.socket.send_to(bytes, to).is_ok();
        self.stats.send_failures += u64::from(!sent);
        sent
    }
}

impl FlightController for SitlLink {
    /// Un paquet avec NaN ou infini n'est pas envoyé : il fausserait Betaflight pour de bon.
    fn send_fdm(&mut self, fdm: &Fdm) {
        if !fdm.is_finite() {
            self.stats.send_failures += 1;
            return;
        }
        let [east, north, _] = fdm.position;
        let anchor = *self.anchor.get_or_insert([east, north]);
        let time_s = self.announced(fdm.time_s);
        self.sent_ns = now_ns();
        if self.send(&encode_fdm(&Fdm { time_s, ..*fdm }, anchor), self.fdm_to) {
            self.stats.fdm_sent += 1;
        }
    }

    fn send_rc(&mut self, time_s: f64, channels_us: &[u16; 16]) {
        self.send(&encode_rc(time_s, channels_us), self.rc_to);
    }

    fn poll_motors(&mut self) -> Option<[f32; 4]> {
        let mut last = None;
        self.phase_ns = None;
        // Plus grand qu'un paquet, pour voir une taille fausse.
        let mut buf = [0; 64];
        for _ in 0..MAX_READS {
            let Some((n, at_ns)) = receive(&self.socket, &mut buf) else {
                break;
            };
            self.phase_ns = at_ns.map(|t| t - self.sent_ns);
            match decode_motors(&buf[..n]) {
                Some(motors) => {
                    self.stats.motors_received += 1;
                    last = Some(motors);
                }
                None => self.stats.motors_rejected += 1,
            }
        }
        last
    }
}

fn now_ns() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_nanos() as i64)
}

/// Le système note l'heure d'arrivée de chaque paquet : la boucle, elle, ne le lit qu'au pas
/// suivant.
fn stamp_arrivals(socket: &UdpSocket) -> io::Result<()> {
    let on: libc::c_int = 1;
    // SAFETY: `on` vit pendant l'appel et sa taille est donnée.
    let done = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_TIMESTAMPNS,
            (&raw const on).cast(),
            size_of_val(&on) as u32,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Paquet suivant : sa taille et son heure d'arrivée. `None` : file vide.
fn receive(socket: &UdpSocket, buf: &mut [u8]) -> Option<(usize, Option<i64>)> {
    let mut control = [0u64; 8];
    // SAFETY: `message` ne désigne que des variables qui vivent pendant l'appel, avec leurs
    // tailles ; les en-têtes lus ensuite sont ceux que le système vient d'écrire dans `control`.
    unsafe {
        let mut data = libc::iovec {
            iov_base: buf.as_mut_ptr().cast(),
            iov_len: buf.len(),
        };
        let mut message: libc::msghdr = zeroed();
        message.msg_iov = &raw mut data;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&control) as _;
        let n = libc::recvmsg(socket.as_raw_fd(), &mut message, 0);
        let n = usize::try_from(n).ok()?;
        let header = libc::CMSG_FIRSTHDR(&message);
        let stamped = !header.is_null()
            && (*header).cmsg_level == libc::SOL_SOCKET
            && (*header).cmsg_type == libc::SCM_TIMESTAMPNS;
        let at = stamped.then(|| {
            let t: libc::timespec = libc::CMSG_DATA(header)
                .cast::<libc::timespec>()
                .read_unaligned();
            t.tv_sec * 1_000_000_000 + t.tv_nsec
        });
        Some((n, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local() -> (UdpSocket, u16) {
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = s.local_addr().unwrap().port();
        (s, port)
    }
    fn motors(v: f32) -> Vec<u8> {
        [v; 4].iter().flat_map(|m| m.to_le_bytes()).collect()
    }

    #[test]
    fn poll_empties_the_queue_and_keeps_the_last_good_command() {
        let (socket, port) = local();
        let (betaflight, _) = local();
        let mut link = SitlLink::with(socket, 1, 1).unwrap();
        assert_eq!(link.poll_motors(), None);
        for bytes in [motors(0.1), motors(0.2), motors(f32::NAN), vec![0; 17]] {
            betaflight
                .send_to(&bytes, (Ipv4Addr::LOCALHOST, port))
                .unwrap();
        }
        assert_eq!(link.poll_motors(), Some([0.2; 4]));
        let arrived = link.phase_ns.expect("heure d'arrivée");
        assert!((0..5_000_000_000).contains(&(now_ns() - arrived)));
        assert_eq!(link.poll_motors(), None);
        let s = link.stats();
        assert_eq!((s.motors_received, s.motors_rejected), (2, 2));

        // Après une relance, l'ancienne commande est oubliée.
        betaflight
            .send_to(&motors(0.9), (Ipv4Addr::LOCALHOST, port))
            .unwrap();
        link.on_restart();
        assert_eq!(link.poll_motors(), None);
    }

    /// Betaflight simulé : horloge lente de 45 µs par seconde, réglée sur la moyenne des 100
    /// derniers paquets. Il part d'un croisement et ne doit plus y revenir, même après une pause.
    #[test]
    fn answers_settle_in_the_middle_of_the_step() {
        let mut link = SitlLink::with(local().0, 1, 1).unwrap();
        let (mut time_s, mut told, mut speed) = (0.0, link.announced(0.0), 1.0);
        let mut phase_ns = 990_000.0;
        for k in 0..120_000 {
            let paused = (60_000..61_000).contains(&k);
            link.phase_ns = (!paused).then_some(phase_ns as i64);
            time_s += if paused { 1e-9 } else { 1e-3 };
            let now = link.announced(time_s);
            assert!(now > told, "pas {k} : le temps recule");
            if !paused {
                speed += (((now - told) / 1e-3) - speed) * 0.01;
                phase_ns += 1e6 * (1.0 - speed) + 45.0;
            }
            told = now;
            if k > 5_000 {
                assert!((400e3..600e3).contains(&phase_ns), "pas {k} : {phase_ns}");
            }
        }
        // Betaflight reste à l'heure : l'avance annoncée ne fait que compenser son retard.
        assert!((told - time_s).abs() < 0.01, "{}", told - time_s);
    }

    /// Le délai est encadré par nos propres relevés : une machine chargée élargit l'encadrement
    /// sans fausser l'essai. Une seconde entre deux mesures rend la correction bien visible.
    #[test]
    fn packets_carry_the_corrected_time() {
        let ((betaflight, fdm_port), (socket, port)) = (local(), local());
        let mut link = SitlLink::with(socket, fdm_port, 1).unwrap();
        let mut fdm = still();
        let written = || {
            let mut packet = [0; 200];
            betaflight.recv(&mut packet).unwrap();
            f64::from_le_bytes(packet[..8].try_into().unwrap())
        };
        let mut told = 0.0;
        for delay_us in [100, 300, 700] {
            let before = now_ns();
            link.send_fdm(&fdm);
            let after = now_ns();
            assert_eq!(written(), told);

            std::thread::sleep(std::time::Duration::from_micros(delay_us));
            let answer = now_ns();
            betaflight
                .send_to(&motors(0.5), (Ipv4Addr::LOCALHOST, port))
                .unwrap();
            assert!(link.poll_motors().is_some());
            let phase = link.phase_ns.expect("heure d'arrivée");
            assert!((answer - after..=now_ns() - before).contains(&phase));

            // Réponse après le milieu du pas : horloge avancée. Avant : retardée.
            told += 1.0 + (phase % 1_000_000 - 500_000) as f64 / 1e9;
            fdm.time_s += 1.0;
        }
        link.send_fdm(&fdm);
        assert_eq!(written(), told);
    }

    fn still() -> Fdm {
        Fdm {
            time_s: 0.0,
            gyro: [0.0; 3],
            specific_force: [0.0; 3],
            attitude_wxyz: [1.0, 0.0, 0.0, 0.0],
            velocity: [0.0; 3],
            position: [0.0; 3],
        }
    }

    #[test]
    fn a_nan_is_never_sent() {
        let (betaflight, port) = local();
        betaflight.set_nonblocking(true).unwrap();
        let mut link = SitlLink::with(local().0, port, port).unwrap();
        let mut fdm = still();
        fdm.gyro[1] = f64::NAN;
        link.send_fdm(&fdm);
        assert!(betaflight.recv(&mut [0; 200]).is_err());
        fdm.gyro = [0.0; 3];
        link.send_fdm(&fdm);
        assert_eq!(betaflight.recv(&mut [0; 200]).unwrap(), 144);
        assert_eq!((link.stats().fdm_sent, link.stats().send_failures), (1, 1));
    }
}
