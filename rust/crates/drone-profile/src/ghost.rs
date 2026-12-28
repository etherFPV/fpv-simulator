//! Trajectoire d'un tour, pour la rejouer en transparence.
//!
//! Fichier, petit-boutiste : `DSGH`, version `u32`, taille `u32` des conditions du vol, ces
//! conditions en JSON, puis 24 octets par pose : temps depuis la ligne en µs `u32`, position
//! `3 × f32`, attitude `4 × i16` (w, x, y, z). Dix minutes : 1,44 Mo.
use crate::Conditions;
use glam::{DQuat, DVec3, Vec3};

const MAGIC: &[u8; 4] = b"DSGH";
const VERSION: u32 = 2;
const HEADER: usize = 12;
const POSE: usize = 24;
/// 100 poses par seconde.
const PERIOD_US: u32 = 10_000;
/// Arrondis du temps permis entre deux poses.
const JITTER_US: u32 = 10;
/// Une heure. Au-delà, le fantôme s'arrête.
const MAX_POSES: usize = 360_000;
/// Fichier : une heure de poses, et de la place pour les conditions du vol. 8,7 Mo.
pub(crate) const MAX_BYTES: usize = HEADER + (64 << 10) + POSE * MAX_POSES;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    us: u32,
    position: Vec3,
    attitude: [i16; 4],
}

impl Pose {
    fn quat(&self) -> DQuat {
        let [w, x, y, z] = self.attitude.map(f64::from);
        DQuat::from_xyzw(x, y, z, w).normalize()
    }
}

/// Positions depuis le départ, temps depuis le passage de la ligne.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ghost {
    poses: Vec<Pose>,
}

impl Ghost {
    /// Ajoute une pose. Ignorée si elle suit la dernière de moins de 10 ms, ou si elle n'est pas
    /// finie : l'appelant peut donner toutes celles qu'il a.
    pub fn push(&mut self, lap_ns: u64, position: DVec3, attitude: DQuat) {
        let Ok(us) = u32::try_from(lap_ns / 1000) else {
            return;
        };
        let early = |p: &Pose| us < p.us.saturating_add(PERIOD_US - JITTER_US);
        let position = position.as_vec3();
        let unit = attitude.normalize();
        if self.poses.last().is_some_and(early)
            || self.poses.len() == MAX_POSES
            || !position.is_finite()
            || !unit.is_finite()
        {
            return;
        }
        let attitude =
            [unit.w, unit.x, unit.y, unit.z].map(|v| (v * f64::from(i16::MAX)).round() as i16);
        self.poses.push(Pose {
            us,
            position,
            attitude,
        });
    }

    /// Pose à cet instant du tour. `None` avant et après le tour enregistré. La ligne tombe entre
    /// deux poses : on prolonge d'une période à chaque bout.
    pub fn at(&self, lap_ns: u64) -> Option<(DVec3, DQuat)> {
        let us = lap_ns as f64 / 1000.0;
        let last = self.poses.len().checked_sub(2)?;
        let after = self.poses.partition_point(|p| f64::from(p.us) <= us);
        let i = after.saturating_sub(1).min(last);
        let (a, b) = (&self.poses[i], &self.poses[i + 1]);
        let (start, end) = (f64::from(a.us), f64::from(b.us));
        let reach = f64::from(PERIOD_US);
        if us < start - reach || us > end + reach {
            return None;
        }
        let t = (us - start) / (end - start);
        Some((
            a.position.as_dvec3().lerp(b.position.as_dvec3(), t),
            a.quat().lerp(b.quat(), t),
        ))
    }

