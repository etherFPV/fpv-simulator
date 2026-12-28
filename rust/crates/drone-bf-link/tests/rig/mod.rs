//! Banc d'essai : le vrai Betaflight face à un corps dont on impose la rotation.
use drone_bf_link::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const G: f64 = 9.80665;
pub const LOW: u16 = 1000;
pub const MID: u16 = 1500;
pub const HIGH: u16 = 2000;

pub fn never() -> bool {
    false
}

/// Dossier neuf, sous le dossier de compilation.
pub fn paths(name: &str) -> SitlPaths {
    let workdir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("sitl")
        .join(name);
    let _ = std::fs::remove_dir_all(&workdir);
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    SitlPaths {
        elf: repo.join("external/betaflight/obj/main/betaflight_SITL.elf"),
        settings: include_str!(
            "../../../../../extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt"
        )
        .into(),
        workdir,
    }
}

pub fn msp(port: u16) -> MspClient {
    MspClient::connect(port, Duration::from_millis(500)).unwrap()
}

/// Produit de quaternions, w en premier.
fn mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let ([aw, ax, ay, az], [bw, bx, by, bz]) = (a, b);
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

pub struct Rig {
    _process: SitlProcess,
    pub link: SitlLink,
    pub fdm: Fdm,
    pub channels: [u16; 16],
    pub motors: [f32; 4],
    /// Plus long retard d'un pas pendant une rotation. Betaflight règle son horloge sur le rythme
    /// des pas : un arrêt de la machine fausse l'angle qu'il calcule.
    pub late: Duration,
}

impl Rig {
    /// Posé à plat, nez au cap donné (degrés, sens horaire depuis le nord).
    pub fn start(paths: &SitlPaths, heading_deg: f64) -> Self {
        Self::start_in(&Network::Shared, paths, heading_deg)
    }

    pub fn start_in(network: &Network, paths: &SitlPaths, heading_deg: f64) -> Self {
        let process = SitlProcess::launch_in(network, paths, &never).unwrap();
        let half = (90.0 - heading_deg).to_radians() / 2.0;
        let mut channels = [LOW; 16];
        (channels[0], channels[1], channels[3]) = (MID, MID, MID);
        Self {
            _process: process,
            link: SitlLink::new(network).unwrap(),
            fdm: Fdm {
                time_s: 0.0,
                gyro: [0.0; 3],
                specific_force: [0.0, 0.0, G],
                attitude_wxyz: [half.cos(), 0.0, 0.0, half.sin()],
                velocity: [0.0; 3],
                position: [0.0; 3],
            },
            channels,
            motors: [0.0; 4],
            late: Duration::ZERO,
        }
    }

    /// Un pas de 1 ms, sans attendre : rotation imposée et accéléromètre cohérent.
    pub fn step(&mut self) {
        let [x, y, z] = self.fdm.gyro.map(|w| w * 0.5e-3);
        let q = mul(self.fdm.attitude_wxyz, [1.0, x, y, z]);
        let norm = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        let q = q.map(|v| v / norm);
        self.fdm.attitude_wxyz = q;
        // La verticale du monde, vue du corps.
        let [w, x, y, z] = q;
        let up = [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ];
        self.fdm.specific_force = up.map(|u| u * G);
        self.fdm.time_s += 1e-3;
        if let Some(m) = self.link.poll_motors() {
            self.motors = m;
        }
        self.link.send_fdm(&self.fdm);
        self.link.send_rc(self.fdm.time_s, &self.channels);
    }

    /// Tourne à `gyro_deg` °/s pendant `seconds`, en temps réel.
    pub fn run(&mut self, seconds: f64, gyro_deg: [f64; 3]) {
        self.fdm.gyro = gyro_deg.map(f64::to_radians);
        let mut next = Instant::now();
        for _ in 0..(seconds * 1000.0) as u32 {
            next += Duration::from_millis(1);
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            if gyro_deg != [0.0; 3] {
                self.late = self.late.max(next.elapsed());
            }
            self.step();
        }
        self.fdm.gyro = [0.0; 3];
    }

    pub fn arm(&mut self) {
        self.run(5.5, [0.0; 3]);
        self.channels[4] = HIGH;
        self.run(0.3, [0.0; 3]);
        assert!(msp(GAME_PORT).status().unwrap().armed());
    }
}
