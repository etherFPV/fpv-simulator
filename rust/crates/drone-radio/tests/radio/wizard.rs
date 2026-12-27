use crate::support::{LX, LY, RX, RY, TRIANGLE, dualsense, dualsense_rest, radio};
use drone_radio::{
    CalibrationWizard, RawState, Switch, WizardError, WizardStep, default_calibration,
};

fn show(wizard: &mut CalibrationWizard, base: &RawState, axes: &[(u16, i32)]) -> RawState {
    let mut raw = *base;
    for &(axis, value) in axes {
        raw.set_axis(axis, value);
    }
    wizard.observe(&raw);
    raw
}

/// Radio à l'ordre inhabituel : gaz 0, lacet 1, roulis 2 (à l'envers), tangage 3, armement 6.
fn odd_radio_rest() -> RawState {
    let mut raw = RawState::default();
    raw.set_axis(0, 10);
    raw.set_axis(1, 1020);
    raw.set_axis(2, 1030);
    raw.set_axis(3, 1024);
    raw
}

fn until_controls(wizard: &mut CalibrationWizard, rest: &RawState) {
    show(wizard, rest, &[]);
    wizard.confirm().unwrap();
    show(wizard, rest, &[(0, 10), (1, 20), (2, 30), (3, 40)]);
    show(wizard, rest, &[(0, 2000), (1, 2010), (2, 2020), (3, 2030)]);
    show(wizard, rest, &[]);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::ThrottleUp);
}

#[test]
fn radio_with_unusual_axis_order_is_learned() {
    let rest = odd_radio_rest();
    let mut wizard = CalibrationWizard::new(&radio());
    until_controls(&mut wizard, &rest);
    // Le manche des gaz reste en haut ensuite, comme sur une vraie radio.
    for (axis, value, next) in [
        (0, 2000, WizardStep::YawRight),
        (1, 2010, WizardStep::PitchForward),
        (3, 2030, WizardStep::RollRight),
        (2, 30, WizardStep::ArmOn),
    ] {
        show(&mut wizard, &rest, &[(0, 2000), (axis, value)]);
        assert_eq!(wizard.confirm().unwrap(), next);
    }
    show(&mut wizard, &rest, &[(6, 2047)]);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::Done);

    let cal = wizard.calibration().unwrap();
    assert_eq!(
        [
            cal.roll.axis,
            cal.pitch.axis,
            cal.throttle.axis,
            cal.yaw.axis
        ],
        [2, 3, 0, 1]
    );
    assert!(cal.roll.inverted && !cal.pitch.inverted);
    assert_eq!(
        (cal.roll.min, cal.roll.center, cal.roll.max),
        (30, 1030, 2020)
    );
    assert_eq!(cal.throttle.center, 1005, "gaz linéaires, sans centre");
    assert_eq!(
        cal.arm,
        Switch::Axis {
            axis: 6,
            off: 0,
            on: 2047
        }
    );
    cal.validate().unwrap();
}

#[test]
fn gamepad_wizard_finds_the_default_layout() {
    let rest = dualsense_rest();
    let mut wizard = CalibrationWizard::new(&dualsense());
    show(&mut wizard, &rest, &[]);
    wizard.confirm().unwrap();
    show(&mut wizard, &rest, &[(LX, 0), (LY, 0), (RX, 0), (RY, 0)]);
    show(
        &mut wizard,
        &rest,
        &[(LX, 255), (LY, 255), (RX, 255), (RY, 255)],
    );
    wizard.confirm().unwrap();
    for (axis, value) in [(LY, 0), (LX, 255), (RY, 0), (RX, 255)] {
        show(&mut wizard, &rest, &[(axis, value)]);
        wizard.confirm().unwrap();
    }
    let mut raw = rest;
    raw.set_button(TRIANGLE, true);
    wizard.observe(&raw);
    wizard.confirm().unwrap();
    let mut expected = default_calibration(&dualsense()).unwrap();
    expected.throttle.center = 127;
    assert_eq!(wizard.calibration().unwrap(), expected);
}

#[test]
fn unclear_gestures_are_refused_and_can_be_retried() {
    let rest = odd_radio_rest();
    let mut wizard = CalibrationWizard::new(&radio());
    assert_eq!(wizard.confirm(), Err(WizardError::NothingObserved));
    show(&mut wizard, &rest, &[]);
    wizard.confirm().unwrap();
    assert_eq!(wizard.confirm(), Err(WizardError::NotEnoughTravel));

    let mut wizard = CalibrationWizard::new(&radio());
    until_controls(&mut wizard, &rest);
    show(&mut wizard, &rest, &[]);
    assert_eq!(wizard.confirm(), Err(WizardError::NoMovement));
    show(&mut wizard, &rest, &[(0, 2000), (3, 40)]);
    assert_eq!(wizard.confirm(), Err(WizardError::SeveralMovements));
    assert_eq!(wizard.calibration(), None);
    show(&mut wizard, &rest, &[(0, 2000)]);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::YawRight);
}
