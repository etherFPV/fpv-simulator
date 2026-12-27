//! Assistant d'étalonnage : un automate pur, sans affichage ni appareil.
//!
//! L'appelant affiche [`WizardStep::instruction`], transmet chaque état brut par
//! [`CalibrationWizard::observe`], puis appelle [`CalibrationWizard::confirm`] quand
//! l'utilisateur valide, commande encore tenue.

use crate::calibration::{Aux, AxisCal, Calibration, Switch};
use crate::device::{BTN_START, DeviceInfo, STICK_AXES};
use crate::raw::RawState;
use std::fmt;

/// Course minimale d'un manche, en part de la plage annoncée.
const MIN_TRAVEL: f64 = 0.25;
/// Écart au repos, en part de la course, à partir duquel une commande est « poussée ».
const PUSHED: f64 = 0.35;
/// Écart au-delà duquel une seconde commande rend le geste ambigu.
const DISTURBED: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardStep {
    Rest,
    Extremes,
    ThrottleUp,
    YawRight,
    PitchForward,
    RollRight,
    ArmOn,
    AngleOn,
    Done,
}

impl WizardStep {
    /// Consigne à afficher.
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Rest => {
                "Radio : gaz en bas, autres manches au centre, interrupteurs en position désarmée. \
                 Manette : ne touchez à rien. Puis validez."
            }
            Self::Extremes => {
                "Faites plusieurs fois le tour complet des deux manches, relâchez, gaz en bas, puis validez."
            }
            Self::ThrottleUp => "Montez les gaz à fond et validez en tenant le manche.",
            Self::YawRight => "Poussez le lacet à fond à droite et validez en tenant le manche.",
            Self::PitchForward => {
                "Poussez le tangage à fond en avant et validez en tenant le manche."
            }
            Self::RollRight => "Poussez le roulis à fond à droite et validez en tenant le manche.",
            Self::ArmOn => {
                "Radio : mettez l'interrupteur d'armement en position armée. \
                 Manette : tenez le bouton d'armement. Puis validez."
            }
            Self::AngleOn => {
                "Mode Angle (le drone se remet à plat). Radio : mettez l'interrupteur choisi en position Angle. \
                 Manette : tenez le bouton choisi. Pour garder le réglage actuel, ne touchez à rien. Puis validez."
            }
            Self::Done => "Étalonnage terminé.",
        }
    }
}

/// Geste refusé : l'étape ne change pas, il suffit de recommencer le geste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardError {
    NothingObserved,
    /// Moins de quatre axes ont bougé.
    NotEnoughTravel,
    NoMovement,
    SeveralMovements,
    /// Le repos de ce manche est au bord de sa course : reprendre l'assistant au début.
    CenterTooCloseToEdge,
}

impl fmt::Display for WizardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NothingObserved => "aucune donnée reçue de l'appareil",
            Self::NotEnoughTravel => "les quatre axes n'ont pas tous assez bougé",
            Self::NoMovement => "aucun mouvement franc reconnu",
            Self::SeveralMovements => "plusieurs commandes ont bougé, une seule est attendue",
            Self::CenterTooCloseToEdge => {
                "ce manche n'était pas au centre au début : recommencez l'étalonnage"
            }
        })
    }
}

impl std::error::Error for WizardError {}

pub struct CalibrationWizard {
    device: DeviceInfo,
    step: WizardStep,
    last: Option<RawState>,
    rest: RawState,
    min: RawState,
    max: RawState,
    /// Gaz, lacet, tangage, roulis, dans l'ordre des étapes.
    found: Vec<AxisCal>,
    arm: Option<Switch>,
    /// Voies AUX2 à AUX12 : celles d'avant, puis le nouveau choix du mode Angle.
    aux: Vec<Aux>,
}

impl CalibrationWizard {
    /// `previous` : réglages actuels, dont les voies auxiliaires sont gardées.
    pub fn new(device: &DeviceInfo, previous: &Calibration) -> Self {
        Self {
            device: device.clone(),
            step: WizardStep::Rest,
            last: None,
            rest: RawState::default(),
            min: RawState::default(),
            max: RawState::default(),
            found: Vec::new(),
            arm: None,
            aux: previous.aux.clone(),
        }
    }

    pub fn step(&self) -> WizardStep {
        self.step
    }

    /// À appeler à chaque nouvel état brut.
    pub fn observe(&mut self, raw: &RawState) {
        self.last = Some(*raw);
        if self.step == WizardStep::Extremes {
            for (i, &value) in raw.axes.iter().enumerate() {
                self.min.axes[i] = self.min.axes[i].min(value);
                self.max.axes[i] = self.max.axes[i].max(value);
            }
        }
    }

    /// Valide l'étape avec le dernier état observé et rend la suivante.
    pub fn confirm(&mut self) -> Result<WizardStep, WizardError> {
        let raw = self.last.ok_or(WizardError::NothingObserved)?;
        self.step = match self.step {
            WizardStep::Rest => {
                (self.rest, self.min, self.max) = (raw, raw, raw);
                WizardStep::Extremes
            }
            WizardStep::Extremes => {
                if self.free_sticks().count() < 4 {
                    return Err(WizardError::NotEnoughTravel);
                }
                WizardStep::ThrottleUp
            }
            WizardStep::ThrottleUp => self.learn_stick(&raw, WizardStep::YawRight)?,
            WizardStep::YawRight => self.learn_stick(&raw, WizardStep::PitchForward)?,
            WizardStep::PitchForward => self.learn_stick(&raw, WizardStep::RollRight)?,
            WizardStep::RollRight => self.learn_stick(&raw, WizardStep::ArmOn)?,
            WizardStep::ArmOn => {
                self.arm = Some(self.find_switch(&raw)?);
                WizardStep::AngleOn
            }
            WizardStep::AngleOn => {
                match self.find_switch(&raw) {
                    Ok(source) => {
                        self.aux.retain(|a| a.number != 2);
                        self.aux.insert(0, Aux { number: 2, source });
                    }
                    Err(WizardError::NoMovement) => {}
                    Err(e) => return Err(e),
                }
                WizardStep::Done
            }
            WizardStep::Done => WizardStep::Done,
        };
        Ok(self.step)
    }

