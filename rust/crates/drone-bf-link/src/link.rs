//! Échanges UDP avec Betaflight, appelés à 1 kHz : ni attente, ni allocation.
use crate::packets::{decode_motors, encode_fdm, encode_rc};
use crate::{Fdm, FlightController, LinkError};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

const MOTORS_PORT: u16 = 9002;
const FDM_PORT: u16 = 9003;
const RC_PORT: u16 = 9004;
/// Borne de lecture par appel, bien au-dessus de ce que la file du système peut contenir.
const MAX_READS: usize = 2048;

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
    stats: LinkStats,
}

impl SitlLink {
    pub fn new() -> Result<Self, LinkError> {
        let port = MOTORS_PORT;
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|source| LinkError::PortBusy { port, source })?;
        Self::with(socket, FDM_PORT, RC_PORT)
    }

    fn with(socket: UdpSocket, fdm_port: u16, rc_port: u16) -> Result<Self, LinkError> {
        socket
            .set_nonblocking(true)
            .map_err(LinkError::io("Port des moteurs"))?;
        let to = |port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        Ok(Self {
            socket,
            fdm_to: to(fdm_port),
            rc_to: to(rc_port),
            anchor: None,
            stats: LinkStats::default(),
        })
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

    fn send(&mut self, bytes: &[u8], to: SocketAddrV4) -> bool {
        let sent = self.socket.send_to(bytes, to).is_ok();
        self.stats.send_failures += u64::from(!sent);
        sent
    }
}

impl FlightController for SitlLink {
    /// Un paquet avec NaN ou infini n'est pas envoyé : il fausserait Betaflight pour de bon.
    fn send_fdm(&mut self, fdm: &Fdm) {
        let vectors = [fdm.gyro, fdm.specific_force, fdm.velocity, fdm.position];
        let mut values = vectors.iter().flatten().chain(&fdm.attitude_wxyz);
        if !(fdm.time_s.is_finite() && values.all(|v| v.is_finite())) {
            self.stats.send_failures += 1;
            return;
        }
        let [east, north, _] = fdm.position;
        let anchor = *self.anchor.get_or_insert([east, north]);
        if self.send(&encode_fdm(fdm, anchor), self.fdm_to) {
            self.stats.fdm_sent += 1;
        }
    }

    fn send_rc(&mut self, time_s: f64, channels_us: &[u16; 16]) {
        self.send(&encode_rc(time_s, channels_us), self.rc_to);
    }

    fn poll_motors(&mut self) -> Option<[f32; 4]> {
        let mut last = None;
        // Plus grand qu'un paquet, pour voir une taille fausse.
        let mut buf = [0; 64];
        for _ in 0..MAX_READS {
            let Ok(n) = self.socket.recv(&mut buf) else {
                break;
            };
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

    #[test]
    fn a_nan_is_never_sent() {
        let (betaflight, port) = local();
        betaflight.set_nonblocking(true).unwrap();
        let mut link = SitlLink::with(local().0, port, port).unwrap();
        let mut fdm = Fdm {
            time_s: 0.0,
            gyro: [0.0, f64::NAN, 0.0],
            specific_force: [0.0; 3],
            attitude_wxyz: [1.0, 0.0, 0.0, 0.0],
            velocity: [0.0; 3],
            position: [0.0; 3],
        };
        link.send_fdm(&fdm);
        assert!(betaflight.recv(&mut [0; 200]).is_err());
        fdm.gyro = [0.0; 3];
        link.send_fdm(&fdm);
        assert_eq!(betaflight.recv(&mut [0; 200]).unwrap(), 144);
        assert_eq!((link.stats().fdm_sent, link.stats().send_failures), (1, 1));
    }
}
