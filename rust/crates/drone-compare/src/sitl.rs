//! Betaflight SITL 4.3.1, celui des vols TII, en programme séparé.
//!
//! Son lien n'est pas celui du jeu : mesures de 136 octets sans pression, voies par MSP sur TCP.
//! Il règle son horloge sur l'heure annoncée : le ralentir évite qu'une machine chargée fausse le
//! calcul.
use crate::flight::{DT, G};
use glam::DVec3;
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Voies en µs : roulis, tangage, gaz, lacet.
pub type Sticks = [f64; 4];

const START: Duration = Duration::from_secs(2);
const ATTEMPTS: usize = 5;
const SET_RAW_RC: u8 = 200;

/// Mesure au format 4.3.1 : temps, gyro, accéléromètre, attitude, vitesse, position.
fn fdm(time_s: f64, rate: DVec3) -> [u8; 136] {
    let mut v = [0.0; 17];
    v[0] = time_s;
    // Betaflight change le signe des deux derniers axes.
    (v[1], v[2], v[3]) = (rate.x, -rate.y, -rate.z);
    (v[6], v[7]) = (-G, 1.0);
    let mut out = [0; 136];
    for (cell, v) in out.as_chunks_mut::<8>().0.iter_mut().zip(v) {
        *cell = f64::to_le_bytes(v);
    }
    out
}

/// Message MSP des voies ; la première voie auxiliaire arme de 1300 à 1700.
fn sticks_message(sticks: &Sticks, armed: bool) -> Vec<u8> {
    let mut body = vec![16, SET_RAW_RC];
    let aux = [if armed { 1500 } else { 1000 }, 988, 988, 988];
    let sticks = sticks.map(|s| s.clamp(988.0, 2012.0).round() as u16);
    for v in sticks.into_iter().chain(aux) {
        body.extend(v.to_le_bytes());
    }
    let check = body.iter().fold(0, |a, b| a ^ b);
    let mut out = b"$M<".to_vec();
    out.extend(body);
    out.push(check);
    out
}

/// Quatre commandes de 0 à 1, dans l'ordre Betaflight.
fn motors(packet: &[u8]) -> Option<[f64; 4]> {
    let sent: [f64; 4] = std::array::from_fn(|i| {
        let cell = packet.get(4 * i..4 * i + 4).unwrap_or(&[0, 0, 192, 127]);
        f64::from(f32::from_le_bytes([cell[0], cell[1], cell[2], cell[3]]))
    });
    (packet.len() == 16 && sent.iter().all(|u| (0.0..=1.0).contains(u)))
        .then_some([sent[3], sent[0], sent[1], sent[2]])
}

pub struct Sitl {
    child: Child,
    udp: UdpSocket,
    msp: TcpStream,
    ticks: u64,
    started: Instant,
    /// Temps réel passé pour un temps simulé.
    slow: f64,
    last: [f64; 4],
    /// Pas sans réponse.
    pub silent: u64,
}

