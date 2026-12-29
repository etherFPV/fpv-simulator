//! Étalonnage d'un appareil : quel axe pour quelle voie, et avec quelles bornes.
//!
//! Un fichier TOML par appareil, dans un dossier choisi par l'appelant.
//! Un fichier douteux est refusé avec une explication, jamais réparé en silence.

use crate::defaults::{ABS_RX, ABS_RY, ABS_X, ABS_Y};
use crate::device::{BTN_START, DeviceId, DeviceInfo};
use crate::raw::{AXIS_COUNT, BUTTON_COUNT, RawState};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
/// Un vrai fichier fait moins de 2 Kio.
const MAX_FILE_BYTES: u64 = 64 * 1024;
/// Part de la demi-course ignorée au repos : le ressort ne ramène jamais au même point.
const THROTTLE_REST: f64 = 0.08;
/// Au-delà, le pilote perdrait trop de précision [supposé].
const MAX_DEADZONE: u8 = 20;
/// AUX2 à AUX12 : AUX1 est l'armement, et il y a 16 voies en tout.
const AUX_NUMBERS: std::ops::RangeInclusive<u8> = 2..=12;

/// Étalonnage complet d'un appareil.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    pub version: u32,
    /// Manche des gaz à ressort : relâché, il donne zéro ; seule la moitié haute compte.
    #[serde(default)]
    pub throttle_from_center: bool,
    /// Zone morte du roulis, du tangage et du lacet, en % de la demi-course. Manette seulement.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub deadzone_percent: u8,
    pub device: DeviceId,
    pub roll: AxisCal,
    pub pitch: AxisCal,
    pub throttle: AxisCal,
    pub yaw: AxisCal,
    /// Voie AUX1.
    pub arm: Switch,
    /// Voies AUX2 à AUX12, facultatives. Une voie absente reste à 1000 µs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aux: Vec<Aux>,
    /// Interrupteurs de la radio qui commandent le jeu, pas le drone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<Switch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub respawn: Option<Switch>,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Bornes brutes d'un manche. `inverted` : la valeur brute maximale donne 1000 µs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisCal {
    pub axis: u16,
    pub min: i32,
    pub center: i32,
    pub max: i32,
    pub inverted: bool,
}

/// Source d'une voie à positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Switch {
    /// Interrupteur ou potentiomètre lu comme un axe : `off` donne 1000 µs, `on` 2000 µs.
    Axis { axis: u16, off: i32, on: i32 },
    /// Interrupteur lu comme un bouton : actif tant qu'il est enfoncé.
    Button { button: u16 },
    /// Bouton à bascule : chaque appui change l'état.
    Toggle { button: u16 },
}

/// Voie auxiliaire : `number = 2` désigne AUX2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aux {
    pub number: u8,
    pub source: Switch,
}

/// Refus d'un étalonnage, avec sa raison.
#[derive(Debug)]
pub enum CalibrationError {
    /// Fichier illisible ou impossible à écrire.
    Io(PathBuf, io::Error),
    /// Le texte n'est pas un étalonnage.
    Syntax(String),
    /// Une valeur est absurde.
    Invalid(String),
    /// L'étalonnage ne correspond pas à cet appareil.
    DeviceMismatch(String),
    /// L'appareil n'a pas les quatre axes nécessaires.
    NotEnoughAxes,
}

impl fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, error) => write!(f, "fichier {} : {error}", path.display()),
            Self::Syntax(why) => write!(f, "étalonnage illisible : {why}"),
            Self::Invalid(why) => write!(f, "étalonnage refusé : {why}"),
            Self::DeviceMismatch(why) => {
                write!(f, "étalonnage d'un autre appareil, à refaire : {why}")
            }
            Self::NotEnoughAxes => write!(f, "l'appareil n'a pas quatre axes de manches"),
        }
    }
}

impl std::error::Error for CalibrationError {}

fn invalid<T>(why: impl Into<String>) -> Result<T, CalibrationError> {
    Err(CalibrationError::Invalid(why.into()))
}

impl Calibration {
    pub(crate) fn new(
        device: DeviceId,
        [roll, pitch, throttle, yaw]: [AxisCal; 4],
        arm: Switch,
    ) -> Self {
        Self {
            version: VERSION,
            throttle_from_center: false,
            deadzone_percent: 0,
            device,
            roll,
            pitch,
            throttle,
            yaw,
            arm,
            aux: Vec::new(),
            pause: None,
            respawn: None,
        }
    }