    pub(crate) fn to_bytes(&self, c: &Conditions) -> Vec<u8> {
        let flown = serde_json::to_vec(&c.normal()).expect("texte et nombres");
        let mut out = Vec::with_capacity(HEADER + flown.len() + POSE * self.poses.len());
        out.extend(MAGIC);
        out.extend(VERSION.to_le_bytes());
        out.extend((flown.len() as u32).to_le_bytes());
        out.extend(flown);
        for p in &self.poses {
            out.extend(p.us.to_le_bytes());
            out.extend(p.position.to_array().iter().flat_map(|v| v.to_le_bytes()));
            out.extend(p.attitude.iter().flat_map(|v| v.to_le_bytes()));
        }
        out
    }

    pub(crate) fn from_bytes(bytes: &[u8], c: &Conditions) -> Result<Self, &'static str> {
        let (header, body) = bytes.split_at_checked(HEADER).ok_or("fichier trop court")?;
        if &header[..4] != MAGIC {
            return Err("ce n'est pas un fantôme");
        }
        if header[4..8] != VERSION.to_le_bytes() {
            return Err("écrit par une autre version du jeu");
        }
        let size = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let (flown, body) = body
            .split_at_checked(size as usize)
            .ok_or("fichier trop court")?;
        let flown = serde_json::from_slice(flown).map_err(|_| "conditions illisibles")?;
        if let Some(why) = c.refusal(&flown) {
            return Err(why);
        }
        let (poses, rest) = body.as_chunks::<POSE>();
        if !rest.is_empty() || poses.len() > MAX_POSES {
            return Err("taille impossible");
        }
        let word = |p: &[u8; POSE], at: usize| [p[at], p[at + 1], p[at + 2], p[at + 3]];
        let half = |p: &[u8; POSE], at: usize| i16::from_le_bytes([p[at], p[at + 1]]);
        let poses: Vec<Pose> = poses
            .iter()
            .map(|p| Pose {
                us: u32::from_le_bytes(word(p, 0)),
                position: Vec3::from_array([4, 8, 12].map(|at| f32::from_le_bytes(word(p, at)))),
                attitude: [16, 18, 20, 22].map(|at| half(p, at)),
            })
            .collect();
        let sound = |p: &Pose| p.position.is_finite() && p.attitude != [0; 4];
        if !poses.iter().all(sound) || !poses.is_sorted_by(|a, b| a.us < b.us) {
            return Err("pose impossible");
        }
        Ok(Self { poses })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conditions() -> Conditions {
        Conditions {
            map_hash: "carte".into(),
            rules_blake3: "règles".into(),
            params_blake3: "drone".into(),
            physics_version: "1.0.0".into(),
            flight: "acro".into(),
            device: crate::RADIO.into(),
            world: "etherfpv.base/terre".into(),
            weather: None,
            damage: crate::DAMAGE_OFF.into(),
            damage_hash: None,
        }
    }

    #[test]
    fn impossible_files_are_refused() {
        let mut ghost = Ghost::default();
        for k in 0..3 {
            ghost.push(k * 10_000_000, DVec3::X, DQuat::IDENTITY);
        }
        let c = conditions();
        let good = ghost.to_bytes(&c);
        assert_eq!(Ghost::from_bytes(&good, &c), Ok(ghost));
        let first = good.len() - 3 * POSE;
        let changed = |at: usize, with: &[u8]| {
            let mut bytes = good.clone();
            bytes[at..at + with.len()].copy_from_slice(with);
            bytes
        };
        let bad = [
            vec![],
            good[..good.len() - 1].to_vec(),
            changed(0, b"X"),
            changed(4, &1u32.to_le_bytes()),
            // Conditions plus longues que le fichier, puis illisibles.
            changed(8, &u32::MAX.to_le_bytes()),
            changed(HEADER, b"]"),
            // Position NaN, attitude nulle, temps qui recule.
            changed(first + 4, &f32::NAN.to_le_bytes()),
            changed(first + 16, &[0; 8]),
            changed(first, &u32::MAX.to_le_bytes()),
        ];
        for (n, bytes) in bad.iter().enumerate() {
            assert!(Ghost::from_bytes(bytes, &c).is_err(), "cas {n}");
        }
    }
}