impl Drop for Sitl {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Sitl {
    /// `workdir` contient `eeprom.bin`, déjà réglé. Rend Betaflight armé, gaz coupés.
    pub fn launch(elf: &Path, workdir: &Path, slow: f64) -> Result<Self, String> {
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 9002)).map_err(|e| e.to_string())?;
        udp.set_nonblocking(true).map_err(|e| e.to_string())?;
        let mut why = String::new();
        for _ in 0..ATTEMPTS {
            match Self::once(elf, workdir, &udp, slow) {
                Ok(s) => return Ok(s),
                Err(e) => {
                    eprintln!("Démarrage à refaire : {e}");
                    why = e;
                }
            }
        }
        Err(format!("Betaflight ne démarre pas : {why}"))
    }

    fn once(elf: &Path, workdir: &Path, udp: &UdpSocket, slow: f64) -> Result<Self, String> {
        let said = |e: std::io::Error| e.to_string();
        let mut child = Command::new(elf)
            .current_dir(workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(said)?;
        sleep(START);
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, 5761));
        let msp = match TcpStream::connect_timeout(&at, START) {
            Ok(msp) => msp,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        };
        let mut s = Self {
            child,
            udp: udp.try_clone().map_err(said)?,
            msp,
            ticks: 0,
            started: Instant::now(),
            slow,
            last: [0.0; 4],
            silent: 0,
        };
        s.msp.set_nodelay(true).map_err(said)?;
        s.msp.set_nonblocking(true).map_err(said)?;
        // Étalonnage du gyro et délai de grâce, désarmé, puis armement gaz coupés.
        for k in 0..8000 {
            let rc = (k % 10 == 0).then_some([1500.0, 1500.0, 988.0, 1500.0]);
            s.exchange(DVec3::ZERO, rc, k >= 6000)?;
        }
        if s.last.iter().any(|u| *u < 0.03) {
            return Err(format!("pas armé, moteurs à {:?}", s.last));
        }
        s.silent = 0;
        Ok(s)
    }

    /// Un pas de [`DT`] : donne la rotation et les voies nouvelles, rend les commandes.
    pub fn step(&mut self, rate: DVec3, sticks: Option<Sticks>) -> Result<[f64; 4], String> {
        self.exchange(rate, sticks, true)
    }

    fn exchange(
        &mut self,
        rate: DVec3,
        sticks: Option<Sticks>,
        armed: bool,
    ) -> Result<[f64; 4], String> {
        if let Some(s) = sticks {
            // Les réponses sont lues pour ne pas remplir la file.
            let mut old = [0; 512];
            while matches!(self.msp.read(&mut old), Ok(n) if n > 0) {}
            let sent = self.msp.write_all(&sticks_message(&s, armed));
            if let Err(e) = sent {
                let end = self.child.try_wait();
                return Err(format!(
                    "voies au pas {} : {e}, Betaflight : {end:?}",
                    self.ticks
                ));
            }
        }
        let packet = fdm(self.ticks as f64 * DT, rate);
        self.udp
            .send_to(&packet, (Ipv4Addr::LOCALHOST, 9003))
            .map_err(|e| format!("mesure : {e}"))?;
        self.ticks += 1;
        let due = Duration::from_secs_f64(self.ticks as f64 * DT * self.slow);
        if let Some(wait) = due.checked_sub(self.started.elapsed()) {
            sleep(wait);
        }
        let (mut answered, mut buf) = (false, [0; 64]);
        loop {
            match self.udp.recv(&mut buf) {
                Ok(n) => {
                    self.last = motors(&buf[..n]).ok_or("commande illisible")?;
                    answered = true;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(format!("commandes : {e}")),
            }
        }
        self.silent += u64::from(!answered);
        Ok(self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_follow_the_4_3_1_layout() {
        let b = fdm(1.5, DVec3::new(0.1, 0.2, 0.3));
        let at = |i: usize| f64::from_le_bytes(b[8 * i..8 * i + 8].try_into().unwrap());
        assert_eq!([at(0), at(1), at(2), at(3)], [1.5, 0.1, -0.2, -0.3]);
        assert_eq!([at(6), at(7)], [-G, 1.0]);

        let m = sticks_message(&[1501.0, 1502.0, 2100.0, 1504.0], true);
        assert_eq!(m[..5], *b"$M<\x10\xC8");
        let channel = |i: usize| u16::from_le_bytes([m[5 + 2 * i], m[6 + 2 * i]]);
        let sent: Vec<u16> = (0..5).map(channel).collect();
        assert_eq!(sent, [1501, 1502, 2012, 1504, 1500]);
        assert_eq!(m[3..].iter().fold(0, |a, b| a ^ b), 0);
    }

    /// SITL range les moteurs pour Gazebo : le premier de Betaflight est le dernier du paquet.
    #[test]
    fn motors_come_back_in_betaflight_order() {
        let packet = |v: [f32; 4]| v.map(f32::to_le_bytes).concat();
        let got = motors(&packet([0.25, 0.5, 0.75, 0.0])).unwrap();
        assert_eq!(got, [0.0, 0.25, 0.5, 0.75]);
        assert_eq!(motors(&packet([0.25, 0.5, 0.75, f32::NAN])), None);
        assert_eq!(motors(&[0; 12]), None);
    }
}