    /// L'étalonnage, une fois l'étape [`WizardStep::Done`] atteinte.
    pub fn calibration(&self) -> Option<Calibration> {
        if self.step != WizardStep::Done {
            return None;
        }
        let &[throttle, yaw, pitch, roll] = self.found.as_slice() else {
            return None;
        };
        let sticks = [roll, pitch, throttle, yaw];
        let mut cal = Calibration::new(self.device.id.clone(), sticks, self.arm?);
        cal.throttle_from_center = self.device.is_gamepad();
        // Une commande qui vient de changer de rôle ne garde pas l'ancien.
        let taken = |source: Switch| {
            let control = control(source);
            Some(control) == self.arm.map(self::control)
                || self.found.iter().any(|s| control == (false, s.axis))
        };
        let kept = self.aux.iter().filter(|a| !taken(a.source));
        cal.aux = kept.copied().collect();
        Some(cal)
    }

    /// Axes de manche pas encore attribués, avec leur plage annoncée.
    fn free_axes(&self) -> impl Iterator<Item = (u16, f64)> {
        self.device
            .axes
            .iter()
            .filter(|a| STICK_AXES.contains(&a.code))
            .filter(|a| self.found.iter().all(|f| f.axis != a.code))
            .map(|a| (a.code, (f64::from(a.max) - f64::from(a.min)).max(1.0)))
    }

    /// Parmi eux, ceux qui ont vraiment bougé, avec leur course mesurée.
    fn free_sticks(&self) -> impl Iterator<Item = (u16, f64)> {
        self.free_axes().filter_map(|(code, range)| {
            let travel = f64::from(self.max.axis(code)) - f64::from(self.min.axis(code));
            (travel >= MIN_TRAVEL * range).then_some((code, travel))
        })
    }

    fn deviation(&self, raw: &RawState, code: u16) -> f64 {
        f64::from(raw.axis(code)) - f64::from(self.rest.axis(code))
    }

    fn learn_stick(&mut self, raw: &RawState, next: WizardStep) -> Result<WizardStep, WizardError> {
        let mut pushed: Vec<(u16, f64)> = self
            .free_sticks()
            .map(|(code, travel)| (code, self.deviation(raw, code) / travel))
            .filter(|(_, part)| part.abs() >= DISTURBED)
            .collect();
        pushed.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let (axis, part) = match pushed[..] {
            [(axis, part)] if part.abs() >= PUSHED => (axis, part),
            [] | [_] => return Err(WizardError::NoMovement),
            _ => return Err(WizardError::SeveralMovements),
        };
        let (min, max) = (self.min.axis(axis), self.max.axis(axis));
        // Celui d'une manette a un ressort : son repos est un vrai centre.
        let no_center = self.step == WizardStep::ThrottleUp && !self.device.is_gamepad();
        let cal = AxisCal {
            axis,
            min,
            // Les gaz d'une radio n'ont pas de centre : milieu de la course, donc linéaires.
            center: if no_center {
                ((i64::from(min) + i64::from(max)) / 2) as i32
            } else {
                self.rest.axis(axis)
            },
            max,
            inverted: part < 0.0,
        };
        if !cal.center_is_usable() {
            return Err(WizardError::CenterTooCloseToEdge);
        }
        self.found.push(cal);
        Ok(next)
    }

    /// Interrupteur ou bouton actionné, sauf celui d'armement s'il est déjà connu.
    fn find_switch(&self, raw: &RawState) -> Result<Switch, WizardError> {
        let gamepad = self.device.is_gamepad();
        let buttons = self.device.buttons.iter().copied();
        let mut moved: Vec<Switch> = buttons
            .filter(|&b| raw.button(b) && !self.rest.button(b) && !(gamepad && b == BTN_START))
            .map(|button| {
                if gamepad {
                    Switch::Toggle { button }
                } else {
                    Switch::Button { button }
                }
            })
            .collect();
        // Sur une manette, une gâchette bouge à la fois un axe et un bouton : garder le bouton.
        if !gamepad {
            let axes = self
                .free_axes()
                .filter(|&(code, range)| self.deviation(raw, code).abs() >= PUSHED * range);
            moved.extend(axes.map(|(axis, _)| Switch::Axis {
                axis,
                off: self.rest.axis(axis),
                on: raw.axis(axis),
            }));
        }
        moved.retain(|&s| Some(control(s)) != self.arm.map(control));
        match moved[..] {
            [found] => Ok(found),
            [] => Err(WizardError::NoMovement),
            _ => Err(WizardError::SeveralMovements),
        }
    }
}

/// Commande physique : bouton ou axe, et son code.
fn control(source: Switch) -> (bool, u16) {
    match source {
        Switch::Axis { axis, .. } => (false, axis),
        Switch::Button { button } | Switch::Toggle { button } => (true, button),
    }
}
