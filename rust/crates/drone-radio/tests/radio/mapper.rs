use crate::support::{LX, LY, RX, RY, SQUARE, TRIANGLE, dualsense, dualsense_rest, radio};
use drone_radio::{ArmBlock, Mapper, Owner, OwnerRefusal, RawState, default_calibration};

const NEUTRAL: [u16; 16] = {
    let mut channels = [1000; 16];
    channels[0] = 1500;
    channels[1] = 1500;
    channels[3] = 1500;
    channels
};

/// Mapper de manette, déjà confié au drone, manches au repos et gaz en bas.
fn pad() -> (Mapper, RawState) {
    let mut mapper = Mapper::new(default_calibration(&dualsense()).unwrap());
    let mut raw = dualsense_rest();
    raw.set_axis(LY, 255);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    (mapper, raw)
}

/// Radio : axes 0 à 3 en AETR, interrupteur d'armement sur l'axe 4.
fn tx() -> (Mapper, RawState) {
    let mut raw = RawState::default();
    for axis in [0, 1, 3] {
        raw.set_axis(axis, 1024);
    }
    (Mapper::new(default_calibration(&radio()).unwrap()), raw)
}

fn press(mapper: &mut Mapper, raw: &mut RawState) -> [u16; 16] {
    raw.set_button(TRIANGLE, true);
    mapper.channels(raw);
    raw.set_button(TRIANGLE, false);
    mapper.channels(raw)
}

#[test]
fn dualsense_sticks_give_mode_2_aetr() {
    let (mut mapper, mut raw) = pad();
    assert_eq!(mapper.channels(&raw), NEUTRAL);
    // Droite, avant, gaz à fond, droite : tout en valeur haute. Y va vers le bas.
    raw.set_axis(RX, 255);
    raw.set_axis(RY, 0);
    raw.set_axis(LY, 0);
    raw.set_axis(LX, 255);
    assert_eq!(mapper.channels(&raw)[..4], [2000; 4]);
    raw.set_axis(RX, 0);
    raw.set_axis(RY, 255);
    raw.set_axis(LY, 128);
    raw.set_axis(LX, 64);
    assert_eq!(mapper.channels(&raw)[..4], [1000, 1000, 1000, 1250]);
}

/// Le ressort ramène le manche au milieu : relâché, il ne doit pas pousser le drone vers le haut.
#[test]
fn a_released_gamepad_stick_means_no_throttle() {
    let (mut mapper, mut raw) = pad();
    // Un manche usé ne revient pas exactement au centre.
    for (value, expected) in [(255, 1000), (128, 1000), (119, 1000), (64, 1457), (0, 2000)] {
        raw.set_axis(LY, value);
        assert_eq!(mapper.channels(&raw)[2], expected, "valeur {value}");
    }
    raw.set_axis(LY, 119);
    assert_eq!(
        press(&mut mapper, &mut raw)[4],
        2000,
        "armement, manche relâché"
    );
}

#[test]
fn square_switches_between_acro_and_angle() {
    let (mut mapper, mut raw) = pad();
    let mut square = |down| {
        raw.set_button(SQUARE, down);
        mapper.channels(&raw)[5]
    };
    assert_eq!(
        [square(false), square(true), square(false)],
        [1000, 2000, 2000]
    );
    assert_eq!([square(true), square(false)], [1000, 1000]);
}

/// Radio jamais étalonnée : la voie 6 choisit le mode, comme sur la plupart des radios.
#[test]
fn an_uncalibrated_radio_has_a_mode_switch() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    assert_eq!(mapper.channels(&raw)[5], 1000);
    raw.set_axis(5, 2047);
    assert_eq!(mapper.channels(&raw)[5], 2000);
}

#[test]
fn off_center_stick_still_reaches_both_ends_and_clamps() {
    let mut cal = default_calibration(&dualsense()).unwrap();
    (cal.roll.min, cal.roll.center, cal.roll.max) = (20, 100, 240);
    let mut mapper = Mapper::new(cal);
    let mut raw = dualsense_rest();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    for (value, expected) in [
        (0, 1000),
        (20, 1000),
        (60, 1250),
        (100, 1500),
        (170, 1750),
        (240, 2000),
        (i32::MAX, 2000),
    ] {
        raw.set_axis(RX, value);
        assert_eq!(mapper.channels(&raw)[0], expected, "valeur {value}");
    }
}

#[test]
fn menu_sends_neutral_channels() {
    let (mut mapper, mut raw) = tx();
    raw.set_axis(0, 2047);
    raw.set_axis(2, 2047);
    raw.set_axis(4, 2047);
    assert_eq!(mapper.channels(&raw), NEUTRAL);
}

#[test]
fn drone_is_refused_until_arm_switch_is_seen_low() {
    let (mut mapper, mut raw) = tx();
    assert_eq!(mapper.set_owner(Owner::Drone), Err(OwnerRefusal::NoDevice));
    raw.set_axis(4, 2047);
    mapper.channels(&raw);
    assert_eq!(
        mapper.set_owner(Owner::Drone),
        Err(OwnerRefusal::ArmSwitchNotLow)
    );
    assert_eq!(mapper.owner(), Owner::Menu);
    raw.set_axis(4, 0);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    assert_eq!(mapper.channels(&raw)[4], 2000);
}

