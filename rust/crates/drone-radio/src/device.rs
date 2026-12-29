//! Recherche des radios et des manettes.
//!
//! Le tri se fait dans `/sys`, sans ouvrir les appareils : un clavier ou une souris
//! n'est donc jamais lu. Seul un appareil reconnu est ouvert, pour ses plages d'axes.

use crate::defaults::{ABS_RX, ABS_RY, ABS_X, ABS_Y};
use crate::link::Link;
use crate::raw::RawState;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const SYSFS: &str = "/sys/class/input";
/// Le noyau écrit des mots de la taille de ses `long`.
const WORD_BITS: usize = usize::BITS as usize;

// Codes du noyau Linux (input-event-codes.h).
const KEY_A: u16 = 30;
const BTN_MOUSE: std::ops::Range<u16> = 0x110..0x118;
const BTN_SOUTH: u16 = 0x130;
const BTN_DPAD: std::ops::Range<u16> = 0x220..0x224;
const ABS_HAT0X: u16 = 16;
/// EdgeTX et OpenTX en manche USB, quel que soit le modèle de radio (pid.codes).
const OPENTX: (u16, u16) = (0x1209, 0x4f54);
const BTN_DIGITIZER: std::ops::Range<u16> = 0x140..0x150;
/// Options sur une DualSense : ouvre la pause, donc ne pilote jamais.
pub(crate) const BTN_START: u16 = 0x13b;
/// Axes de manche. Après viennent les croix directionnelles, la pression, le tactile.
pub(crate) const STICK_AXES: std::ops::Range<u16> = 0..16;
/// Pointeur, écran tactile, pavé tactile, accéléromètre.
const FOREIGN_PROPERTIES: [u16; 4] = [0, 1, 2, 6];

/// Identité stable d'un appareil. Sans numéro de série, qui serait une donnée personnelle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceId {
    pub name: String,
    pub vendor: u16,
    pub product: u16,
}

/// Plage annoncée par le pilote pour un axe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisInfo {
    pub code: u16,
    pub min: i32,
    pub max: i32,
}

/// Radio ou manette trouvée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub path: PathBuf,
    /// Vide si l'appareil n'a pas pu être ouvert.
    pub axes: Vec<AxisInfo>,
    pub buttons: Vec<u16>,
    /// Pourquoi l'appareil n'a pas pu être ouvert (souvent : accès refusé).
    pub problem: Option<String>,
}

impl DeviceInfo {
    /// Manette de jeu plutôt que radio : manches courts et gaz recentrés, à signaler au pilote.
    ///
    /// `BTN_SOUTH` ne suffit pas : une radio EdgeTX ou OpenTX s'annonce aussi « Game Pad ».
    /// Une manette a en plus une croix directionnelle. Faux si `axes` n'est pas rempli.
    pub fn is_gamepad(&self) -> bool {
        let cross = self.axes.iter().any(|a| a.code == ABS_HAT0X)
            || self.buttons.iter().any(|b| BTN_DPAD.contains(b));
        self.buttons.contains(&BTN_SOUTH) && cross && (self.id.vendor, self.id.product) != OPENTX
    }

    /// Manches d'une manette, sans étalonnage : gauche (droite, haut) puis droit, de -1 à 1.
    pub fn hands(&self, raw: &RawState) -> [f64; 4] {
        [(ABS_X, 1.0), (ABS_Y, -1.0), (ABS_RX, 1.0), (ABS_RY, -1.0)].map(|(code, sign)| {
            let axis = self.axes.iter().find(|a| a.code == code && a.max > a.min);
            axis.map_or(0.0, |a| {
                let (min, max) = (f64::from(a.min), f64::from(a.max));
                let share = (f64::from(raw.axis(code)) - min) / (max - min);
                sign * (2.0 * share - 1.0).clamp(-1.0, 1.0)
            })
        })
    }
}

/// Radios et manettes branchées. Un appareil présent mais inaccessible est listé avec sa raison.
pub fn list_devices() -> io::Result<Vec<DeviceInfo>> {
    let mut devices = scan()?;
    for device in &mut devices {
        match Link::open(&device.path).and_then(|link| link.axes()) {
            Ok(axes) => device.axes = axes,
            Err(e) => device.problem = Some(e.to_string()),
        }
    }
    Ok(devices)
}

/// Appareil à utiliser, ou pourquoi aucun ne l'est.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceChoice<'a> {
    Ready(&'a DeviceInfo),
    /// Rien n'est branché.
    Nothing,
    /// L'appareil habituel n'est pas là, un autre oui : jamais de changement en silence.
    Absent,
    /// Plusieurs appareils et aucun choix gardé : demander.
    Several,
    /// Deux appareils du même modèle : rien ne les distingue.
    Twins,
    /// Branché, mais le système refuse son ouverture.
    Unreadable(&'a DeviceInfo),
}

/// `wanted` : l'appareil choisi par le pilote, s'il en a choisi un.
pub fn choose_device<'a>(devices: &'a [DeviceInfo], wanted: Option<&DeviceId>) -> DeviceChoice<'a> {
    let mut fitting = devices.iter().filter(|d| wanted.is_none_or(|w| d.id == *w));
    match (fitting.next(), fitting.next()) {
        (None, _) if devices.is_empty() => DeviceChoice::Nothing,
        (None, _) => DeviceChoice::Absent,
        (Some(a), Some(b)) if a.id == b.id => DeviceChoice::Twins,
        (Some(_), Some(_)) => DeviceChoice::Several,
        (Some(d), None) if d.problem.is_some() => DeviceChoice::Unreadable(d),
        (Some(d), None) => DeviceChoice::Ready(d),
    }
}

