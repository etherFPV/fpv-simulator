//! Lecture des réponses MSP utiles au jeu.
use crate::MspError;

/// Numéros permanents des modes de Betaflight.
pub mod mode {
    pub const ARM: u8 = 0;
    pub const ANGLE: u8 = 1;
    pub const HORIZON: u8 = 2;
    /// Modes qui pilotent à la place du joueur : Angle, Horizon, maintien d'altitude, sans tête,
    /// maintien de position, retour GPS, Acro assisté, pilote automatique.
    pub(super) const ASSISTED: [u8; 8] = [ANGLE, HORIZON, 3, 6, 11, 46, 47, 56];
}

/// Raisons qui empêchent d'armer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArmingBlocks(pub u32);

/// Un bit par raison, dans l'ordre de Betaflight.
const REASONS: [&str; 30] = [
    "gyroscope absent",
    "perte de liaison en cours",
    "liaison radio perdue",
    "interrupteur d'armement déjà enclenché au retour de la radio",
    "mode perte de liaison activé par l'interrupteur",
    "décollage incontrôlé détecté : désarmer puis réarmer",
    "crash détecté : désarmer puis réarmer",
    "gaz non bas",
    "drone trop incliné",
    "démarrage en cours, attendre 5 s",
    "interrupteur de pré-armement non enclenché",
    "processeur trop chargé",
    "étalonnage des capteurs en cours",
    "onglet CLI ouvert dans Configurator",
    "menu de réglage ouvert",
    "configuration par télémétrie en cours",
    "Configurator bloque l'armement",
    "mode paralysie actif",
    "position GPS absente",
    "mode de retour GPS actif",
    "télémétrie DShot absente",
    "redémarrage de Betaflight nécessaire",
    "sortie DShot en défaut",
    "accéléromètre non étalonné",
    "protocole moteur désactivé",
    "mode tortue actif",
    "maintien d'altitude actif",
    "maintien de position actif",
    "pilote automatique actif",
    "remettre l'interrupteur d'armement sur désarmé",
];

impl ArmingBlocks {
    pub const RX_LOST: Self = Self(1 << 2);
    pub const THROTTLE: Self = Self(1 << 7);
    pub const ANGLE: Self = Self(1 << 8);
    pub const BOOT_GRACE_TIME: Self = Self(1 << 9);
    pub const CLI: Self = Self(1 << 13);
    pub const ARM_SWITCH: Self = Self(1 << 29);

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Raisons à afficher au pilote.
    pub fn reasons(self) -> impl Iterator<Item = &'static str> {
        (0..32)
            .filter(move |bit| self.0 & (1 << bit) != 0)
            .map(|bit| REASONS.get(bit).copied().unwrap_or("raison inconnue"))
    }
}

/// Attitude estimée par Betaflight, en degrés.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attitude {
    /// Positif : côté droit vers le bas.
    pub roll_deg: f64,
    /// Positif : nez vers le bas, comme dans le repère FLU.
    pub pitch_deg: f64,
    /// Cap depuis le nord, sens horaire, de 0 à 360.
    pub heading_deg: f64,
}

impl FcStatus {
    pub fn armed(&self) -> bool {
        self.active_modes.contains(&mode::ARM)
    }

    pub fn assisted(&self) -> bool {
        self.active_modes.iter().any(|m| mode::ASSISTED.contains(m))
    }
}

impl Attitude {
    /// Angle entre le dessus du drone et la verticale.
    pub fn tilt_deg(self) -> f64 {
        let up = self.roll_deg.to_radians().cos() * self.pitch_deg.to_radians().cos();
        up.clamp(-1.0, 1.0).acos().to_degrees()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FcStatus {
    /// Numéros permanents des modes actifs, voir [`mode`].
    pub active_modes: Vec<u8>,
    pub blocks: ArmingBlocks,
    /// Un réglage modifié attend un redémarrage.
    pub reboot_required: bool,
}

/// Plage d'une voie auxiliaire qui active un mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeRange {
    pub mode: u8,
    /// Indice dans les 16 voies envoyées : 4 pour AUX1.
    pub channel: usize,
    pub min_us: u16,
    pub max_us: u16,
}

const TOO_SHORT: MspError = MspError::BadFrame("réponse trop courte");

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], MspError> {
        let (head, rest) = self.0.split_first_chunk().ok_or(TOO_SHORT)?;
        self.0 = rest;
        Ok(*head)
    }
}

