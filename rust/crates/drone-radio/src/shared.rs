//! Publication de l'état, du thread de lecture vers la simulation, sans verrou.
//!
//! L'écrivain unique remplit des cases à tour de rôle, puis annonce la dernière. Un
//! lecteur ne recommence que s'il se fait dépasser d'un tour complet pendant sa copie.
//! Il n'attend jamais un écrivain interrompu au milieu d'une écriture.

use crate::mapper::{ArmBlock, Owner, OwnerRefusal, ResumeBlock};
use crate::raw::RawState;
use std::sync::atomic::{AtomicU64, Ordering, fence};

/// Dernier état connu de la radio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RadioStatus {
    pub connected: bool,
    /// L'appareil est là, mais le système refuse son ouverture.
    pub access_denied: bool,
    /// L'appareil est réservé : toujours demandé pour une radio, jamais pour une manette.
    pub grabbed: bool,
    /// Le filtre `fuzz` du pilote est à 0. Sinon, les petits mouvements sont perdus.
    pub fuzz_cleared: bool,
    pub raw: RawState,
    /// Voies à envoyer. `None` : ne rien envoyer, Betaflight fait son vrai failsafe.
    pub channels: Option<[u16; 16]>,
    pub owner: Owner,
    /// Une demande de changement de destinataire n'est pas encore traitée.
    pub owner_pending: bool,
    /// Raison du refus de la dernière demande.
    pub owner_refusal: Option<OwnerRefusal>,
    /// Ce qui empêche l'armement en ce moment.
    pub arm_block: Option<ArmBlock>,
    /// Gaz du pilote, même au menu ; 0 : inconnus.
    pub throttle_us: u16,
    /// Pause en vol : où remettre les gaz ; 0 : rien à réaligner.
    pub held_throttle_us: u16,
    /// Position réelle des commandes après étalonnage, même au menu.
    pub pilot: Option<[u16; 16]>,
    /// Ce qui manque pour reprendre un vol en pause.
    pub resume_block: Option<ResumeBlock>,
    /// Reprendre couperait les moteurs en l'air.
    pub resume_disarms: bool,
    /// Appuis comptés depuis le début : un changement est un nouvel appui.
    pub pause_presses: u32,
    pub respawn_presses: u32,
}

/// Dernières demandes traitées par le thread, pour que l'appelant sache où il en est.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ack {
    pub owner: u32,
    pub disarm: u32,
}

const AXES: usize = 32;
const BUTTONS: usize = 12;
const CHANNELS: usize = 4;
const WORDS: usize = AXES + BUTTONS + 2 * CHANNELS + 5;
type Words = [u64; WORDS];

struct Slot {
    number: AtomicU64,
    words: [AtomicU64; WORDS],
}

/// Un seul thread écrit, autant de lecteurs que voulu.
pub(crate) struct Shared<const SLOTS: usize = 8> {
    latest: AtomicU64,
    slots: [Slot; SLOTS],
}

impl<const SLOTS: usize> Default for Shared<SLOTS> {
    fn default() -> Self {
        Self {
            latest: AtomicU64::new(0),
            slots: std::array::from_fn(|_| Slot {
                number: AtomicU64::new(0),
                words: std::array::from_fn(|_| AtomicU64::new(0)),
            }),
        }
    }
}

impl<const SLOTS: usize> Shared<SLOTS> {
    /// À n'appeler que depuis le thread de lecture. `owner_pending` n'est pas transmis.
    pub fn publish(&self, status: &RadioStatus, ack: Ack) {
        let number = self.latest.load(Ordering::Relaxed) + 1;
        let slot = &self.slots[number as usize % SLOTS];
        slot.number.store(u64::MAX, Ordering::Relaxed);
        fence(Ordering::Release);
        for (cell, word) in slot.words.iter().zip(encode(status, ack)) {
            cell.store(word, Ordering::Relaxed);
        }
        slot.number.store(number, Ordering::Release);
        self.latest.store(number, Ordering::Release);
    }

