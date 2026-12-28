use crate::support::{LX, LY, RX, RY, SQUARE, TRIANGLE, dualsense, dualsense_rest, radio};
use drone_radio::{
    Aux, CalibrationWizard, DeviceInfo, RawState, Switch, WizardError, WizardStep,
    default_calibration,
};

fn wizard_for(device: &DeviceInfo) -> CalibrationWizard {
    CalibrationWizard::new(device, &default_calibration(device).unwrap())
}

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
    let mut wizard = wizard_for(&radio());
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
    assert_eq!(wizard.confirm().unwrap(), WizardStep::AngleOn);
    assert_eq!(wizard.calibration(), None);
    // L'interrupteur d'armement est resté en haut : il ne doit pas être pris pour celui du mode.
    show(&mut wizard, &rest, &[(6, 2047), (7, 2047)]);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::PauseOn);
    // Les deux premiers sont restés hauts.
    let mut raw = show(&mut wizard, &rest, &[(6, 2047), (7, 2047)]);
    raw.set_button(0x131, true);
    wizard.observe(&raw);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::RespawnOn);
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
    let source = Switch::Axis {
        axis: 7,
        off: 0,
        on: 2047,
    };
    assert_eq!(cal.aux, [Aux { number: 2, source }]);
    assert_eq!(cal.pause, Some(Switch::Button { button: 0x131 }));
    assert_eq!(cal.respawn, None);
    assert!(!cal.throttle_from_center);
    cal.validate().unwrap();
}

/// Valider sans rien toucher garde les voies déjà réglées, même ajoutées à la main.
#[test]
fn recalibrating_keeps_the_other_switches() {
    let button = |button| Switch::Button { button };
    let mut previous = default_calibration(&radio()).unwrap();
    previous.aux = vec![
        Aux {
            number: 2,
            source: button(0x131),
        },
        Aux {
            number: 3,
            source: button(0x132),
        },
        // Pris par l'armement pendant le nouvel étalonnage.
        Aux {
            number: 4,
            source: button(0x133),
        },
    ];
    (previous.pause, previous.respawn) = (Some(button(0x134)), Some(button(0x135)));
    let rest = odd_radio_rest();
    let mut wizard = CalibrationWizard::new(&radio(), &previous);
    until_controls(&mut wizard, &rest);
    for (axis, value) in [(0, 2000), (1, 2010), (3, 2030), (2, 30)] {
        show(&mut wizard, &rest, &[(0, 2000), (axis, value)]);
        wizard.confirm().unwrap();
    }
    let mut raw = rest;
    raw.set_button(0x133, true);
    wizard.observe(&raw);
    for _ in 0..3 {
        wizard.confirm().unwrap();
    }
    assert_eq!(wizard.confirm().unwrap(), WizardStep::Done);
    let cal = wizard.calibration().unwrap();
    assert_eq!(cal.aux, previous.aux[..2]);
    assert_eq!((cal.pause, cal.respawn), (previous.pause, previous.respawn));
}

#[test]
fn gamepad_wizard_finds_the_default_layout() {
    let rest = dualsense_rest();
    let mut wizard = wizard_for(&dualsense());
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
    // Options ouvre la pause : elle ne s'apprend pas.
    raw.set_button(0x13b, true);
    wizard.observe(&raw);
    assert_eq!(wizard.confirm(), Err(WizardError::NoMovement));
    raw.set_button(0x13b, false);
    raw.set_button(TRIANGLE, true);
    wizard.observe(&raw);
    wizard.confirm().unwrap();
    // Triangle encore tenu.
    raw.set_button(SQUARE, true);
    wizard.observe(&raw);
    wizard.confirm().unwrap();
    let expected = default_calibration(&dualsense()).unwrap();
    assert!(expected.throttle_from_center);
    assert_eq!(wizard.calibration().unwrap(), expected);
}

#[test]
fn unclear_gestures_are_refused_and_can_be_retried() {
    let rest = odd_radio_rest();
    let mut wizard = wizard_for(&radio());
    assert_eq!(wizard.confirm(), Err(WizardError::NothingObserved));
    show(&mut wizard, &rest, &[]);
    wizard.confirm().unwrap();
    assert_eq!(wizard.confirm(), Err(WizardError::NotEnoughTravel));

    let mut wizard = wizard_for(&radio());
    until_controls(&mut wizard, &rest);
    show(&mut wizard, &rest, &[]);
    assert_eq!(wizard.confirm(), Err(WizardError::NoMovement));
    show(&mut wizard, &rest, &[(0, 2000), (3, 40)]);
    assert_eq!(wizard.confirm(), Err(WizardError::SeveralMovements));
    assert_eq!(wizard.calibration(), None);
    show(&mut wizard, &rest, &[(0, 2000)]);
    assert_eq!(wizard.confirm().unwrap(), WizardStep::YawRight);
}