    /// Lit et contrôle un étalonnage.
    pub fn from_toml(text: &str) -> Result<Self, CalibrationError> {
        let cal: Self =
            toml::from_str(text).map_err(|e| CalibrationError::Syntax(e.to_string()))?;
        cal.validate()?;
        Ok(cal)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("structure toujours représentable en TOML")
    }

    /// Lit l'étalonnage de cet appareil. `None` s'il n'a jamais été étalonné.
    pub fn load(dir: &Path, device: &DeviceInfo) -> Result<Option<Self>, CalibrationError> {
        let path = dir.join(file_name(&device.id));
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(CalibrationError::Io(path, e)),
        };
        let mut text = String::new();
        if let Err(e) = file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text) {
            return Err(CalibrationError::Io(path, e));
        }
        if text.len() as u64 > MAX_FILE_BYTES {
            return invalid("fichier trop gros");
        }
        let cal = Self::from_toml(&text)?;
        cal.check_device(device)?;
        Ok(Some(cal))
    }

    /// Enregistre dans `dir`, créé au besoin. Une coupure ne laisse jamais un fichier à moitié écrit.
    /// L'étalonnage remplacé reste à côté, sous `.precedent.toml` ; abîmé, sous `.abime.toml`, et
    /// le dernier lisible reste en place.
    pub fn save(&self, dir: &Path) -> Result<PathBuf, CalibrationError> {
        self.write(dir, false)
    }

    /// Enregistre un sens d'axe ou une zone morte changés à la main. `.precedent.toml` reste
    /// l'étalonnage d'avant le premier de ces changements, même après plusieurs.
    pub fn save_adjustment(&self, dir: &Path) -> Result<PathBuf, CalibrationError> {
        self.write(dir, true)
    }

    fn write(&self, dir: &Path, adjustment: bool) -> Result<PathBuf, CalibrationError> {
        self.validate()?;
        let path = dir.join(file_name(&self.device));
        let temporary = path.with_extension("tmp");
        let write = || {
            std::fs::create_dir_all(dir)?;
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(self.to_toml().as_bytes())?;
            file.sync_all()?;
            // Le même texte enregistré deux fois ne doit pas effacer le vrai précédent.
            let old = std::fs::read(&path).ok();
            if let Some(old) = old.filter(|old| old != self.to_toml().as_bytes()) {
                let good = Self::from_toml(&String::from_utf8_lossy(&old)).is_ok();
                let previous =
                    path.with_extension(if good { "precedent.toml" } else { "abime.toml" });
                let kept = std::fs::read_to_string(&previous).ok();
                let kept = kept.and_then(|t| Self::from_toml(&t).ok());
                if !(good && adjustment && kept.is_some_and(|k| k.learned() == self.learned())) {
                    let copy = path.with_extension("precedent.tmp");
                    std::fs::copy(&path, &copy)?;
                    std::fs::rename(&copy, previous)?;
                }
            }
            std::fs::rename(&temporary, &path)
        };
        match write() {
            Ok(()) => Ok(path),
            Err(e) => Err(CalibrationError::Io(path, e)),
        }
    }

    /// Mode de manches d'une manette, de 1 à 4 ; `None` pour une autre disposition. Sur une radio,
    /// les numéros d'axes ne disent rien des manches.
    pub fn stick_mode(&self) -> Option<u8> {
        let axes = [&self.roll, &self.pitch, &self.throttle, &self.yaw].map(|s| s.axis);
        (1..=4).find(|m| mode_axes(*m) == Some(axes))
    }

    /// Change de mode : les axes se déplacent, le sens reste à sa voie. Faux si ce mode n'existe
    /// pas ou si les manches ne sont pas ceux d'une manette : rien ne change alors.
    pub fn set_stick_mode(&mut self, mode: u8) -> bool {
        let (Some(axes), Some(_)) = (mode_axes(mode), self.stick_mode()) else {
            return false;
        };
        let old = self.sticks().map(|(_, s)| s);
        let sticks = [
            &mut self.roll,
            &mut self.pitch,
            &mut self.throttle,
            &mut self.yaw,
        ];
        for (stick, axis) in sticks.into_iter().zip(axes) {
            if let Some(from) = old.iter().find(|s| s.axis == axis) {
                *stick = AxisCal {
                    inverted: stick.inverted,
                    ..*from
                };
            }
        }
        true
    }

    /// Ce que l'étalonnage a appris, sans les réglages faits ensuite à la main.
    fn learned(&self) -> Self {
        let mut learned = self.clone();
        learned.set_stick_mode(2);
        learned.deadzone_percent = 0;
        let sticks = [
            &mut learned.roll,
            &mut learned.pitch,
            &mut learned.throttle,
            &mut learned.yaw,
        ];
        sticks.into_iter().for_each(|s| s.inverted = false);
        learned
    }

    pub fn validate(&self) -> Result<(), CalibrationError> {
        if self.version != VERSION {
            return invalid(format!(
                "version {} inconnue, attendue {VERSION}",
                self.version
            ));
        }
        let sticks = self.sticks();
        for (i, (name, stick)) in sticks.iter().enumerate() {
            stick.validate(name)?;
            if let Some((other, _)) = sticks[..i].iter().find(|(_, s)| s.axis == stick.axis) {
                return invalid(format!("{other} et {name} utilisent le même axe"));
            }
        }
        if self.deadzone_percent > MAX_DEADZONE {
            return invalid(format!("zone morte de plus de {MAX_DEADZONE} %"));
        }
        let mut used = Vec::new();
        for aux in &self.aux {
            if !AUX_NUMBERS.contains(&aux.number) || used.contains(&aux.number) {
                return invalid(format!("voie AUX{} inconnue ou en double", aux.number));
            }
            used.push(aux.number);
        }
        for (name, switch) in self.switches() {
            switch.validate(&name)?;
            if let Switch::Axis { axis, .. } = switch
                && let Some((stick, _)) = sticks.iter().find(|(_, s)| s.axis == axis)
            {
                return invalid(format!("{name} utilise l'axe de {stick}"));
            }
        }
        for (name, game) in self.game_switches() {
            let same =
                |(other, s): &(String, Switch)| *other != name && s.control() == game.control();
            if let Some((other, _)) = self.switches().find(same) {
                return invalid(format!("{name} et {other} utilisent la même commande"));
            }
        }
        Ok(())
    }

    /// Impulsion d'un manche à ressort, zone morte comprise, de 1000 à 2000 µs.
    pub(crate) fn stick_pulse(&self, stick: &AxisCal, raw: i32) -> u16 {
        let (unit, dead) = (stick.unit(raw), f64::from(self.deadzone_percent) / 100.0);
        let used = ((unit.abs() - dead) / (1.0 - dead)).max(0.0);
        (1500.0 + 500.0 * used.copysign(unit)).round() as u16
    }

    /// Impulsion des gaz, de 1000 à 2000 µs.
    pub(crate) fn throttle_pulse(&self, raw: i32) -> u16 {
        if !self.throttle_from_center {
            return self.throttle.pulse(raw);
        }
        let used = (self.throttle.unit(raw) - THROTTLE_REST) / (1.0 - THROTTLE_REST);
        (1000.0 + 1000.0 * used.max(0.0)).round() as u16
    }

    fn sticks(&self) -> [(&'static str, AxisCal); 4] {
        [
            ("roll", self.roll),
            ("pitch", self.pitch),
            ("throttle", self.throttle),
            ("yaw", self.yaw),
        ]
    }

    fn switches(&self) -> impl Iterator<Item = (String, Switch)> {
        let aux = self.aux.iter();
        std::iter::once(("arm".to_string(), self.arm))
            .chain(aux.map(|a| (format!("AUX{}", a.number), a.source)))
            .chain(self.game_switches())
    }

    fn game_switches(&self) -> impl Iterator<Item = (String, Switch)> {
        [("pause", self.pause), ("respawn", self.respawn)]
            .into_iter()
            .filter_map(|(name, s)| Some((name.to_string(), s?)))
    }

    /// L'appareil a-t-il bien ces axes, ces boutons et ces plages ?
    fn check_device(&self, device: &DeviceInfo) -> Result<(), CalibrationError> {
        let mismatch = |why: String| Err(CalibrationError::DeviceMismatch(why));
        if self.device != device.id {
            return mismatch(format!("fait pour « {} »", self.device.name));
        }
        let pauses = |s: Switch| matches!(s, Switch::Button { button } | Switch::Toggle { button } if button == BTN_START);
        if device.is_gamepad() && self.switches().any(|(_, s)| pauses(s)) {
            return invalid("le bouton Options ouvre la pause, il ne peut pas piloter");
        }
        if self.deadzone_percent > 0 && !device.is_gamepad() && device.problem.is_none() {
            return invalid("la zone morte est réservée aux manettes");
        }
        if device.problem.is_some() {
            return Ok(()); // plages inconnues : rien à comparer
        }
        let mut axes: Vec<(String, u16, i32, i32)> = Vec::new();
        for (name, s) in self.sticks() {
            axes.push((name.to_string(), s.axis, s.min, s.max));
        }
        for (name, switch) in self.switches() {
            match switch {
                Switch::Axis { axis, off, on } => axes.push((name, axis, off.min(on), off.max(on))),
                Switch::Button { button } | Switch::Toggle { button } => {
                    if !device.buttons.contains(&button) {
                        return mismatch(format!("{name} : pas de bouton {button}"));
                    }
                }
            }
        }
        for (name, code, min, max) in axes {
            let known = device.axes.iter().find(|a| a.code == code);
            if !known.is_some_and(|a| a.min <= min && max <= a.max) {
                return mismatch(format!("{name} : axe {code} absent ou de plage différente"));
            }
        }
        Ok(())
    }
}