    pub fn read(&self) -> (RadioStatus, Ack) {
        loop {
            let number = self.latest.load(Ordering::Acquire);
            let slot = &self.slots[number as usize % SLOTS];
            let before = slot.number.load(Ordering::Acquire);
            let words = std::array::from_fn(|i| slot.words[i].load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            if before == number && slot.number.load(Ordering::Relaxed) == number {
                return decode(&words);
            }
            std::hint::spin_loop();
        }
    }
}

/// Des mots tous nuls donnent l'état par défaut.
fn encode(status: &RadioStatus, ack: Ack) -> Words {
    let mut words = [0; WORDS];
    let (axes, rest) = words.split_at_mut(AXES);
    let (buttons, rest) = rest.split_at_mut(BUTTONS);
    let (channels, rest) = rest.split_at_mut(CHANNELS);
    let (pilot, rest) = rest.split_at_mut(CHANNELS);
    for (word, pair) in axes.iter_mut().zip(status.raw.axes.as_chunks::<2>().0) {
        *word = u64::from(pair[0] as u32) | u64::from(pair[1] as u32) << 32;
    }
    buttons.copy_from_slice(&status.raw.buttons);
    pack(channels, status.channels);
    pack(pilot, status.pilot);
    let flags = [
        status.connected,
        status.access_denied,
        status.grabbed,
        status.fuzz_cleared,
        status.channels.is_some(),
        status.owner == Owner::Drone,
        status.pilot.is_some(),
        status.resume_disarms,
    ];
    let block = match status.arm_block {
        None => 0,
        Some(ArmBlock::Forced) => 1,
        Some(ArmBlock::SwitchMustGoLow) => 2,
        Some(ArmBlock::ThrottleNotLow) => 3,
    };
    let resume = match status.resume_block {
        None => 0,
        Some(ResumeBlock::NoDevice) => 1,
        Some(ResumeBlock::Throttle) => 2,
        Some(ResumeBlock::Sticks) => 3,
        Some(ResumeBlock::ArmSwitch) => 4,
    };
    rest[0] = (0..)
        .zip(flags)
        .fold(block << 8 | resume << 16, |w, (i, f)| w | u64::from(f) << i);
    rest[1] = match status.owner_refusal {
        None => 0,
        Some(OwnerRefusal::NoDevice) => 1,
        Some(OwnerRefusal::ArmSwitchNotLow) => 2,
        Some(OwnerRefusal::ThrottleNotAligned {
            held_us,
            current_us,
        }) => 3 | u64::from(held_us) << 16 | u64::from(current_us) << 32,
    };
    rest[2] = u64::from(ack.owner) | u64::from(ack.disarm) << 32;
    rest[3] = u64::from(status.throttle_us) | u64::from(status.held_throttle_us) << 16;
    rest[4] = u64::from(status.pause_presses) | u64::from(status.respawn_presses) << 32;
    words
}

fn pack(words: &mut [u64], pulses: Option<[u16; 16]>) {
    let pulses = pulses.unwrap_or_default();
    for (word, four) in words.iter_mut().zip(pulses.as_chunks::<4>().0) {
        *word = (0..4).fold(0, |w, i| w | u64::from(four[i]) << (16 * i));
    }
}

fn unpack(words: &[u64]) -> [u16; 16] {
    std::array::from_fn(|i| (words[i / 4] >> (16 * (i % 4))) as u16)
}

fn decode(words: &Words) -> (RadioStatus, Ack) {
    let (axes, rest) = words.split_at(AXES);
    let (buttons, rest) = rest.split_at(BUTTONS);
    let (channels, rest) = rest.split_at(CHANNELS);
    let (pilot, rest) = rest.split_at(CHANNELS);
    let flag = |i: u32| rest[0] >> i & 1 == 1;
    let refusal = rest[1];
    let status = RadioStatus {
        connected: flag(0),
        access_denied: flag(1),
        grabbed: flag(2),
        fuzz_cleared: flag(3),
        raw: RawState {
            axes: std::array::from_fn(|i| (axes[i / 2] >> (32 * (i % 2))) as i32),
            buttons: std::array::from_fn(|i| buttons[i]),
        },
        channels: flag(4).then(|| unpack(channels)),
        owner: if flag(5) { Owner::Drone } else { Owner::Menu },
        owner_pending: false,
        owner_refusal: match refusal & 0xffff {
            1 => Some(OwnerRefusal::NoDevice),
            2 => Some(OwnerRefusal::ArmSwitchNotLow),
            3 => Some(OwnerRefusal::ThrottleNotAligned {
                held_us: (refusal >> 16) as u16,
                current_us: (refusal >> 32) as u16,
            }),
            _ => None,
        },
        arm_block: match rest[0] >> 8 & 0xff {
            1 => Some(ArmBlock::Forced),
            2 => Some(ArmBlock::SwitchMustGoLow),
            3 => Some(ArmBlock::ThrottleNotLow),
            _ => None,
        },
        throttle_us: rest[3] as u16,
        held_throttle_us: (rest[3] >> 16) as u16,
        pilot: flag(6).then(|| unpack(pilot)),
        resume_block: match rest[0] >> 16 {
            1 => Some(ResumeBlock::NoDevice),
            2 => Some(ResumeBlock::Throttle),
            3 => Some(ResumeBlock::Sticks),
            4 => Some(ResumeBlock::ArmSwitch),
            _ => None,
        },
        resume_disarms: flag(7),
        pause_presses: rest[4] as u32,
        respawn_presses: (rest[4] >> 32) as u32,
    };
    let ack = Ack {
        owner: rest[2] as u32,
        disarm: (rest[2] >> 32) as u32,
    };
    (status, ack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn every_field_survives_publication() {
        let mut full = RadioStatus {
            connected: true,
            access_denied: true,
            grabbed: true,
            fuzz_cleared: true,
            channels: Some(std::array::from_fn(|i| 1000 + i as u16)),
            owner: Owner::Drone,
            owner_refusal: Some(OwnerRefusal::ThrottleNotAligned {
                held_us: 1234,
                current_us: 1999,
            }),
            arm_block: Some(ArmBlock::ThrottleNotLow),
            throttle_us: 1001,
            held_throttle_us: 1999,
            pilot: Some(std::array::from_fn(|i| 2000 - i as u16)),
            resume_block: Some(ResumeBlock::Sticks),
            resume_disarms: true,
            pause_presses: 5,
            respawn_presses: u32::MAX,
            ..Default::default()
        };
        full.raw.set_axis(0, -5);
        full.raw.set_axis(63, i32::MIN);
        full.raw.set_button(767, true);
        let shared = <Shared>::default();
        assert_eq!(shared.read(), Default::default());
        for (status, ack) in [
            (
                full,
                Ack {
                    owner: 7,
                    disarm: u32::MAX,
                },
            ),
            (
                RadioStatus {
                    owner_refusal: Some(OwnerRefusal::NoDevice),
                    arm_block: Some(ArmBlock::Forced),
                    resume_block: Some(ResumeBlock::ArmSwitch),
                    ..full
                },
                Ack::default(),
            ),
            (
                RadioStatus {
                    owner_refusal: Some(OwnerRefusal::ArmSwitchNotLow),
                    arm_block: Some(ArmBlock::SwitchMustGoLow),
                    channels: None,
                    resume_block: Some(ResumeBlock::NoDevice),
                    ..full
                },
                Ack::default(),
            ),
        ] {
            shared.publish(&status, ack);
            assert_eq!(shared.read(), (status, ack));
        }
    }

    #[test]
    fn reader_never_sees_a_mixed_state() {
        // Deux cases seulement, pour que le lecteur se fasse souvent dépasser.
        let (shared, stop) = (Shared::<2>::default(), AtomicBool::new(false));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    n = (n + 1) % 1000;
                    let mut status = RadioStatus {
                        channels: Some([n; 16]),
                        ..Default::default()
                    };
                    status.raw.axes = [i32::from(n); 64];
                    shared.publish(&status, Ack::default());
                }
            });
            let consistent = (0..100_000).all(|_| {
                let (status, _) = shared.read();
                let n = status.raw.axis(0);
                status.raw.axes == [n; 64] && status.channels.unwrap_or_default() == [n as u16; 16]
            });
            stop.store(true, Ordering::Relaxed);
            assert!(consistent);
        });
    }
}