#[test]
fn toggle_button_arms_only_with_low_throttle_and_always_disarms() {
    let (mut mapper, mut raw) = pad();
    raw.set_axis(LY, 64);
    assert_eq!(press(&mut mapper, &mut raw)[4], 1000);
    assert_eq!(mapper.arm_block(), Some(ArmBlock::ThrottleNotLow));
    raw.set_axis(LY, 255);
    assert_eq!(
        mapper.channels(&raw)[4],
        1000,
        "baisser les gaz n'arme pas seul"
    );
    assert_eq!(press(&mut mapper, &mut raw)[4], 2000);
    assert_eq!(mapper.arm_block(), None);
    raw.set_axis(LY, 0);
    assert_eq!(press(&mut mapper, &mut raw)[4], 1000);
}

#[test]
fn toggle_button_is_ignored_in_menu() {
    let (mut mapper, mut raw) = pad();
    mapper.set_owner(Owner::Menu).unwrap();
    press(&mut mapper, &mut raw);
    mapper.set_owner(Owner::Drone).unwrap();
    assert_eq!(mapper.channels(&raw)[4], 1000);
}

#[test]
fn armed_pause_holds_channels_until_throttle_is_realigned() {
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    raw.set_axis(LY, 77);
    raw.set_axis(RX, 200);
    let flying = mapper.channels(&raw);
    mapper.set_owner(Owner::Menu).unwrap();
    let released = dualsense_rest();
    assert_eq!(mapper.channels(&released), flying);
    assert_eq!(
        mapper.set_owner(Owner::Drone),
        Err(OwnerRefusal::ThrottleNotAligned {
            held_us: flying[2],
            current_us: 1000
        })
    );
    raw.set_axis(LY, 80);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    let resumed = mapper.channels(&raw);
    assert_eq!(resumed[4], 2000);
    assert_ne!(resumed[2], flying[2], "les manches sont de nouveau suivis");
}

/// Réapparaître pendant une pause : désarmé, et les manches reviennent sans rien réaligner.
#[test]
fn respawning_in_an_armed_pause_gives_the_sticks_back_disarmed() {
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    raw.set_axis(LY, 40);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Menu).unwrap();
    mapper.force_disarm(true);
    mapper.force_disarm(false);
    let released = dualsense_rest();
    mapper.channels(&released);
    assert_eq!(mapper.held_throttle(), None);
    mapper.set_owner(Owner::Drone).unwrap();
    assert_eq!(mapper.channels(&released)[4], 1000);
}

/// Un bouton tenu pendant que les manches changent de main n'est pas un appui.
#[test]
fn a_button_held_across_the_menu_never_arms() {
    let (mut mapper, mut raw) = pad();
    for button in [TRIANGLE, SQUARE] {
        mapper.set_owner(Owner::Menu).unwrap();
        raw.set_button(button, true);
        mapper.channels(&raw);
        mapper.set_owner(Owner::Drone).unwrap();
        for down in [true, false] {
            raw.set_button(button, down);
            assert_eq!(mapper.channels(&raw)[4..6], [1000, 1000]);
        }
    }
}

#[test]
fn the_pilot_can_see_where_to_put_the_throttle_back() {
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    raw.set_axis(LY, 77);
    let flying = mapper.channels(&raw)[2];
    assert_eq!(mapper.held_throttle(), None);
    mapper.set_owner(Owner::Menu).unwrap();
    raw.set_axis(LY, 0);
    mapper.channels(&raw);
    assert_eq!(mapper.held_throttle(), Some(flying));
    assert_eq!(mapper.throttle(), Some(2000));
}

#[test]
fn forced_disarm_changes_only_the_arm_channel() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(0, 1500);
    raw.set_axis(2, 1800);
    raw.set_axis(4, 2047);
    let armed = mapper.channels(&raw);
    mapper.force_disarm(true);
    let mut expected = armed;
    expected[4] = 1000;
    assert_eq!(mapper.channels(&raw), expected);
    // Relâché avec l'interrupteur encore en haut : il doit repasser en bas.
    mapper.force_disarm(false);
    assert_eq!(mapper.channels(&raw), expected);
    assert_eq!(mapper.arm_block(), Some(ArmBlock::SwitchMustGoLow));
    raw.set_axis(4, 0);
    mapper.channels(&raw);
    raw.set_axis(4, 2047);
    assert_eq!(mapper.channels(&raw), armed);
}

#[test]
fn forced_disarm_resets_the_toggle_button() {
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    mapper.force_disarm(true);
    assert_eq!(press(&mut mapper, &mut raw)[4], 1000);
    mapper.force_disarm(false);
    assert_eq!(mapper.channels(&raw)[4], 1000);
    assert_eq!(press(&mut mapper, &mut raw)[4], 2000);
}

#[test]
fn reconnection_never_rearms_by_itself() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    assert_eq!(mapper.channels(&raw)[4], 2000);
    mapper.device_lost();
    assert_eq!(mapper.channels(&raw)[4], 1000);
}