/// Jusqu'à l'interrupteur d'armement, celui-ci (axe 6) étant à `arm` au repos.
fn until_arm(arm: i32) -> (CalibrationWizard, RawState) {
    let mut rest = odd_radio_rest();
    rest.set_axis(6, arm);
    let mut wizard = wizard_for(&radio());
    until_controls(&mut wizard, &rest);
    for (axis, value) in [(0, 2000), (1, 2010), (3, 2030), (2, 30)] {
        show(&mut wizard, &rest, &[(0, 2000), (axis, value)]);
        wizard.confirm().unwrap();
    }
    assert_eq!(wizard.step(), WizardStep::ArmOn);
    (wizard, rest)
}

/// Appris à l'envers, l'interrupteur armerait le drone en position désarmée.
#[test]
fn an_arm_switch_already_high_is_never_learned_upside_down() {
    let learn = |last: i32| {
        let (mut wizard, rest) = until_arm(2047);
        show(&mut wizard, &rest, &[(6, 0)]);
        // Valider deux fois de suite ne force pas le passage.
        for _ in 0..2 {
            assert_eq!(wizard.confirm(), Err(WizardError::ArmSwitchAlreadyHigh));
        }
        show(&mut wizard, &rest, &[(6, 2047)]);
        // Attendre ne suffit pas : seul le pilote sait où est « armé ».
        for t in 0..5 {
            assert_eq!(wizard.advance(f64::from(t)), Ok(WizardStep::ArmOn));
        }
        show(&mut wizard, &rest, &[(6, last)]);
        assert_eq!(wizard.confirm().unwrap(), WizardStep::AngleOn);
        while wizard.confirm().unwrap() != WizardStep::Done {}
        wizard.calibration().unwrap().arm
    };
    let axis = |off, on| Switch::Axis { axis: 6, off, on };
    assert_eq!(learn(2047), axis(0, 2047), "oublié en haut");
    assert_eq!(learn(0), axis(2047, 0), "voie à l'envers dans la radio");
}

#[test]
fn an_arm_button_already_pressed_is_refused_too() {
    let (mut wizard, mut raw) = until_arm(0);
    // Le repos a été pris bouton enfoncé.
    wizard.device_lost();
    raw.set_button(0x133, true);
    until_controls(&mut wizard, &raw);
    for (axis, value) in [(0, 2000), (1, 2010), (3, 2030), (2, 30)] {
        show(&mut wizard, &raw, &[(0, 2000), (axis, value)]);
        wizard.confirm().unwrap();
    }
    for (pressed, expected) in [
        (false, Err(WizardError::ArmSwitchAlreadyHigh)),
        (true, Ok(WizardStep::AngleOn)),
    ] {
        raw.set_button(0x133, pressed);
        wizard.observe(&raw);
        assert_eq!(wizard.confirm(), expected);
    }
}

/// Débrancher à n'importe quelle étape ramène au début, et le nouvel essai aboutit.
#[test]
fn unplugging_at_any_step_starts_again_and_still_succeeds() {
    let rest = odd_radio_rest();
    let gestures: [&[(u16, i32)]; 9] = [
        &[],
        &[],
        &[(0, 2000)],
        &[(1, 2010)],
        &[(3, 2030)],
        &[(2, 30)],
        &[(6, 2047)],
        &[(6, 2047), (7, 2047)],
        &[(6, 2047), (7, 2047), (4, 2047)],
    ];
    let run = |wizard: &mut CalibrationWizard, steps: usize| {
        for gesture in &gestures[..steps] {
            if wizard.step() == WizardStep::Extremes {
                show(wizard, &rest, &[(0, 10), (1, 20), (2, 30), (3, 40)]);
                show(wizard, &rest, &[(0, 2000), (1, 2010), (2, 2020), (3, 2030)]);
            }
            show(wizard, &rest, gesture);
            wizard.confirm().unwrap();
        }
    };
    let mut straight = wizard_for(&radio());
    run(&mut straight, 9);
    straight.confirm().unwrap();
    let expected = straight.calibration().unwrap();
    for steps in 0..=9 {
        let mut wizard = wizard_for(&radio());
        run(&mut wizard, steps);
        wizard.device_lost();
        assert_eq!(wizard.step(), WizardStep::Rest);
        assert_eq!(wizard.confirm(), Err(WizardError::NothingObserved));
        run(&mut wizard, 9);
        wizard.confirm().unwrap();
        assert_eq!(wizard.calibration().unwrap(), expected, "étape {steps}");
    }
}

