//! Assistant d'étalonnage : un automate pur, sans affichage ni appareil.
//!
//! L'appelant affiche [`WizardStep::instruction`], transmet chaque état brut par
//! [`CalibrationWizard::observe`], puis appelle [`CalibrationWizard::confirm`] quand
//! l'utilisateur valide, commande encore tenue. [`CalibrationWizard::advance`] valide seul un
//! geste tenu, pour qui n'a que sa radio en main. Rien n'est écrit : l'ancien étalonnage reste
//! en place tant que l'appelant n'enregistre pas le nouveau.

use crate::calibration::{Aux, AxisCal, Calibration, Switch};
use crate::device::{AxisInfo, BTN_START, DeviceInfo, STICK_AXES};
use crate::raw::RawState;
use std::fmt;

/// Course minimale d'un manche, en part de la plage annoncée.
const MIN_TRAVEL: f64 = 0.25;
/// Écart au repos, en part de la course, à partir duquel une commande est « poussée ».
const PUSHED: f64 = 0.35;
/// Pour avancer seul après les butées, il faut presque toute la course [supposé].
const FULL_TRAVEL: f64 = 0.6;
/// Écart, en part de la plage, qui n'est pas un mouvement [supposé].
const STILL: f64 = 0.03;
/// Un interrupteur qui descend depuis cette part de sa plage était sans doute déjà haut.
const HIGH: f64 = 0.75;
/// Immobilité demandée au repos, puis pour chaque geste, en secondes.
const REST_S: f64 = 2.0;
const HOLD_S: f64 = 1.0;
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
    /// Radio seulement : une manette a déjà son bouton de pause.
    PauseOn,
    /// Radio seulement.
    RespawnOn,
    Done,
}

impl WizardStep {
    /// Étape qui se passe sans geste : le réglage actuel est gardé.
    pub fn is_optional(self) -> bool {
        matches!(self, Self::AngleOn | Self::PauseOn | Self::RespawnOn)
    }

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
            Self::PauseOn => {
                "Pause du jeu : actionnez l'interrupteur choisi, puis validez. Pour garder le réglage actuel, ne touchez à rien."
            }
            Self::RespawnOn => {
                "Réapparition : actionnez l'interrupteur choisi, puis validez. Pour garder le réglage actuel, ne touchez à rien."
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
    /// L'interrupteur d'armement était haut au repos, ou sa voie est à l'envers : le basculer
    /// lève le doute, puis il faut valider à la main.
    ArmSwitchAlreadyHigh,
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
            Self::ArmSwitchAlreadyHigh => {
                "l'interrupteur d'armement était déjà haut : désarmez, armez, puis validez"
            }
        })
    }
}

impl std::error::Error for WizardError {}

pub struct CalibrationWizard {
    device: DeviceInfo,
    previous: Calibration,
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
    pause: Option<Switch>,
    respawn: Option<Switch>,
    /// Interrupteur d'armement douteux, et s'il est repassé depuis par sa position de repos.
    doubt: Option<(Switch, bool)>,
    still: Option<Still>,
    /// Roulis revenu au centre depuis le début de l'étape : à gauche, il peut de nouveau passer.
    roll_centered: bool,
}

/// Immobilité en cours.
struct Still {
    since_s: f64,
    raw: RawState,
    /// Geste déjà refusé : ne pas répéter le refus tant que rien ne bouge.
    refused: bool,
}

impl CalibrationWizard {
    /// `previous` : réglages actuels, dont les voies auxiliaires sont gardées.
    pub fn new(device: &DeviceInfo, previous: &Calibration) -> Self {
        Self {
            device: device.clone(),
            previous: previous.clone(),
            step: WizardStep::Rest,
            last: None,
            rest: RawState::default(),
            min: RawState::default(),
            max: RawState::default(),
            found: Vec::new(),
            arm: None,
            aux: previous.aux.clone(),
            pause: previous.pause,
            respawn: previous.respawn,
            doubt: None,
            still: None,
            roll_centered: false,
        }
    }

    /// Appareil débranché : ses positions ont pu changer, tout est à refaire.
    pub fn device_lost(&mut self) {
        *self = Self::new(&self.device, &self.previous);
    }

    pub fn step(&self) -> WizardStep {
        self.step
    }

    /// À appeler à chaque nouvel état brut.
    pub fn observe(&mut self, raw: &RawState) {
        self.last = Some(*raw);
        if let Some((switch, back)) = self.doubt {
            let moved = self.moved_switches(raw);
            // Une autre commande a servi depuis : la première n'est plus le dernier geste.
            let other = moved.iter().any(|m| m.control() != switch.control());
            self.doubt = (!other).then(|| (switch, back || self.at_rest(switch, raw)));
        }
        self.roll_centered |= (1400..=1600).contains(&self.roll_us(raw));
        if self.step == WizardStep::Extremes {
            for (i, &value) in raw.axes.iter().enumerate() {
                self.min.axes[i] = self.min.axes[i].min(value);
                self.max.axes[i] = self.max.axes[i].max(value);
            }
        }
    }

