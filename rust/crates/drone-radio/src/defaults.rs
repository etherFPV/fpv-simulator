//! Étalonnage de départ, utilisable avant tout passage par l'assistant.

use crate::calibration::{Aux, AxisCal, Calibration, CalibrationError, Switch};
use crate::device::{AxisInfo, DeviceInfo, STICK_AXES};

// Codes du noyau Linux (input-event-codes.h).
pub(crate) const ABS_X: u16 = 0;
pub(crate) const ABS_Y: u16 = 1;
pub(crate) const ABS_RX: u16 = 3;
pub(crate) const ABS_RY: u16 = 4;
/// Triangle sur une DualSense : un bouton que les menus utilisent peu.
const BTN_NORTH: u16 = 0x133;
/// Carré sur une DualSense.
const BTN_WEST: u16 = 0x134;

/// Manette : mode 2 (gaz et lacet à gauche, tangage et roulis à droite), armement par Triangle,
/// mode Angle par Carré, gaz à zéro quand le manche est relâché.
///
/// Radio : quatre premiers axes en ordre AETR, armement sur le cinquième axe ou, à défaut,
/// le premier bouton, mode Angle sur le sixième axe s'il existe. L'ordre réel dépend de la
/// radio : l'assistant reste conseillé.
pub fn default_calibration(device: &DeviceInfo) -> Result<Calibration, CalibrationError> {
    let find = |code| device.axes.iter().find(|a| a.code == code);
    let gamepad = [find(ABS_RX), find(ABS_RY), find(ABS_Y), find(ABS_X)];
    let gamepad_buttons = [BTN_NORTH, BTN_WEST];
    let mut from_center = false;
    let (sticks, arm, angle) = if let [Some(roll), Some(pitch), Some(throttle), Some(yaw)] = gamepad
        && device.is_gamepad()
        && gamepad_buttons.iter().all(|b| device.buttons.contains(b))
    {
        // Y vers le bas : tangage avant et gaz hauts sont des valeurs basses.
        let sticks = [
            full_range(roll, false),
            full_range(pitch, true),
            full_range(throttle, true),
            full_range(yaw, false),
        ];
        from_center = true;
        let [arm, angle] = gamepad_buttons.map(|button| Switch::Toggle { button });
        (sticks, arm, Some(angle))
    } else {
        let mut axes = device.axes.iter().filter(|a| STICK_AXES.contains(&a.code));
        let mut next = || axes.next().ok_or(CalibrationError::NotEnoughAxes);
        let sticks = [next()?, next()?, next()?, next()?].map(|a| full_range(a, false));
        let switch = |a: &AxisInfo| Switch::Axis {
            axis: a.code,
            off: a.min,
            on: a.max,
        };
        let arm = match (axes.next(), device.buttons.first()) {
            (Some(a), _) => switch(a),
            (None, Some(&button)) => Switch::Button { button },
            (None, None) => {
                return Err(CalibrationError::Invalid(
                    "aucun interrupteur pour armer".into(),
                ));
            }
        };
        (sticks, arm, axes.next().map(switch))
    };
    let mut cal = Calibration::new(device.id.clone(), sticks, arm);
    cal.throttle_from_center = from_center;
    cal.aux = angle
        .map(|source| Aux { number: 2, source })
        .into_iter()
        .collect();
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
