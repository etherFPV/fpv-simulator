//! Passage de l'état brut aux 16 voies, avec les règles d'armement et de destinataire.

use crate::ARM_CHANNEL;
use crate::calibration::{Calibration, Switch};
use crate::raw::RawState;

/// Gaz considérés comme bas : seuil `min_check` par défaut de Betaflight.
const THROTTLE_LOW_US: u16 = 1050;
/// Écart accepté entre les gaz tenus pendant la pause et le manche, à la reprise.
const THROTTLE_ALIGN_US: u16 = 50;
/// Un interrupteur est actif aux trois quarts de sa course.
const SWITCH_ON_US: u16 = 1750;
const THROTTLE: usize = 2;
/// Roulis, tangage et lacet au centre, gaz et interrupteurs en bas.
const NEUTRAL: [u16; 16] = {
    let mut channels = [1000; 16];
    channels[0] = 1500;
    channels[1] = 1500;
    channels[3] = 1500;
    channels
};

/// Destinataire unique des manches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Owner {
    /// Le drone reçoit des voies neutres, ou les dernières voies s'il était armé (pause).
    #[default]
    Menu,
    Drone,
}

/// Pourquoi les manches n'ont pas été rendus au drone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerRefusal {
    NoDevice,
    /// L'interrupteur d'armement doit d'abord être en bas.
    ArmSwitchNotLow,
    /// Reprise après une pause en vol : remettre les gaz où ils étaient.
    ThrottleNotAligned {
        held_us: u16,
        current_us: u16,
    },
}

/// Pourquoi l'armement demandé n'est pas transmis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmBlock {
    /// Le noyau force le désarmement (réapparition).
    Forced,
    /// L'interrupteur doit repasser en bas avant de réarmer.
    SwitchMustGoLow,
    /// Bouton à bascule pressé sans tenir les gaz en bas.
    ThrottleNotLow,
}

/// Bouton à bascule. `pressed` part à vrai : un bouton déjà tenu ne compte pas.
#[derive(Clone, Copy)]
struct Toggle {
    pressed: bool,
    on: bool,
}

impl Toggle {
    const OFF: Self = Self {
        pressed: true,
        on: false,
    };

    /// Vrai au moment de l'appui.
    fn rising(&mut self, pressed: bool) -> bool {
        !std::mem::replace(&mut self.pressed, pressed) && pressed
    }
}

pub struct Mapper {
    cal: Calibration,
    owner: Owner,
    /// Voies maintenues pendant une pause en vol.
    held: Option<[u16; 16]>,
    forced: bool,
    must_go_low: bool,
    throttle_refused: bool,
    /// Bascules, indexées par voie.
    toggles: [Toggle; 16],
    /// Position réelle des commandes, quel que soit le destinataire.
    pilot: Option<[u16; 16]>,
}

impl Mapper {
    /// Part au menu. `cal` doit être valide : voir [`Calibration::validate`].
    pub fn new(cal: Calibration) -> Self {
        Self {
            cal,
            owner: Owner::Menu,
            held: None,
            forced: false,
            must_go_low: true,
            throttle_refused: false,
            toggles: [Toggle::OFF; 16],
            pilot: None,
        }
    }

    /// Voies à envoyer : AETR, puis AUX1 (armement) à AUX12, de 1000 à 2000 µs.
    ///
    /// À appeler à chaque rapport de l'appareil : un appui bref serait perdu sinon.
    pub fn channels(&mut self, raw: &RawState) -> [u16; 16] {
        let mut pilot = NEUTRAL;
        pilot[0] = self.cal.roll.pulse(raw.axis(self.cal.roll.axis));
        pilot[1] = self.cal.pitch.pulse(raw.axis(self.cal.pitch.axis));
        pilot[THROTTLE] = self.cal.throttle_pulse(raw.axis(self.cal.throttle.axis));
        pilot[3] = self.cal.yaw.pulse(raw.axis(self.cal.yaw.axis));
        pilot[ARM_CHANNEL] = self.arm(raw, pilot[THROTTLE]);
        for i in 0..self.cal.aux.len() {
            let aux = self.cal.aux[i];
            let channel = ARM_CHANNEL - 1 + usize::from(aux.number);
            pilot[channel] = match aux.source {
                Switch::Toggle { button } => {
                    let toggle = &mut self.toggles[channel];
                    if toggle.rising(raw.button(button)) && self.owner == Owner::Drone {
                        toggle.on = !toggle.on;
                    }
                    level(toggle.on)
                }
                source => switch_pulse(source, raw),
            };
        }
        self.pilot = Some(pilot);
        self.output(pilot)
    }

    fn output(&self, pilot: [u16; 16]) -> [u16; 16] {
        let mut channels = match self.owner {
            Owner::Drone => pilot,
            Owner::Menu => self.held.unwrap_or(NEUTRAL),
        };
        if self.arming_forbidden() {
            channels[ARM_CHANNEL] = 1000;
        }
        channels
    }

