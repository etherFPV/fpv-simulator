//! Passage de l'état brut aux 16 voies, avec les règles d'armement et de destinataire.

use crate::ARM_CHANNEL;
use crate::calibration::{Calibration, Switch};
use crate::raw::RawState;

/// Gaz considérés comme bas : seuil `min_check` par défaut de Betaflight.
const THROTTLE_LOW_US: u16 = 1050;
/// Écart accepté entre les gaz tenus pendant la pause et le manche, à la reprise.
const THROTTLE_ALIGN_US: u16 = 50;
/// Écart accepté autour du centre à la reprise : 10 % de la demi-course [supposé].
const CENTER_US: u16 = 50;
/// Un interrupteur est actif aux trois quarts de sa course.
const SWITCH_ON_US: u16 = 1750;
/// Appui compté : relâché seulement sous ce seuil, au-dessus du milieu d'un interrupteur à trois
/// positions. Un curseur qui tremble ne recompte pas [supposé].
const SWITCH_OFF_US: u16 = 1600;
/// Repos avant un nouvel appui : un contact qui rebondit ne recompte pas [supposé].
const SWITCH_REST_S: f64 = 0.05;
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

/// Ce qui manque avant de reprendre un vol en pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResumeBlock {
    NoDevice,
    /// Drone désarmé par le jeu ou un débranchement : l'interrupteur d'armement doit être baissé.
    ArmSwitch,
    /// Gaz à remettre où ils étaient.
    Throttle,
    /// Roulis, tangage ou lacet hors du centre : le drone repartirait penché.
    Sticks,
}

/// Décompte de reprise : il repart de zéro dès qu'une condition n'est plus remplie.
#[derive(Clone, Copy, Debug, Default)]
pub struct ResumeCountdown {
    since_s: Option<f64>,
}

impl ResumeCountdown {
    /// Durée du décompte [supposé].
    pub const SECONDS: f64 = 3.0;

    /// Temps restant, à appeler souvent. Zéro : rendre les manches au drone.
    pub fn update(&mut self, time_s: f64, block: Option<ResumeBlock>) -> f64 {
        if block.is_some() {
            self.since_s = None;
            return Self::SECONDS;
        }
        let since = *self.since_s.get_or_insert(time_s);
        (Self::SECONDS - (time_s - since)).max(0.0)
    }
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

/// Appuis comptés sur un interrupteur qui commande le jeu.
#[derive(Clone, Copy)]
struct Presses {
    /// Part à vrai : un interrupteur déjà levé ne compte pas.
    on: bool,
    /// Relâché depuis cette heure.
    off_since_s: Option<f64>,
    count: u32,
}

impl Presses {
    const NONE: Self = Self {
        on: true,
        off_since_s: None,
        count: 0,
    };

    fn update(&mut self, source: Option<Switch>, raw: &RawState, time_s: f64) {
        let limit = if self.on { SWITCH_OFF_US } else { SWITCH_ON_US };
        self.on = source.is_some_and(|s| switch_pulse(s, raw) >= limit);
        if !self.on {
            self.off_since_s.get_or_insert(time_s);
        } else if let Some(since) = self.off_since_s.take() {
            let rested = time_s - since >= SWITCH_REST_S;
            self.count = self.count.wrapping_add(rested.into());
        }
    }

    /// Appareil perdu : son retour n'est pas un appui.
    fn forget(&mut self) {
        *self = Self {
            count: self.count,
            ..Self::NONE
        };
    }
}

pub struct Mapper {
    cal: Calibration,
    owner: Owner,
    /// Voies maintenues pendant une pause en vol.
    held: Option<[u16; 16]>,
    /// Appareil perdu pendant un vol ou sa pause : ses anciennes positions ne valent plus rien.
    lost: bool,
    forced: bool,
    must_go_low: bool,
    throttle_refused: bool,
    /// Bascules, indexées par voie.
    toggles: [Toggle; 16],
    /// Position réelle des commandes, quel que soit le destinataire.
    pilot: Option<[u16; 16]>,
    pause: Presses,
    respawn: Presses,
}

impl Mapper {
    /// Part au menu. `cal` doit être valide : voir [`Calibration::validate`].
    pub fn new(cal: Calibration) -> Self {
        Self {
            cal,
            owner: Owner::Menu,
            held: None,
            lost: false,
            forced: false,
            must_go_low: true,
            throttle_refused: false,
            toggles: [Toggle::OFF; 16],
            pilot: None,
            pause: Presses::NONE,
            respawn: Presses::NONE,
        }
    }