/// Cherche dans `/sys`, sans ouvrir aucun appareil. `axes` et `problem` restent vides.
pub(crate) fn scan() -> io::Result<Vec<DeviceInfo>> {
    let entries = match std::fs::read_dir(SYSFS) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut devices: Vec<_> = entries
        .filter_map(|entry| read_entry(&entry.ok()?.path()))
        .collect();
    devices.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(devices)
}

/// `None` : autre chose qu'une radio, ou appareil débranché pendant la lecture.
fn read_entry(entry: &Path) -> Option<DeviceInfo> {
    let event = entry.file_name()?.to_str()?;
    if !event.starts_with("event") {
        return None;
    }
    let read = |file: &str| {
        let bytes = std::fs::read(entry.join("device").join(file)).ok()?;
        Some(String::from_utf8_lossy(&bytes).trim_end().to_string())
    };
    let hex = |file: &str| u16::from_str_radix(&read(file)?, 16).ok();
    let keys = read("capabilities/key")?;
    if !is_controller(&read("properties")?, &keys, &read("capabilities/abs")?) {
        return None;
    }
    Some(DeviceInfo {
        id: DeviceId {
            name: read("name")?,
            vendor: hex("id/vendor")?,
            product: hex("id/product")?,
        },
        path: Path::new("/dev/input").join(event),
        axes: Vec::new(),
        buttons: parse_bitmap(&keys)?,
        problem: None,
    })
}

/// Un manche ou une manette : au moins quatre axes de manche, et rien d'un clavier, d'une
/// souris, d'une surface tactile ou d'un capteur de mouvement.
fn is_controller(properties: &str, keys: &str, axes: &str) -> bool {
    let (Some(properties), Some(keys), Some(axes)) = (
        parse_bitmap(properties),
        parse_bitmap(keys),
        parse_bitmap(axes),
    ) else {
        return false;
    };
    let foreign_key = |k: &u16| *k == KEY_A || BTN_MOUSE.contains(k) || BTN_DIGITIZER.contains(k);
    axes.iter().filter(|a| STICK_AXES.contains(a)).count() >= 4
        && !keys.iter().any(foreign_key)
        && !properties.iter().any(|p| FOREIGN_PROPERTIES.contains(p))
}

/// Codes présents dans un champ de bits de `/sys` : mots hexadécimaux, le plus haut d'abord.
fn parse_bitmap(text: &str) -> Option<Vec<u16>> {
    let mut codes = Vec::new();
    for (word, base) in text.split_whitespace().rev().zip((0..).step_by(WORD_BITS)) {
        let word = u64::from_str_radix(word, 16).ok()?;
        codes.extend(
            (0..64)
                .filter(|bit| word >> bit & 1 == 1)
                .map(|bit| base + bit),
        );
    }
    Some(codes)
}

#[cfg(test)]
mod tests {
    use super::is_controller;

    /// Écrit des codes comme `/sys` : mots de 64 bits en hexadécimal, le plus haut d'abord.
    fn bitmap(codes: impl IntoIterator<Item = usize>) -> String {
        let mut words = [0u64; 12];
        for code in codes {
            words[code / 64] |= 1 << (code % 64);
        }
        let words: Vec<_> = words.iter().rev().map(|w| format!("{w:x}")).collect();
        words.join(" ") + "\n"
    }

    #[test]
    fn only_sticks_and_gamepads_are_kept() {
        let none = || bitmap([]);
        let cases = [
            (
                "DualSense",
                none(),
                bitmap(0x130..0x13f),
                bitmap([0, 1, 2, 3, 4, 5, 16, 17]),
                true,
            ),
            ("ses capteurs", bitmap([6]), none(), bitmap(0..6), false),
            (
                "son pavé tactile",
                bitmap([0, 2]),
                bitmap([0x110, 0x145, 0x14a]),
                bitmap([0, 1, 47, 53, 54, 57]),
                false,
            ),
            (
                "radio USB",
                none(),
                bitmap(0x120..0x138),
                bitmap(0..8),
                true,
            ),
            ("radio sans bouton", none(), none(), bitmap(0..8), true),
            ("clavier", none(), bitmap(1..100), bitmap([32]), false),
            (
                "clavier qui annonce des axes",
                none(),
                bitmap(1..100),
                bitmap(0..8),
                false,
            ),
            ("souris", none(), bitmap(0x110..0x118), none(), false),
            (
                "tablette",
                bitmap([0]),
                bitmap([0x140, 0x14a]),
                bitmap([0, 1, 2, 8, 24, 26, 27]),
                false,
            ),
            ("illisible", none(), "zz".into(), bitmap(0..8), false),
        ];
        for (name, properties, keys, axes, expected) in cases {
            assert_eq!(is_controller(&properties, &keys, &axes), expected, "{name}");
        }
    }
}