/// Tout l'étalonnage avec la radio seule, sans clavier.
#[test]
fn held_gestures_are_enough_to_finish() {
    let rest = odd_radio_rest();
    let mut wizard = wizard_for(&radio());
    let mut time = 0.0;
    // Tient une position ; rend l'étape atteinte juste avant une seconde, puis après.
    let mut hold = |wizard: &mut CalibrationWizard, axes: &[(u16, i32)], seconds: f64| {
        let end = time + seconds;
        while time < end {
            time += 0.01;
            // Un manche tenu à la main tremble.
            let noise = if (time * 100.0) as i32 % 2 == 0 { 0 } else { 8 };
            let mut raw = rest;
            raw.set_axis(3, 1024 + noise);
            show(wizard, &raw, axes);
            wizard.advance(time)?;
        }
        Ok::<_, WizardError>(wizard.step())
    };
    assert_eq!(hold(&mut wizard, &[], 1.9), Ok(WizardStep::Rest));
    assert_eq!(hold(&mut wizard, &[], 0.2), Ok(WizardStep::Extremes));
    // Petits mouvements : la course n'est pas apprise.
    for value in [700, 1300] {
        hold(
            &mut wizard,
            &[(0, value), (1, value), (2, value), (3, value)],
            0.1,
        )
        .unwrap();
    }
    assert_eq!(hold(&mut wizard, &[], 3.0), Ok(WizardStep::Extremes));
    for value in [20, 2020] {
        hold(
            &mut wizard,
            &[(0, value), (1, value), (2, value), (3, value)],
            0.1,
        )
        .unwrap();
    }
    assert_eq!(hold(&mut wizard, &[], 1.2), Ok(WizardStep::ThrottleUp));
    // Attendre sans geste ne fait rien, sur aucune étape.
    assert_eq!(hold(&mut wizard, &[], 5.0), Ok(WizardStep::ThrottleUp));
    // Deux manches : un seul refus, pas un par image.
    let two = [(0, 2000), (1, 2010)];
    assert_eq!(
        hold(&mut wizard, &two, 1.2),
        Err(WizardError::SeveralMovements)
    );
    assert_eq!(hold(&mut wizard, &two, 3.0), Ok(WizardStep::ThrottleUp));
    let up = (0, 2000);
    assert_eq!(hold(&mut wizard, &[up], 0.9), Ok(WizardStep::ThrottleUp));
    assert_eq!(hold(&mut wizard, &[up], 0.2), Ok(WizardStep::YawRight));
    assert_eq!(
        hold(&mut wizard, &[(1, 2010)], 1.2),
        Ok(WizardStep::PitchForward)
    );
    assert_eq!(
        hold(&mut wizard, &[(3, 2030)], 1.2),
        Ok(WizardStep::RollRight)
    );
    assert_eq!(hold(&mut wizard, &[(2, 30)], 1.2), Ok(WizardStep::ArmOn));
    let armed = (6, 2047);
    assert_eq!(hold(&mut wizard, &[armed], 1.2), Ok(WizardStep::AngleOn));
    assert_eq!(hold(&mut wizard, &[armed], 9.0), Ok(WizardStep::AngleOn));
    // Roulis à gauche : l'axe 2 est à l'envers.
    let left = [armed, (2, 2020)];
    assert_eq!(hold(&mut wizard, &left, 1.2), Ok(WizardStep::PauseOn));
    let pause = [armed, (7, 2047)];
    assert_eq!(hold(&mut wizard, &pause, 1.2), Ok(WizardStep::RespawnOn));
    assert_eq!(hold(&mut wizard, &left, 1.2), Ok(WizardStep::Done));
    let cal = wizard.calibration().unwrap();
    assert_eq!(
        cal.aux,
        default_calibration(&radio()).unwrap().aux,
        "Angle gardé"
    );
    assert!(matches!(cal.pause, Some(Switch::Axis { axis: 7, .. })));
}

