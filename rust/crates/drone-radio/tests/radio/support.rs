//! Appareils fictifs, sans matériel.

use drone_radio::{AxisInfo, DeviceId, DeviceInfo, RawState};

pub const LX: u16 = 0;
pub const LY: u16 = 1;
pub const RX: u16 = 3;
pub const RY: u16 = 4;
pub const TRIANGLE: u16 = 0x133;
pub const SQUARE: u16 = 0x134;

fn device(name: &str, vendor: u16, product: u16, axes: &[u16], max: i32) -> DeviceInfo {
    DeviceInfo {
        id: DeviceId {
            name: name.into(),
            vendor,
            product,
        },
        path: "/dev/input/event99".into(),
        axes: axes
            .iter()
            .map(|&code| AxisInfo { code, min: 0, max })
            .collect(),
        buttons: Vec::new(),
        problem: None,
    }
}

pub fn dualsense() -> DeviceInfo {
    let mut info = device(
        "Sony Interactive Entertainment DualSense Wireless Controller",
        0x054c,
        0x0ce6,
        &[0, 1, 2, 3, 4, 5, 16, 17],
        255,
    );
    info.buttons = (0x130..=0x13e).collect();
    info
}

/// Manches au centre, gâchettes relâchées.
pub fn dualsense_rest() -> RawState {
    let mut raw = RawState::default();
    for axis in [LX, LY, RX, RY] {
        raw.set_axis(axis, 128);
    }
    raw
}

/// Descripteur USB d'EdgeTX et d'OpenTX : « Game Pad » à 24 boutons, que Linux compte depuis
/// `BTN_GAMEPAD` puis `BTN_TRIGGER_HAPPY`. Huit axes, sans croix.
pub fn radio() -> DeviceInfo {
    let mut info = device(
        "OpenTX Radio Joystick",
        0x1209,
        0x4f54,
        &[0, 1, 2, 3, 4, 5, 6, 7],
        2047,
    );
    info.buttons = (0x130..0x140).chain(0x2c0..0x2c8).collect();
    info
}
