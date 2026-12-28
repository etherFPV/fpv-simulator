//! Betaflight SITL 4.3.1, celui des vols TII, en programme séparé et au pas à pas.
//!
//! Sa copie est changée dans son seul fichier de plateforme : le temps n'y avance qu'avec nos
//! mesures, et les voies arrivent dans le même paquet. La charge de la machine ne compte donc pas.
use crate::flight::{DT, G};
use glam::DVec3;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Voies en µs : roulis, tangage, gaz, lacet.
pub type Sticks = [f64; 4];

const START: Duration = Duration::from_secs(1);
/// Attente de la réponse à une mesure.
const ANSWER: Duration = Duration::from_secs(5);
/// Armé, Betaflight garde un ralenti de 5,5 %.
const IDLE: f64 = 0.03;

/// Mesure au format 4.3.1 (temps, gyro, accéléromètre, attitude, vitesse, position), puis huit
/// voies, à zéro s'il n'y en a pas de nouvelles. La première voie auxiliaire arme à 1500.
fn packet(time_s: f64, rate: DVec3, sticks: Option<Sticks>, armed: bool) -> [u8; 200] {
    let mut v = [0.0; 25];
    v[0] = time_s;
    // Betaflight change le signe des deux derniers axes.
    (v[1], v[2], v[3]) = (rate.x, -rate.y, -rate.z);
    (v[6], v[7]) = (-G, 1.0);
    if let Some(s) = sticks {
        let aux = [if armed { 1500.0 } else { 1000.0 }, 988.0, 988.0, 988.0];
        let sticks = s.map(|s| s.clamp(988.0, 2012.0).round());
        for (cell, x) in v[17..].iter_mut().zip(sticks.into_iter().chain(aux)) {
            *cell = x;
        }
    }
    let mut out = [0; 200];
    for (cell, v) in out.as_chunks_mut::<8>().0.iter_mut().zip(v) {
        *cell = f64::to_le_bytes(v);
    }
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
    ticks: u64,
    /// Pas de suite, moteurs arrêtés.
    stopped: u64,
}

impl Drop for Sitl {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Sitl {
    /// `workdir` contient `eeprom.bin`, déjà réglé. Rend Betaflight armé, gaz coupés.
    pub fn launch(elf: &Path, workdir: &Path) -> Result<Self, String> {
        let said = |e: std::io::Error| e.to_string();
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 9002)).map_err(said)?;
        udp.set_read_timeout(Some(ANSWER)).map_err(said)?;
        let mut why = String::new();
        // Un paquet envoyé avant l'ouverture de son port est perdu.
        for _ in 0..5 {
            match Self::once(elf, workdir, &udp) {
                Ok(s) => return Ok(s),
                Err(e) => why = e,
            }
        }
        Err(format!("Betaflight ne démarre pas : {why}"))
    }

    fn once(elf: &Path, workdir: &Path, udp: &UdpSocket) -> Result<Self, String> {
        let said = |e: std::io::Error| e.to_string();
        let udp = udp.try_clone().map_err(said)?;
        let child = Command::new(elf)
            .current_dir(workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(said)?;
        sleep(START);
        let mut s = Self {
            child,
            udp,
            ticks: 0,
            stopped: 0,
        };
        // Étalonnage du gyro et délai de grâce, désarmé, puis armement gaz coupés.
        let mut last = [0.0; 4];
        for k in 0..8000 {
            let rc = (k % 10 == 0).then_some([1500.0, 1500.0, 988.0, 1500.0]);
            last = s.exchange(DVec3::ZERO, rc, k >= 6000)?;
        }
        if last.iter().any(|u| *u < IDLE) {
            return Err(format!("Betaflight ne s'arme pas, moteurs à {last:?}"));
        }
        Ok(s)
    }

    /// Un pas de [`DT`] : donne la rotation et les voies nouvelles, rend les commandes.
    pub fn step(&mut self, rate: DVec3, sticks: Option<Sticks>) -> Result<[f64; 4], String> {
        let u = self.exchange(rate, sticks, true)?;
        let still = u.iter().all(|u| *u < IDLE);
        self.stopped = if still { self.stopped + 1 } else { 0 };
        if self.stopped > 200 {
            return Err(format!("désarmé en vol, pas {}", self.ticks));
        }
        Ok(u)
    }

    fn exchange(
        &mut self,
        rate: DVec3,
        sticks: Option<Sticks>,
        armed: bool,
    ) -> Result<[f64; 4], String> {
        let sent = packet(self.ticks as f64 * DT, rate, sticks, armed);
        self.ticks += 1;
        let fault = |e: std::io::Error| format!("pas {} : {e}", self.ticks);
        self.udp
            .send_to(&sent, (Ipv4Addr::LOCALHOST, 9003))
            .map_err(fault)?;
        let mut buf = [0; 64];
        let n = self.udp.recv(&mut buf).map_err(fault)?;
        motors(&buf[..n]).ok_or("commande illisible".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_follow_the_4_3_1_layout_then_the_sticks() {
        let sticks = Some([1501.0, 1502.0, 2100.0, 1504.0]);
        let b = packet(1.5, DVec3::new(0.1, 0.2, 0.3), sticks, true);
        let at = |i: usize| f64::from_le_bytes(b[8 * i..8 * i + 8].try_into().unwrap());
        assert_eq!([at(0), at(1), at(2), at(3)], [1.5, 0.1, -0.2, -0.3]);
        assert_eq!([at(6), at(7)], [-G, 1.0]);
        let sent: Vec<f64> = (17..22).map(at).collect();
        assert_eq!(sent, [1501.0, 1502.0, 2012.0, 1504.0, 1500.0]);
        assert_eq!(packet(0.0, DVec3::ZERO, None, true)[136..], [0; 64]);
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
