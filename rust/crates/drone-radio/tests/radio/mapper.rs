use crate::support::{LX, LY, RX, RY, SQUARE, TRIANGLE, dualsense, dualsense_rest, radio};
use drone_radio::{
    ArmBlock, Mapper, Owner, OwnerRefusal, RawState, ResumeBlock, ResumeCountdown, Switch,
    default_calibration,
};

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

/// Manette tenue : axe poussé vers l'avant ou la droite, et voie qui doit monter (AETR).
#[test]
fn each_stick_mode_sends_every_stick_to_its_own_channel() {
    for (mode, [left_x, left_y, right_x, right_y]) in [
        (1, [3, 1, 0, 2]),
        (2, [3, 2, 0, 1]),
        (3, [0, 1, 3, 2]),
        (4, [0, 2, 3, 1]),
    ] {
        let mut cal = default_calibration(&dualsense()).unwrap();
        assert!(cal.set_stick_mode(mode));
        cal.validate().unwrap();
        assert_eq!(cal.stick_mode(), Some(mode));
        for (axis, pushed, channel) in [
            (LX, 255, left_x),
            (LY, 0, left_y),
            (RX, 255, right_x),
            (RY, 0, right_y),
        ] {
            let mut mapper = Mapper::new(cal.clone());
            let mut raw = dualsense_rest();
            mapper.channels(&raw);
            mapper.set_owner(Owner::Drone).unwrap();
            raw.set_axis(axis, pushed);
            let mut expected = [1500, 1500, 1000, 1500];
            expected[channel] = 2000;
            let sent = mapper.channels(&raw);
            assert_eq!(sent[..4], expected, "mode {mode}, axe {axis}");
        }
    }
}