    /// Comme [`Self::confirm`], mais seul, une fois le geste tenu assez longtemps. À appeler
    /// souvent, après [`Self::observe`]. Le roulis tenu à gauche passe une étape facultative.
    pub fn advance(&mut self, time_s: f64) -> Result<WizardStep, WizardError> {
        let Some(raw) = self.last else {
            return Ok(self.step);
        };
        let moved = |s: &Still| self.moved(&s.raw, &raw);
        if self.still.as_ref().is_none_or(moved) {
            self.still = Some(Still {
                since_s: time_s,
                raw,
                refused: false,
            });
        }
        let still = self.still.as_ref().expect("rempli juste avant");
        let first = self.step == WizardStep::Rest;
        let held = time_s - still.since_s >= if first { REST_S } else { HOLD_S };
        let ready = match self.step {
            WizardStep::Done => false,
            WizardStep::Rest => true,
            WizardStep::Extremes => {
                self.free_sticks(FULL_TRAVEL).count() >= 4 && self.centered(&raw)
            }
            // Le doute demande un vrai choix du pilote.
            WizardStep::ArmOn => self.doubt.is_none(),
            _ => true,
        };
        if !held || !ready || still.refused {
            return Ok(self.step);
        }
        let result = match (self.step.is_optional(), self.find_switch(&raw)) {
            (true, Err(WizardError::NoMovement))
                if self.roll_centered && self.roll_us(&raw) <= 1100 =>
            {
                Ok(self.skip())
            }
            (true, Err(WizardError::NoMovement)) => return Ok(self.step),
            _ => self.confirm(),
        };
        match result {
            // Le geste suivant se tient à son tour.
            Ok(_) => self.still = None,
            Err(WizardError::NoMovement) => return Ok(self.step),
            Err(_) => self.still.iter_mut().for_each(|s| s.refused = true),
        }
        result
    }