/// Axes de roulis, tangage, gaz et lacet d'une manette dans ce mode.
fn mode_axes(mode: u8) -> Option<[u16; 4]> {
    Some(match mode {
        1 => [ABS_RX, ABS_Y, ABS_RY, ABS_X],
        2 => [ABS_RX, ABS_RY, ABS_Y, ABS_X],
        3 => [ABS_X, ABS_Y, ABS_RY, ABS_RX],
        4 => [ABS_X, ABS_RY, ABS_Y, ABS_RX],
        _ => return None,
    })
}

impl AxisCal {
    fn validate(&self, name: &str) -> Result<(), CalibrationError> {
        if usize::from(self.axis) >= AXIS_COUNT {
            return invalid(format!("{name}.axis = {} n'existe pas", self.axis));
        }
        if !self.center_is_usable() {
            return invalid(format!(
                "{name} : il faut min < center < max, avec le centre loin des bords (lu {}, {}, {})",
                self.min, self.center, self.max
            ));
        }
        Ok(())
    }

    /// Le centre est à au moins 10 % de la course de chaque bord.
    pub(crate) fn center_is_usable(&self) -> bool {
        let [min, center, max] = [self.min, self.center, self.max].map(i64::from);
        let margin = (max - min) / 10;
        min < center && center < max && center - min >= margin && max - center >= margin
    }