    /// Voies à envoyer : AETR, puis AUX1 (armement) à AUX12, de 1000 à 2000 µs.
    ///
    /// À appeler à chaque rapport de l'appareil : un appui bref serait perdu sinon.
    pub fn channels(&mut self, raw: &RawState) -> [u16; 16] {
        let mut pilot = NEUTRAL;
        let sticks = [(0, self.cal.roll), (1, self.cal.pitch), (3, self.cal.yaw)];
        for (channel, stick) in sticks {
            pilot[channel] = self.cal.stick_pulse(&stick, raw.axis(stick.axis));
        }
        pilot[THROTTLE] = self.cal.throttle_pulse(raw.axis(self.cal.throttle.axis));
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

    /// Position réelle des commandes, quel que soit le destinataire.
    pub fn pilot(&self) -> Option<[u16; 16]> {
        self.pilot
    }

    /// Gaz du pilote en ce moment, quel que soit le destinataire.
    pub fn throttle(&self) -> Option<u16> {
        self.pilot.map(|p| p[THROTTLE])
    }

    /// Compte les appuis sur « pause » et « réapparaître ». À appeler comme [`Self::channels`], à l'heure du rapport.
    pub fn count_presses(&mut self, raw: &RawState, time_s: f64) {
        self.pause.update(self.cal.pause, raw, time_s);
        self.respawn.update(self.cal.respawn, raw, time_s);
    }

    /// Appuis sur « pause » et « réapparaître » depuis le début.
    pub fn presses(&self) -> [u32; 2] {
        [self.pause.count, self.respawn.count]
    }

    /// Ce qui manque pour reprendre un vol en pause. `None` aussi quand le drone a les manches.
    /// À surveiller pendant tout le décompte : [`Self::set_owner`] ne contrôle que les gaz, et
    /// rien après un débranchement.
    pub fn resume_block(&self) -> Option<ResumeBlock> {
        let Some(pilot) = self.pilot else {
            return Some(ResumeBlock::NoDevice);
        };
        let aligned = match self.held {
            Some(held) => held[THROTTLE].abs_diff(pilot[THROTTLE]) <= THROTTLE_ALIGN_US,
            // Au menu sans vol armé, [`Self::set_owner`] refuserait lui aussi un interrupteur levé.
            None if (self.lost || self.owner == Owner::Menu) && pilot[ARM_CHANNEL] != 1000 => {
                return Some(ResumeBlock::ArmSwitch);
            }
            // Le débranchement a désarmé : les gaz d'avant n'ont plus de sens.
            None if self.lost => pilot[THROTTLE] <= THROTTLE_LOW_US,
            None => return None,
        };
        if !aligned {
            return Some(ResumeBlock::Throttle);
        }
        let tilted = [0, 1, 3]
            .iter()
            .any(|c| pilot[*c].abs_diff(1500) > CENTER_US);
        tilted.then_some(ResumeBlock::Sticks)
    }

    /// Reprendre maintenant couperait les moteurs en l'air : interrupteur d'armement baissé
    /// pendant la pause, ou appareil perdu. À annoncer avant le décompte.
    pub fn resume_disarms(&self) -> bool {
        let armed = self.pilot.is_some_and(|p| p[ARM_CHANNEL] == 2000);
        self.lost || (self.held.is_some() && (!armed || self.arming_forbidden()))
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
                self.lost &= self.pilot.is_none();
            }
            Owner::Drone => {
                self.check_drone()?;
                self.held = None;
                self.lost = false;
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
            self.lost = false;
        }
    }

    /// L'appareil est débranché : à son retour, rien ne réarme tout seul.
    pub fn device_lost(&mut self) {
        self.lost |= self.owner == Owner::Drone || self.held.is_some();
        self.disarm();
        self.toggles = [Toggle::OFF; 16];
        self.pause.forget();
        self.respawn.forget();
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
