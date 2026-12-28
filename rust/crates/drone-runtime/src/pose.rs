//! Poses publiées à l'affichage, et leur interpolation.
use glam::{DQuat, DVec3};

/// Poses gardées : une image en retard de quelques pas reste fluide.
pub const HISTORY: usize = 8;
/// Au-delà, le drone a été téléporté : on n'interpole pas.
const JUMP_M: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseSample {
    /// Numéro du pas de 1 ms.
    pub step: u64,
    pub position: DVec3,
    pub attitude: DQuat,
    pub velocity: DVec3,
    /// Régimes moteur, rad/s.
    pub omega: [f64; 4],
    /// Numéro de la météo qui soufflait, 0 sans météo, et son temps en pas.
    pub weather: (u32, u64),
    /// Temps de jeu, 0 sans mode. Ne recule jamais.
    pub game_ns: u64,
}

impl Default for PoseSample {
    fn default() -> Self {
        Self {
            step: 0,
            position: DVec3::ZERO,
            attitude: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            omega: [0.0; 4],
            weather: (0, 0),
            game_ns: 0,
        }
    }
}

/// Pose au pas `at`, qui peut tomber entre deux pas. `poses` va de la plus ancienne à la plus
/// récente ; hors de l'intervalle, la plus proche est rendue.
pub fn interpolate(poses: &[PoseSample; HISTORY], at: f64) -> PoseSample {
    let newest = poses[HISTORY - 1];
    let Some(i) = poses.iter().position(|p| p.step as f64 > at) else {
        return newest;
    };
    if i == 0 {
        return poses[0];
    }
    let (a, b) = (poses[i - 1], poses[i]);
    if a.position.distance(b.position) > JUMP_M {
        return b;
    }
    let t = (at - a.step as f64) / (b.step - a.step).max(1) as f64;
    PoseSample {
        step: a.step,
        position: a.position.lerp(b.position, t),
        attitude: a.attitude.slerp(b.attitude, t),
        velocity: a.velocity.lerp(b.velocity, t),
        omega: std::array::from_fn(|k| a.omega[k] + t * (b.omega[k] - a.omega[k])),
        weather: a.weather,
        game_ns: a.game_ns + (t * (b.game_ns - a.game_ns) as f64).round() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> [PoseSample; HISTORY] {
        std::array::from_fn(|k| PoseSample {
            step: 100 + k as u64,
            position: DVec3::X * k as f64 * 0.1,
            attitude: DQuat::from_rotation_z(k as f64 * 0.02),
            game_ns: 5_000_000 + k as u64 * 1_000_000,
            ..PoseSample::default()
        })
    }

    #[test]
    fn between_two_steps_and_outside() {
        let p = interpolate(&line(), 103.25);
        assert!((p.position.x - 0.325).abs() < 1e-12);
        assert!((p.attitude.to_scaled_axis().z - 0.065).abs() < 1e-9);
        // Le temps affiché est celui de la pose affichée, pas le plus récent.
        assert_eq!(p.game_ns, 8_250_000);
        assert_eq!(interpolate(&line(), 1.0).step, 100);
        assert_eq!(interpolate(&line(), 1e9).step, 107);
    }

    #[test]
    fn a_teleport_is_not_smoothed() {
        let mut p = line();
        p[7].position = DVec3::X * 50.0;
        let shown = interpolate(&p, 106.5);
        assert_eq!((shown.position.x, shown.game_ns), (50.0, 12_000_000));
    }

    #[test]
    fn game_time_stands_still_in_a_pause() {
        let paused = line().map(|p| PoseSample {
            game_ns: 5_000_000,
            ..p
        });
        for at in [100.4, 103.9, 107.0] {
            assert_eq!(interpolate(&paused, at).game_ns, 5_000_000);
        }
    }
}