/// Un interrupteur haut, bougé par erreur puis remis, ne prend pas la place du bon.
#[test]
fn the_last_clear_gesture_chooses_the_arm_switch() {
    let mistake = || {
        let (mut wizard, rest) = until_arm(2047);
        show(&mut wizard, &rest, &[(6, 0)]);
        assert_eq!(wizard.confirm(), Err(WizardError::ArmSwitchAlreadyHigh));
        show(&mut wizard, &rest, &[]);
        (wizard, rest)
    };
    let (mut wizard, rest) = mistake();
    show(&mut wizard, &rest, &[(7, 2047)]);
    assert_eq!(wizard.confirm(), Ok(WizardStep::AngleOn));
    while wizard.confirm().unwrap() != WizardStep::Done {}
    let arm = wizard.calibration().unwrap().arm;
    assert!(
        matches!(
            arm,
            Switch::Axis {
                axis: 7,
                on: 2047,
                ..
            }
        ),
        "{arm:?}"
    );

    // Le bon actionné puis relâché : rien de net n'est tenu, on redemande.
    let (mut wizard, rest) = mistake();
    show(&mut wizard, &rest, &[(7, 2047)]);
    show(&mut wizard, &rest, &[]);
    assert_eq!(wizard.confirm(), Err(WizardError::NoMovement));
    // Les deux à la fois : on redemande aussi.
    show(&mut wizard, &rest, &[(6, 0), (7, 2047)]);
    assert_eq!(wizard.confirm(), Err(WizardError::SeveralMovements));
}

#[test]
fn rolling_left_for_long_skips_a_single_step() {
    let (mut wizard, rest) = until_arm(0);
    let mut time = 0.0;
    let mut hold = |wizard: &mut CalibrationWizard, roll: i32, seconds: f64| {
        show(wizard, &rest, &[(6, 2047), (2, roll)]);
        let end = time + seconds;
        while time < end {
            time += 0.01;
            wizard.advance(time).unwrap();
        }
        wizard.step()
    };
    assert_eq!(hold(&mut wizard, 1030, 1.2), WizardStep::AngleOn);
    assert_eq!(hold(&mut wizard, 2020, 5.0), WizardStep::PauseOn);
    // Relâcher à moitié n'est pas un retour au centre.
    assert_eq!(hold(&mut wizard, 1700, 0.1), WizardStep::PauseOn);
    assert_eq!(hold(&mut wizard, 2020, 5.0), WizardStep::PauseOn);
    assert_eq!(hold(&mut wizard, 1030, 0.1), WizardStep::PauseOn);
    assert_eq!(hold(&mut wizard, 2020, 5.0), WizardStep::RespawnOn);
}

/// Étape d'armement, repos pris avec ces boutons enfoncés et l'axe 6 à `arm`.
fn until_arm_with(arm: i32, buttons: &[u16]) -> (CalibrationWizard, RawState) {
    let mut rest = odd_radio_rest();
    rest.set_axis(6, arm);
    buttons.iter().for_each(|&b| rest.set_button(b, true));
    let mut wizard = wizard_for(&radio());
    until_controls(&mut wizard, &rest);
    for (axis, value) in [(0, 2000), (1, 2010), (3, 2030), (2, 30)] {
        show(&mut wizard, &rest, &[(0, 2000), (axis, value)]);
        wizard.confirm().unwrap();
    }
    show(&mut wizard, &rest, &[]);
    (wizard, rest)
}

/// Position d'un interrupteur : son axe 6, et le seul de ses boutons qui est enfoncé.
fn turn(wizard: &mut CalibrationWizard, rest: &RawState, axis: i32, button: Option<u16>) {
    let mut raw = *rest;
    raw.set_axis(6, axis);
    (0x130..0x133).for_each(|b| raw.set_button(b, Some(b) == button));
    wizard.observe(&raw);
}

/// Beaucoup de radios donnent un bouton par position : l'un se relâche quand l'autre s'enfonce.
#[test]
fn a_switch_with_one_button_per_position_can_arm() {
    let (a, b, c) = (Some(0x130), Some(0x131), Some(0x132));
    for positions in [&[b][..], &[b, c], &[None, c]] {
        let (mut wizard, rest) = until_arm_with(0, &[0x130]);
        for &position in positions {
            turn(&mut wizard, &rest, 0, position);
        }
        assert_eq!(wizard.confirm(), Ok(WizardStep::AngleOn), "{positions:?}");
        // Resté là, ou désarmé, il ne devient pas l'interrupteur du mode Angle.
        assert_eq!(wizard.confirm(), Ok(WizardStep::PauseOn));
        turn(&mut wizard, &rest, 0, a);
        while wizard.confirm().unwrap() != WizardStep::Done {}
        let cal = wizard.calibration().unwrap();
        let button = positions.last().unwrap().unwrap();
        assert_eq!(cal.arm, Switch::Button { button });
        assert_eq!(cal.aux, default_calibration(&radio()).unwrap().aux);
    }
}