pub(crate) fn parse_status(payload: &[u8], box_ids: &[u8]) -> Result<FcStatus, MspError> {
    let mut r = Reader(payload);
    r.take::<6>()?;
    let mut bits = r.take::<4>()?.to_vec();
    r.take::<5>()?;
    let [extra] = r.take()?;
    for _ in 0..extra {
        bits.extend(r.take::<1>()?);
    }
    r.take::<1>()?;
    let blocks = ArmingBlocks(u32::from_le_bytes(r.take()?));
    let [flags] = r.take()?;
    let active = |i: usize| bits.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0);
    Ok(FcStatus {
        active_modes: (0..box_ids.len())
            .filter(|i| active(*i))
            .map(|i| box_ids[i])
            .collect(),
        blocks,
        reboot_required: flags & 1 != 0,
    })
}

pub(crate) fn parse_attitude(payload: &[u8]) -> Result<Attitude, MspError> {
    let mut r = Reader(payload);
    let mut next = || r.take().map(i16::from_le_bytes).map(f64::from);
    Ok(Attitude {
        roll_deg: next()? / 10.0,
        pitch_deg: next()? / 10.0,
        heading_deg: next()?,
    })
}

/// Plages actives seulement.
pub(crate) fn parse_mode_ranges(payload: &[u8]) -> Result<Vec<ModeRange>, MspError> {
    let (ranges, rest) = payload.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(TOO_SHORT);
    }
    let us = |step: u8| 900 + 25 * u16::from(step);
    let used = ranges.iter().filter(|[_, _, start, end]| start < end);
    Ok(used
        .map(|&[mode, aux, start, end]| ModeRange {
            mode,
            channel: 4 + usize::from(aux),
            min_us: us(start),
            max_us: us(end),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 34 modes déclarés : 32 bits, puis un octet de suite.
    fn status_payload() -> Vec<u8> {
        let mut p = vec![0; 6];
        p.extend(0b101u32.to_le_bytes());
        p.extend([0, 0, 0, 4, 0]);
        p.extend([1, 0b10]);
        p.push(30);
        p.extend(((1u32 << 9) | (1 << 7)).to_le_bytes());
        p.extend([1, 0, 0, 4, 3, 0]);
        p
    }

    #[test]
    fn status_modes_and_blocks() {
        let ids: Vec<u8> = (0..34).map(|i| i + 100).collect();
        let s = parse_status(&status_payload(), &ids).unwrap();
        assert_eq!(s.active_modes, [100, 102, 133]);
        assert!(s.reboot_required);
        assert!(s.blocks.contains(ArmingBlocks::THROTTLE));
        assert!(!s.blocks.contains(ArmingBlocks::RX_LOST));
        assert_eq!(s.blocks.reasons().count(), 2);
    }

    #[test]
    fn every_helping_mode_is_seen() {
        let with = |ids: [u8; 3]| {
            let all: Vec<u8> = ids.into_iter().chain(100..131).collect();
            parse_status(&status_payload(), &all).unwrap().assisted()
        };
        // Bits 0 et 2 actifs : ARM et AIR MODE (28) n'aident pas, un mode éteint non plus.
        assert!(!with([mode::ARM, mode::ANGLE, 28]));
        assert!(with([mode::ARM, 28, mode::ANGLE]));
        assert!(with([mode::ARM, 28, 47]));
    }

    #[test]
    fn short_replies_are_refused() {
        let p = status_payload();
        for n in 0..p.len() - 5 {
            assert!(parse_status(&p[..n], &[0; 34]).is_err(), "{n} octets");
        }
        assert!(parse_attitude(&[0; 5]).is_err());
        assert!(parse_mode_ranges(&[0; 7]).is_err());
    }

    #[test]
    fn an_unknown_block_is_still_shown() {
        assert_eq!(ArmingBlocks(1 << 31).reasons().count(), 1);
    }

    #[test]
    fn unused_mode_ranges_are_skipped() {
        let r = parse_mode_ranges(&[0, 0, 32, 48, 1, 1, 0, 0]).unwrap();
        let arm = ModeRange {
            mode: mode::ARM,
            channel: 4,
            min_us: 1700,
            max_us: 2100,
        };
        assert_eq!(r, [arm]);
    }

    #[test]
    fn tilt_from_horizontal() {
        let a = |roll_deg, pitch_deg| Attitude {
            roll_deg,
            pitch_deg,
            heading_deg: 0.0,
        };
        assert!((a(180.0, 0.0).tilt_deg() - 180.0).abs() < 1e-6);
        assert!((a(3.0, 4.0).tilt_deg() - 5.0).abs() < 0.01);
    }
}