    /// Impulsion de 1000 à 2000 µs, linéaire de chaque côté du centre.
    pub(crate) fn pulse(&self, raw: i32) -> u16 {
        (1500.0 + 500.0 * self.unit(raw)).round() as u16
    }

    /// Position de -1 à 1, zéro au centre.
    fn unit(&self, raw: i32) -> f64 {
        let value = f64::from(raw.clamp(self.min, self.max)) - f64::from(self.center);
        let side = if value < 0.0 { self.min } else { self.max };
        let unit = value / (f64::from(side) - f64::from(self.center)).abs();
        if self.inverted { -unit } else { unit }
    }
}

impl Switch {
    /// Commande physique : bouton ou axe, et son code.
    pub(crate) fn control(self) -> (bool, u16) {
        match self {
            Self::Axis { axis, .. } => (false, axis),
            Self::Button { button } | Self::Toggle { button } => (true, button),
        }
    }

    /// Bouton tenu, ou interrupteur plus près de `on` que de `off`.
    pub fn held(self, raw: &RawState) -> bool {
        match self {
            Self::Axis { axis, off, on } => {
                let far = |end: i32| (i64::from(raw.axis(axis)) - i64::from(end)).abs();
                far(on) < far(off)
            }
            Self::Button { button } | Self::Toggle { button } => raw.button(button),
        }
    }

    fn validate(&self, name: &str) -> Result<(), CalibrationError> {
        match *self {
            Self::Axis { axis, .. } if usize::from(axis) >= AXIS_COUNT => {
                invalid(format!("{name} : l'axe {axis} n'existe pas"))
            }
            Self::Axis { off, on, .. } if off == on => {
                invalid(format!("{name} : off et on sont égaux"))
            }
            Self::Button { button } | Self::Toggle { button }
                if usize::from(button) >= BUTTON_COUNT =>
            {
                invalid(format!("{name} : le bouton {button} n'existe pas"))
            }
            _ => Ok(()),
        }
    }
}

/// Un fichier par modèle d'appareil. Le nom vient de l'appareil : il est nettoyé.
fn file_name(id: &DeviceId) -> String {
    let clean = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        }
    };
    let name: String = id.name.chars().take(60).map(clean).collect();
    format!("radio-{:04x}-{:04x}-{name}.toml", id.vendor, id.product)
}
