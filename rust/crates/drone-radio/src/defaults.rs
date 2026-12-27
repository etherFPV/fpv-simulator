//! Étalonnage de départ, utilisable avant tout passage par l'assistant.

use crate::calibration::{AxisCal, Calibration, CalibrationError, Switch};
use crate::device::{AxisInfo, DeviceInfo, STICK_AXES};

// Codes du noyau Linux (input-event-codes.h).
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_RX: u16 = 3;
const ABS_RY: u16 = 4;
/// Triangle sur une DualSense : un bouton que les menus utilisent peu.
const BTN_NORTH: u16 = 0x133;

/// Manette : mode 2 (gaz et lacet à gauche, tangage et roulis à droite), armement par Triangle.
///
/// Radio : quatre premiers axes en ordre AETR, armement sur le cinquième axe ou, à défaut,
/// le premier bouton. L'ordre réel dépend de la radio : l'assistant reste conseillé.
pub fn default_calibration(device: &DeviceInfo) -> Result<Calibration, CalibrationError> {
    let find = |code| device.axes.iter().find(|a| a.code == code);
    let gamepad = [find(ABS_RX), find(ABS_RY), find(ABS_Y), find(ABS_X)];
    let (sticks, arm) = if let [Some(roll), Some(pitch), Some(throttle), Some(yaw)] = gamepad
        && device.is_gamepad()
        && device.buttons.contains(&BTN_NORTH)
    {
        // Y vers le bas : tangage avant et gaz hauts sont des valeurs basses.
        let sticks = [
            full_range(roll, false),
            full_range(pitch, true),
            full_range(throttle, true),
            full_range(yaw, false),
        ];
        (sticks, Switch::Toggle { button: BTN_NORTH })
    } else {
        let mut axes = device.axes.iter().filter(|a| STICK_AXES.contains(&a.code));
        let mut next = || axes.next().ok_or(CalibrationError::NotEnoughAxes);
        let sticks = [next()?, next()?, next()?, next()?].map(|a| full_range(a, false));
        let arm = match (axes.next(), device.buttons.first()) {
            (Some(a), _) => Switch::Axis {
                axis: a.code,
                off: a.min,
                on: a.max,
            },
            (None, Some(&button)) => Switch::Button { button },
            (None, None) => {
                return Err(CalibrationError::Invalid(
                    "aucun interrupteur pour armer".into(),
                ));
            }
        };
        (sticks, arm)
    };
    let cal = Calibration::new(device.id.clone(), sticks, arm);
    cal.validate()?;
    Ok(cal)
}

fn full_range(info: &AxisInfo, inverted: bool) -> AxisCal {
    // Arrondi vers le haut : une plage de 0 à 255 a son repos à 128.
    let center = (i64::from(info.min) + i64::from(info.max) + 1).div_euclid(2) as i32;
    AxisCal {
        axis: info.code,
        min: info.min,
        center,
        max: info.max,
        inverted,
    }
}
