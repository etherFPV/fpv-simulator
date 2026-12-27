//! Capteurs vus par Betaflight.
use crate::state::State;
use drone_params::DroneParams;
use glam::{DQuat, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::f64::consts::TAU;

/// Une unité « g » de Betaflight, m/s².
const STANDARD_G: f64 = 9.80665;
const GYRO_RANGE: f64 = 2000.0 * TAU / 360.0;
const ACCEL_RANGE: f64 = 16.0 * STANDARD_G;
const GYRO_CUTOFF_HZ: f64 = 400.0;
/// Sous cette gravité, l'accéléromètre n'est plus corrigé.
const MIN_GRAVITY: f64 = 0.5;

/// Écarts-types du bruit, à la cadence des paquets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorNoise {
    /// rad/s
    pub gyro: f64,
    /// m/s²
    pub accel: f64,
    /// m
    pub altitude: f64,
}

impl SensorNoise {
    pub const NONE: Self = Self {
        gyro: 0.0,
        accel: 0.0,
        altitude: 0.0,
    };
}

impl Default for SensorNoise {
    fn default() -> Self {
        Self {
            gyro: 0.1f64.to_radians(),
            accel: 0.05,
            altitude: 0.1,
        }
    }
}

/// Ce que Betaflight reçoit, en FLU et ENU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorFrame {
    pub gyro: DVec3,
    /// Ramenée à 1 g au repos, quelle que soit la planète.
    pub specific_force: DVec3,
    pub attitude: DQuat,
    pub velocity: DVec3,
    pub position: DVec3,
}

/// Copiable avec l'état : un rejeu redonne le même bruit.
#[derive(Clone, Debug, PartialEq)]
pub struct Sensors {
    pub(crate) rng: ChaCha8Rng,
    noise: SensorNoise,
    pub(crate) gyro: DVec3,
    pub(crate) accel_sum: DVec3,
    pub(crate) count: f64,
}

impl Sensors {
    pub fn new(seed: u64, noise: SensorNoise) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
            noise,
            gyro: DVec3::ZERO,
            accel_sum: DVec3::ZERO,
            count: 0.0,
        }
    }

    /// À appeler après chaque sous-pas.
    pub fn accumulate(&mut self, p: &DroneParams, s: &State, dt: f64) {
        let w = s.omega_body(p);
        let r = DVec3::from_array(p.body.imu_pos_m);
        self.accel_sum += s.specific_force + s.angular_accel.cross(r) + w.cross(w.cross(r));
        self.count += 1.0;
        self.gyro += (w - self.gyro) * -(-dt * TAU * GYRO_CUTOFF_HZ).exp_m1();
    }

    /// Efface le passé et prend `s` comme régime établi, filtre compris.
    pub fn settle(&mut self, p: &DroneParams, s: &State) {
        (self.accel_sum, self.count) = (DVec3::ZERO, 0.0);
        self.accumulate(p, s, f64::INFINITY);
    }

    /// Mesure pour un paquet : moyenne des accélérations depuis le paquet précédent.
    pub fn sample(&mut self, s: &State, gravity: f64) -> SensorFrame {
        let mean = self.accel_sum / self.count.max(1.0);
        (self.accel_sum, self.count) = (DVec3::ZERO, 0.0);
        let k = if gravity < MIN_GRAVITY {
            1.0
        } else {
            STANDARD_G / gravity
        };
        let noise = self.noise;
        let limit = |v: DVec3, max: f64| v.clamp(DVec3::splat(-max), DVec3::splat(max));
        SensorFrame {
            gyro: limit(self.gyro + self.normal3() * noise.gyro, GYRO_RANGE),
            specific_force: limit(mean * k + self.normal3() * noise.accel, ACCEL_RANGE),
            attitude: s.attitude,
            velocity: s.velocity,
            position: s.position + DVec3::Z * (self.normal3().z * noise.altitude),
        }
    }

    fn normal3(&mut self) -> DVec3 {
        DVec3::new(self.normal(), self.normal(), self.normal())
    }

    /// Loi normale centrée réduite (Box et Muller).
    fn normal(&mut self) -> f64 {
        let mut unit = || (self.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        let (a, b) = (1.0 - unit(), unit());
        (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
    }
}