/// Gaz inversés par erreur : manche en bas, le drone reçoit pleins gaz. L'interrupteur d'une radio
/// n'est pas retenu ici : Betaflight refuse d'armer, `reversed_throttle_never_arms` le montre.
#[test]
fn reversed_throttle_sends_full_throttle_at_rest() {
    let mut cal = default_calibration(&radio()).unwrap();
    cal.throttle.inverted = !cal.throttle.inverted;
    let mut mapper = Mapper::new(cal);
    let (_, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    let channels = mapper.channels(&raw);
    assert_eq!((channels[2], channels[4]), (2000, 2000));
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

/// Valider « Reprendre » se fait au roulis : sans ce contrôle, le drone repartirait penché.
#[test]
fn resuming_waits_for_centered_sticks_during_the_whole_countdown() {
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    raw.set_axis(LY, 77);
    mapper.channels(&raw);
    assert_eq!(mapper.resume_block(), None, "rien en pause");
    mapper.set_owner(Owner::Menu).unwrap();
    let mut block = |changes: &[(u16, i32)]| {
        let mut raw = raw;
        for &(axis, value) in changes {
            raw.set_axis(axis, value);
        }
        mapper.channels(&raw);
        mapper.resume_block()
    };
    assert_eq!(block(&[(LY, 128)]), Some(ResumeBlock::Throttle));
    for stick in [RX, RY, LX] {
        for value in [100, 160] {
            assert_eq!(block(&[(stick, value)]), Some(ResumeBlock::Sticks));
        }
        // Un ressort usé ne revient pas exactement au centre.
        assert_eq!(block(&[(stick, 119)]), None);
    }
    mapper.device_lost();
    assert_eq!(mapper.resume_block(), Some(ResumeBlock::NoDevice));

    let mut countdown = ResumeCountdown::default();
    assert_eq!(countdown.update(10.0, None), 3.0);
    assert_eq!(countdown.update(12.0, None), 1.0);
    assert_eq!(countdown.update(12.5, Some(ResumeBlock::Sticks)), 3.0);
    assert_eq!(countdown.update(12.6, None), 3.0);
    assert_eq!(countdown.update(15.7, None), 0.0);
}

#[test]
fn a_dead_zone_hides_small_errors_and_keeps_both_ends() {
    let mut cal = default_calibration(&dualsense()).unwrap();
    cal.deadzone_percent = 10;
    let mut mapper = Mapper::new(cal);
    let mut raw = dualsense_rest();
    for (value, expected) in [
        (0, 1000),
        (118, 1500),
        (128, 1500),
        (139, 1500),
        (255, 2000),
    ] {
        raw.set_axis(RX, value);
        mapper.channels(&raw);
        assert_eq!(mapper.pilot().unwrap()[0], expected, "valeur {value}");
    }
    // Pas de saut à la sortie de la zone morte.
    raw.set_axis(RX, 142);
    mapper.channels(&raw);
    assert!((1501..1510).contains(&mapper.pilot().unwrap()[0]));
}

/// La position réelle sert aux menus ; le drone, lui, ne doit rien en voir.
#[test]
fn pause_and_respawn_switches_command_the_game_and_never_the_drone() {
    let mut cal = default_calibration(&radio()).unwrap();
    let on = |axis| Switch::Axis {
        axis,
        off: 0,
        on: 2047,
    };
    (cal.pause, cal.respawn) = (Some(on(6)), Some(Switch::Button { button: 0x131 }));
    cal.validate().unwrap();
    let (_, mut raw) = tx();
    raw.set_axis(6, 2047);
    let mut mapper = Mapper::new(cal);
    let quiet = mapper.channels(&raw);
    mapper.count_presses(&raw, 0.0);
    mapper.count_presses(&raw, 1.0);
    assert_eq!(mapper.presses(), [0, 0], "déjà haut au départ");
    raw.set_axis(6, 0);
    mapper.count_presses(&raw, 2.0);
    raw.set_axis(6, 2047);
    raw.set_button(0x131, true);
    for i in 0..3 {
        assert_eq!(mapper.channels(&raw), quiet);
        mapper.count_presses(&raw, 3.0 + f64::from(i));
    }
    assert_eq!(mapper.presses(), [1, 1]);
    // Un rebranchement, interrupteur haut, n'est pas un appui.
    raw.set_axis(6, 0);
    mapper.count_presses(&raw, 7.0);
    raw.set_axis(6, 2047);
    mapper.device_lost();
    mapper.count_presses(&raw, 8.0);
    mapper.count_presses(&raw, 9.0);
    assert_eq!(mapper.presses(), [1, 1]);

    raw.set_axis(0, 2047);
    assert_eq!(mapper.channels(&raw), NEUTRAL);
    assert_eq!(mapper.pilot().unwrap()[0], 2000);
}

/// Un contact qui rebondit ou un curseur qui tremble au seuil ferait perdre un tour.
#[test]
fn a_bouncing_switch_or_a_trembling_slider_counts_once() {
    let mut cal = default_calibration(&radio()).unwrap();
    let slider = Switch::Axis {
        axis: 6,
        off: 0,
        on: 2000,
    };
    (cal.pause, cal.respawn) = (Some(slider), Some(Switch::Button { button: 0x131 }));
    let (_, raw) = tx();
    let count = |button: &[(f64, bool)], axis: &[(f64, i32)]| {
        let (mut mapper, mut raw) = (Mapper::new(cal.clone()), raw);
        mapper.count_presses(&raw, 0.0);
        for &(t, on) in button {
            raw.set_button(0x131, on);
            mapper.count_presses(&raw, t);
        }
        for &(t, value) in axis {
            raw.set_axis(6, value);
            mapper.count_presses(&raw, t);
        }
        mapper.presses()
    };
    let bounces = [
        (1.000, true),
        (1.002, false),
        (1.004, true),
        // Tenu longtemps, puis relâché.
        (2.000, false),
        (2.003, true),
        (2.005, false),
        (2.012, true),
        (2.014, false),
    ];
    assert_eq!(count(&bounces, &[])[1], 1, "rebonds");
    let quick = [(1.0, true), (1.03, false), (1.1, true), (1.13, false)];
    assert_eq!(count(&quick, &[])[1], 2, "deux appuis rapides");
    // Autour des trois quarts de la course, une seconde entre deux passages.
    let tremble: Vec<_> = (1..20)
        .map(|i| (f64::from(i), 1500 + 40 * (i % 2 * 2 - 1)))
        .collect();
    assert_eq!(count(&[], &tremble)[0], 1, "curseur qui tremble");
    // Trois positions : le milieu relâche.
    let middle = [(1.0, 2000), (2.0, 1000), (3.0, 2000)];
    assert_eq!(count(&[], &middle)[0], 2, "retour au milieu");
}

/// Rebranchée pendant la pause, la radio peut avoir n'importe quelle position.
#[test]
fn after_unplugging_a_paused_flight_the_sticks_must_be_read_again_centered_and_low() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    raw.set_axis(2, 1200);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Menu).unwrap();
    mapper.device_lost();
    assert_eq!(mapper.resume_block(), Some(ResumeBlock::NoDevice));
    let mut block = |throttle, roll| {
        raw.set_axis(2, throttle);
        raw.set_axis(0, roll);
        mapper.channels(&raw);
        mapper.resume_block()
    };
    // Resté haut, l'interrupteur ferait refuser la reprise : le dire tout de suite.
    assert_eq!(block(0, 1024), Some(ResumeBlock::ArmSwitch));
    raw.set_axis(4, 0);
    let mut block = |throttle, roll| {
        raw.set_axis(2, throttle);
        raw.set_axis(0, roll);
        mapper.channels(&raw);
        mapper.resume_block()
    };
    // Les gaz d'avant ne valent plus : le drone est désarmé.
    assert_eq!(block(1200, 1024), Some(ResumeBlock::Throttle));
    assert_eq!(block(0, 2047), Some(ResumeBlock::Sticks));
    assert_eq!(block(0, 1024), None);
    assert!(mapper.resume_disarms());
    // Rendus au drone, les manches repartent d'un état propre.
    raw.set_axis(4, 0);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    mapper.set_owner(Owner::Menu).unwrap();
    assert_eq!(
        (mapper.resume_block(), mapper.resume_disarms()),
        (None, false)
    );
}