    /// Position demandée par le pilote, avant les interdictions.
    fn arm(&mut self, raw: &RawState, throttle_us: u16) -> u16 {
        let Switch::Toggle { button } = self.cal.arm else {
            let on = switch_pulse(self.cal.arm, raw) >= SWITCH_ON_US;
            self.must_go_low &= on || self.forced;
            return level(on);
        };
        self.must_go_low = false;
        let throttle_low = throttle_us <= THROTTLE_LOW_US;
        self.throttle_refused &= !throttle_low;
        let toggle = &mut self.toggles[ARM_CHANNEL];
        // Au menu, les boutons servent au menu.
        if toggle.rising(raw.button(button)) && self.owner == Owner::Drone && !self.forced {
            if toggle.on {
                toggle.on = false;
            } else if throttle_low {
                toggle.on = true;
            } else {
                self.throttle_refused = true;
            }
        }
        level(toggle.on)
    }

    fn arming_forbidden(&self) -> bool {
        self.forced || self.must_go_low
    }

    pub fn owner(&self) -> Owner {
        self.owner
    }

    /// Ce qui bloque l'armement, à montrer au pilote. `None` si rien ne bloque.
    pub fn arm_block(&self) -> Option<ArmBlock> {
        let wants_arm = self.pilot.is_some_and(|p| p[ARM_CHANNEL] == 2000);
        if self.forced {
            Some(ArmBlock::Forced)
        } else if self.must_go_low && wants_arm {
            Some(ArmBlock::SwitchMustGoLow)
        } else if self.throttle_refused {
            Some(ArmBlock::ThrottleNotLow)
        } else {
            None
        }
    }

    /// Gaz du pilote en ce moment, quel que soit le destinataire.
    pub fn throttle(&self) -> Option<u16> {
        self.pilot.map(|p| p[THROTTLE])
    }

    /// Où remettre les gaz avant une reprise. `None` : rien à réaligner.
    pub fn held_throttle(&self) -> Option<u16> {
        self.held.map(|h| h[THROTTLE])
    }

    /// Change le destinataire. Aller au menu réussit toujours. En cas de refus, rien ne change.
    ///
    /// Le décompte de reprise revient à l'appelant : rester au menu pendant ce temps, puis
    /// demander le drone à la fin.
    pub fn set_owner(&mut self, owner: Owner) -> Result<(), OwnerRefusal> {
        if owner == self.owner {
            return Ok(());
        }
        match owner {
            Owner::Menu => {
                let flying = self.pilot.map(|p| self.output(p));
                self.held = flying.filter(|c| c[ARM_CHANNEL] == 2000);
            }
            Owner::Drone => {
                self.check_drone()?;
                self.held = None;
            }
        }
        self.owner = owner;
        Ok(())
    }

    fn check_drone(&self) -> Result<(), OwnerRefusal> {
        let pilot = self.pilot.ok_or(OwnerRefusal::NoDevice)?;
        let current_us = pilot[THROTTLE];
        match self.held {
            Some(held) if held[THROTTLE].abs_diff(current_us) > THROTTLE_ALIGN_US => {
                Err(OwnerRefusal::ThrottleNotAligned {
                    held_us: held[THROTTLE],
                    current_us,
                })
            }
            None if pilot[ARM_CHANNEL] != 1000 => Err(OwnerRefusal::ArmSwitchNotLow),
            _ => Ok(()),
        }
    }

    /// Force la voie d'armement au repos. Après `false`, le pilote doit repasser en bas
    /// (ou presser de nouveau le bouton) pour réarmer.
    pub fn force_disarm(&mut self, forced: bool) {
        self.forced = forced;
        if forced {
            self.disarm();
        }
    }

    /// L'appareil est débranché : à son retour, rien ne réarme tout seul.
    pub fn device_lost(&mut self) {
        self.disarm();
        self.toggles = [Toggle::OFF; 16];
        self.pilot = None;
    }

    fn disarm(&mut self) {
        self.must_go_low = true;
        self.throttle_refused = false;
        self.toggles[ARM_CHANNEL].on = false;
        self.held = None;
    }
}

fn level(on: bool) -> u16 {
    if on { 2000 } else { 1000 }
}

/// Un axe garde ses positions intermédiaires : utile à un interrupteur à trois positions.
fn switch_pulse(source: Switch, raw: &RawState) -> u16 {
    match source {
        Switch::Axis { axis, off, on } => {
            let travel = f64::from(on) - f64::from(off);
            let part = (f64::from(raw.axis(axis)) - f64::from(off)) / travel;
            (1000.0 + 1000.0 * part.clamp(0.0, 1.0)).round() as u16
        }
        Switch::Button { button } | Switch::Toggle { button } => level(raw.button(button)),
    }
}