/// Un seul interrupteur peut bouger un axe et des boutons : l'axe est retenu, son sens se vérifie.
#[test]
fn a_switch_that_moves_an_axis_and_buttons_can_arm() {
    let (a, b, c) = (Some(0x130), Some(0x131), Some(0x132));
    let high = (2047, c);
    for positions in [
        &[high][..],
        &[(1024, b), high],
        &[(1024, None), high],
        &[(1024, b), high, (0, a), high],
    ] {
        let (mut wizard, rest) = until_arm_with(0, &[0x130]);
        for &(axis, button) in positions {
            turn(&mut wizard, &rest, axis, button);
        }
        assert_eq!(wizard.confirm(), Ok(WizardStep::AngleOn), "{positions:?}");
        while wizard.confirm().unwrap() != WizardStep::Done {}
        let cal = wizard.calibration().unwrap();
        let (axis, off, on) = (6, 0, 2047);
        assert_eq!(cal.arm, Switch::Axis { axis, off, on });
        // Son bouton, resté enfoncé, n'a pas été pris pour un autre interrupteur.
        assert_eq!(cal.aux, default_calibration(&radio()).unwrap().aux);
        assert_eq!((cal.pause, cal.respawn), (None, None));
    }

    // Haut au repos : refusé, puis appris à l'endroit.
    let (mut wizard, rest) = until_arm_with(2047, &[0x132]);
    turn(&mut wizard, &rest, 0, a);
    assert_eq!(wizard.confirm(), Err(WizardError::ArmSwitchAlreadyHigh));
    turn(&mut wizard, &rest, 2047, c);
    assert_eq!(wizard.confirm(), Ok(WizardStep::AngleOn));

    // Deux commandes actionnées l'une après l'autre restent ambiguës.
    let (mut wizard, rest) = until_arm_with(0, &[]);
    turn(&mut wizard, &rest, 2047, None);
    turn(&mut wizard, &rest, 2047, b);
    assert_eq!(wizard.confirm(), Err(WizardError::SeveralMovements));
}

/// Roulis tenu un peu de côté au tout début : le vrai centre est repris, et le dit.
#[test]
fn a_rest_taken_off_center_is_taken_again() {
    let sides = [20, 2020].map(|v| [(0, v), (1, v), (2, v), (3, v)]);
    let start = |wizard: &mut CalibrationWizard, rest: &RawState| {
        show(wizard, rest, &[(2, 1250)]);
        wizard.confirm().unwrap();
        for side in &sides {
            show(wizard, rest, side);
        }
        show(wizard, rest, &[]);
    };
    let rest = odd_radio_rest();
    let mut wizard = wizard_for(&radio());
    start(&mut wizard, &rest);
    let e = wizard.confirm().unwrap_err();
    assert!(e.to_string().contains("relâchez"), "{e}");
    assert_eq!(wizard.confirm(), Ok(WizardStep::ThrottleUp));

    // Seul avec sa radio : prévenu, puis l'étalonnage continue, et roulis à gauche passe.
    let mut wizard = wizard_for(&radio());
    start(&mut wizard, &rest);
    let mut time = 0.0;
    let mut hold = |wizard: &mut CalibrationWizard, axes: &[(u16, i32)]| {
        show(wizard, &rest, axes);
        let mut told = 0;
        for _ in 0..250 {
            time += 0.01;
            told += i32::from(wizard.advance(time).is_err());
        }
        (told, wizard.step())
    };
    assert_eq!(hold(&mut wizard, &[]), (1, WizardStep::ThrottleUp));
    for (gesture, next) in [
        ((0, 2000), WizardStep::YawRight),
        ((1, 2010), WizardStep::PitchForward),
        ((3, 2030), WizardStep::RollRight),
        ((2, 30), WizardStep::ArmOn),
        ((6, 2047), WizardStep::AngleOn),
    ] {
        assert_eq!(hold(&mut wizard, &[gesture]), (0, next));
    }
    hold(&mut wizard, &[]);
    assert_eq!(hold(&mut wizard, &[(2, 2020)]), (0, WizardStep::PauseOn));

    // Trop loin pour être repris seul : ne pas rester muet.
    let mut wizard = wizard_for(&radio());
    show(&mut wizard, &rest, &[(2, 1600)]);
    wizard.confirm().unwrap();
    for side in &sides {
        show(&mut wizard, &rest, side);
    }
    assert_eq!(hold(&mut wizard, &[]), (1, WizardStep::Extremes));
    assert!(wizard.confirm().is_err());
    assert_eq!(wizard.confirm(), Ok(WizardStep::ThrottleUp));
}