/// Réapparition, interrupteur resté levé, puis pause : la reprise serait refusée. Le dire tout de suite.
#[test]
fn a_switch_left_up_after_a_respawn_blocks_the_resume() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    mapper.channels(&raw);
    mapper.force_disarm(true);
    mapper.force_disarm(false);
    assert_eq!(mapper.channels(&raw)[4], 1000, "reposé au départ, désarmé");
    assert_eq!(mapper.resume_block(), None, "pas en pause");
    mapper.set_owner(Owner::Menu).unwrap();
    assert_eq!(mapper.resume_block(), Some(ResumeBlock::ArmSwitch));
    assert_eq!(
        mapper.set_owner(Owner::Drone),
        Err(OwnerRefusal::ArmSwitchNotLow)
    );
    raw.set_axis(4, 0);
    mapper.channels(&raw);
    assert_eq!(mapper.resume_block(), None);
    mapper.set_owner(Owner::Drone).unwrap();
}

/// Baisser l'interrupteur pendant la pause coupera les moteurs à la reprise : le dire avant.
#[test]
fn lowering_the_arm_switch_while_paused_is_announced() {
    let (mut mapper, mut raw) = tx();
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    raw.set_axis(4, 2047);
    mapper.channels(&raw);
    assert!(!mapper.resume_disarms(), "en vol");
    mapper.set_owner(Owner::Menu).unwrap();
    for (switch, cuts) in [(2047, false), (0, true), (2047, false)] {
        raw.set_axis(4, switch);
        mapper.channels(&raw);
        assert_eq!(mapper.resume_disarms(), cuts, "interrupteur à {switch}");
    }
    raw.set_axis(4, 0);
    mapper.channels(&raw);
    mapper.set_owner(Owner::Drone).unwrap();
    assert_eq!(mapper.channels(&raw)[4], 1000, "l'annonce disait vrai");

    // Le bouton d'une manette sert au menu : il ne désarme pas.
    let (mut mapper, mut raw) = pad();
    press(&mut mapper, &mut raw);
    mapper.set_owner(Owner::Menu).unwrap();
    press(&mut mapper, &mut raw);
    assert!(!mapper.resume_disarms());
}