    /// Passe une étape facultative, sans changer son réglage.
    pub fn skip(&mut self) -> WizardStep {
        self.step = match self.step {
            WizardStep::AngleOn if self.device.is_gamepad() => WizardStep::Done,
            WizardStep::AngleOn => WizardStep::PauseOn,
            WizardStep::PauseOn => WizardStep::RespawnOn,
            WizardStep::RespawnOn => WizardStep::Done,
            other => other,
        };
        self.roll_centered = false;
        self.step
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
                if self.free_sticks(MIN_TRAVEL).count() < 4 {
                    return Err(WizardError::NotEnoughTravel);
                }
                WizardStep::ThrottleUp
            }
            WizardStep::ThrottleUp => self.learn_stick(&raw, WizardStep::YawRight)?,
            WizardStep::YawRight => self.learn_stick(&raw, WizardStep::PitchForward)?,
            WizardStep::PitchForward => self.learn_stick(&raw, WizardStep::RollRight)?,
            WizardStep::RollRight => self.learn_stick(&raw, WizardStep::ArmOn)?,
            WizardStep::ArmOn => {
                self.arm = Some(self.find_arm(&raw)?);
                WizardStep::AngleOn
            }
            step @ (WizardStep::AngleOn | WizardStep::PauseOn | WizardStep::RespawnOn) => {
                match self.find_switch(&raw) {
                    Ok(source) => self.choose(step, source),
                    Err(WizardError::NoMovement) => {}
                    Err(e) => return Err(e),
                }
                self.skip()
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
        let free = |source: &Switch| {
            Some(source.control()) != self.arm.map(Switch::control)
                && self
                    .found
                    .iter()
                    .all(|s| source.control() != (false, s.axis))
        };
        cal.aux = self
            .aux
            .iter()
            .filter(|a| free(&a.source))
            .copied()
            .collect();
        cal.pause = self.pause.filter(free);
        cal.respawn = self.respawn.filter(free);
        cal.deadzone_percent = self.previous.deadzone_percent;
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

    /// Parmi eux, ceux qui ont bougé d'au moins `least` de leur plage, avec leur course mesurée.
    fn free_sticks(&self, least: f64) -> impl Iterator<Item = (u16, f64)> {
        self.free_axes().filter_map(move |(code, range)| {
            let travel = f64::from(self.max.axis(code)) - f64::from(self.min.axis(code));
            (travel >= least * range).then_some((code, travel))
        })
    }

    fn deviation(&self, raw: &RawState, code: u16) -> f64 {
        f64::from(raw.axis(code)) - f64::from(self.rest.axis(code))
    }

    fn learn_stick(&mut self, raw: &RawState, next: WizardStep) -> Result<WizardStep, WizardError> {
        let mut pushed: Vec<(u16, f64)> = self
            .free_sticks(MIN_TRAVEL)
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

    /// Donne à `source` le rôle appris à cette étape, et lui retire tout autre rôle.
    fn choose(&mut self, step: WizardStep, source: Switch) {
        let other = |s: &Switch| s.control() != source.control();
        self.aux.retain(|a| other(&a.source));
        self.pause = self.pause.filter(other);
        self.respawn = self.respawn.filter(other);
        match step {
            WizardStep::PauseOn => self.pause = Some(source),
            WizardStep::RespawnOn => self.respawn = Some(source),
            _ => {
                self.aux.retain(|a| a.number != 2);
                self.aux.insert(0, Aux { number: 2, source });
            }
        }
    }

    /// Interrupteur d'armement. Appris à l'envers, il armerait en position désarmée : s'il était
    /// haut au repos, le pilote doit le basculer avant de valider de nouveau.
    fn find_arm(&mut self, raw: &RawState) -> Result<Switch, WizardError> {
        let refused = Err(WizardError::ArmSwitchAlreadyHigh);
        if let Some((switch, back)) = self.doubt {
            return match switch {
                _ if !back => refused,
                Switch::Axis { axis, off, on } if self.at_rest(switch, raw) => Ok(Switch::Axis {
                    axis,
                    off: on,
                    on: off,
                }),
                Switch::Axis { .. } => Ok(switch),
                // Un bouton n'arme qu'enfoncé.
                Switch::Button { button } | Switch::Toggle { button } if raw.button(button) => {
                    Ok(switch)
                }
                _ => refused,
            };
        }
        let found = only(&self.moved_switches(raw))?;
        if self.was_high(found) {
            self.doubt = Some((found, false));
            return refused;
        }
        Ok(found)
    }

    /// Commande qui était déjà haute au repos.
    fn was_high(&self, found: Switch) -> bool {
        match found {
            Switch::Axis { axis, off, on } => {
                let info = self.device.axes.iter().find(|a| a.code == axis);
                info.is_some_and(|i| {
                    let [min, max, rest] = [i.min, i.max, off].map(f64::from);
                    on < off && rest - min >= HIGH * (max - min)
                })
            }
            Switch::Button { button } | Switch::Toggle { button } => self.rest.button(button),
        }
    }

    /// Commandes hors de leur position de repos, boutons relâchés compris.
    fn moved_switches(&self, raw: &RawState) -> Vec<Switch> {
        let mut moved = self.switches(raw);
        if !self.device.is_gamepad() {
            let buttons = self.device.buttons.iter().copied();
            let released = buttons.filter(|&b| self.rest.button(b) && !raw.button(b));
            moved.extend(released.map(|button| Switch::Button { button }));
        }
        moved
    }

    /// L'interrupteur est-il dans la position du début ?
    fn at_rest(&self, switch: Switch, raw: &RawState) -> bool {
        match switch {
            Switch::Axis { axis, off, on } => {
                let travel = f64::from(on) - f64::from(off);
                (self.deviation(raw, axis) / travel).abs() < DISTURBED
            }
            Switch::Button { button } | Switch::Toggle { button } => {
                raw.button(button) == self.rest.button(button)
            }
        }
    }

    /// Une commande de l'appareil a-t-elle bougé entre ces deux états ?
    fn moved(&self, a: &RawState, b: &RawState) -> bool {
        let axes = self.device.axes.iter();
        let mut axes = axes.filter(|i| STICK_AXES.contains(&i.code));
        let far = |i: &AxisInfo| {
            let gap = f64::from(a.axis(i.code)) - f64::from(b.axis(i.code));
            gap.abs() > STILL * (f64::from(i.max) - f64::from(i.min))
        };
        let mut buttons = self.device.buttons.iter();
        axes.any(far) || buttons.any(|&k| a.button(k) != b.button(k))
    }

    /// Manches revenus à leur position de repos.
    fn centered(&self, raw: &RawState) -> bool {
        let mut sticks = self.free_sticks(MIN_TRAVEL);
        sticks.all(|(code, travel)| self.deviation(raw, code).abs() < DISTURBED * travel)
    }

    /// Roulis en µs, appris en dernier ; 0 avant.
    fn roll_us(&self, raw: &RawState) -> u16 {
        let roll = self.found.get(3);
        roll.map_or(0, |r| r.pulse(raw.axis(r.axis)))
    }

    /// Interrupteur ou bouton actionné, sauf ceux déjà appris.
    fn find_switch(&self, raw: &RawState) -> Result<Switch, WizardError> {
        only(&self.switches(raw))
    }

    fn switches(&self, raw: &RawState) -> Vec<Switch> {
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
        // Un interrupteur appris peut être resté haut.
        let angle = self.aux.iter().find(|a| a.number == 2).map(|a| a.source);
        let learned = match self.step {
            WizardStep::PauseOn => [self.arm, angle, None],
            WizardStep::RespawnOn => [self.arm, angle, self.pause],
            _ => [self.arm, None, None],
        };
        moved.retain(|m| learned.iter().flatten().all(|l| l.control() != m.control()));
        moved
    }
}

fn only(moved: &[Switch]) -> Result<Switch, WizardError> {
    match *moved {
        [found] => Ok(found),
        [] => Err(WizardError::NoMovement),
        _ => Err(WizardError::SeveralMovements),
    }
}
