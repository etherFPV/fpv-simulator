use drone_radio::{
    DeviceId, DeviceInfo, Owner, OwnerRefusal, RadioStatus, RadioThread, ResumeBlock,
    default_calibration, list_devices,
};
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, EventType, InputEvent, InputId, KeyCode,
    UinputAbsSetup,
};
use std::time::{Duration, Instant};

/// Les appareils virtuels sont vus de toute la machine : un nom par programme, sinon deux
/// copies de travail se prennent leur radio.
fn unique(name: &str) -> String {
    format!("drone-radio {name} {}", std::process::id())
}

fn wait_for(radio: &RadioThread, what: &str, ok: impl Fn(&RadioStatus) -> bool) -> RadioStatus {
    let start = Instant::now();
    loop {
        let status = radio.status();
        if ok(&status) {
            return status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{what} : {status:?}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn missing_device_gives_no_channels_and_stops_fast() {
    let mut cal = default_calibration(&crate::support::radio()).unwrap();
    cal.device = DeviceId {
        name: "appareil absent".into(),
        vendor: 0xfffe,
        product: 0xfffe,
    };
    let radio = RadioThread::spawn(cal).unwrap();
    radio.request_owner(Owner::Drone);
    let status = wait_for(&radio, "demande traitée", |s| !s.owner_pending);
    assert!(!status.connected);
    assert_eq!(status.channels, None);
    assert_eq!(status.owner_refusal, Some(OwnerRefusal::NoDevice));
    let start = Instant::now();
    radio.stop();
    assert!(start.elapsed() < Duration::from_millis(200));
}

/// Boutons d'une radio EdgeTX, qui s'annonce comme une manette. Identifiants inconnus :
/// elle se reconnaît à l'absence de croix.
fn virtual_radio(name: &str) -> VirtualDevice {
    let codes = (0x130..0x140).chain(0x2c0..0x2c8);
    let keys: AttributeSet<KeyCode> = codes.map(KeyCode::new).collect();
    let mut builder = VirtualDevice::builder()
        .unwrap()
        .name(name)
        .input_id(InputId::new(evdev::BusType::BUS_VIRTUAL, 0xfffd, 0xfffd, 1))
        .with_keys(&keys)
        .unwrap();
    // `fuzz` de 50 : les petits mouvements seraient avalés s'il n'était pas remis à 0.
    for code in 0..5 {
        let info = AbsInfo::new(
            if code == 2 || code == 4 { 0 } else { 1024 },
            0,
            2047,
            50,
            0,
            0,
        );
        builder = builder
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode(code), info))
            .unwrap();
    }
    builder.build().unwrap()
}

fn emit(device: &mut VirtualDevice, axis: u16, value: i32) {
    device
        .emit(&[InputEvent::new(EventType::ABSOLUTE.0, axis, value)])
        .unwrap();
}

/// udev accorde l'accès un peu après la création.
fn find(name: &str) -> DeviceInfo {
    let start = Instant::now();
    loop {
        let devices = list_devices().unwrap();
        match devices.into_iter().find(|d| d.id.name == name) {
            Some(info) if info.problem.is_none() => return info,
            other => assert!(start.elapsed() < Duration::from_secs(4), "{other:?}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Mêmes axes et boutons qu'une DualSense, manches au centre.
fn virtual_pad(name: &str) -> VirtualDevice {
    let keys: AttributeSet<KeyCode> = (0x130..=0x13e).map(KeyCode::new).collect();
    let mut builder = VirtualDevice::builder()
        .unwrap()
        .name(name)
        .input_id(InputId::new(evdev::BusType::BUS_VIRTUAL, 0xfffd, 0xfffc, 1))
        .with_keys(&keys)
        .unwrap();
    for code in [0, 1, 2, 3, 4, 5, 16, 17] {
        let (rest, min, max) = match code {
            2 | 5 => (0, 0, 255),
            16 | 17 => (0, -1, 1),
            _ => (128, 0, 255),
        };
        let info = AbsInfo::new(rest, min, max, 0, 0, 0);
        builder = builder
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode(code), info))
            .unwrap();
    }
    builder.build().unwrap()
}

fn button(device: &mut VirtualDevice, code: u16, down: bool) {
    device
        .emit(&[InputEvent::new(EventType::KEY.0, code, down.into())])
        .unwrap();
}

/// Pause en vol, gaz relâchés : rien ne part tant que les gaz ne sont pas revenus.
fn pause_and_resume(radio: &RadioThread, mut throttle: impl FnMut(bool)) {
    let armed = |s: &RadioStatus| s.channels.is_some_and(|c| c[4] == 2000 && c[2] > 1300);
    let flying = wait_for(radio, "vol", armed).channels.unwrap()[2];
    radio.request_owner(Owner::Menu);
    wait_for(radio, "pause", |s| {
        !s.owner_pending && s.owner == Owner::Menu
    });
    throttle(false);
    let held = wait_for(radio, "gaz relâchés", |s| s.throttle_us == 1000);
    assert_eq!(held.held_throttle_us, flying);
    radio.request_owner(Owner::Drone);
    let refused = wait_for(radio, "refus", |s| !s.owner_pending);
    assert_eq!(refused.owner, Owner::Menu);
    assert!(armed(&refused), "les voies d'avant la pause sont tenues");
    throttle(true);
    let ready = wait_for(radio, "gaz remis", |s| s.throttle_us == flying);
    assert_eq!(
        (refused.resume_block, ready.resume_block),
        (Some(ResumeBlock::Throttle), None)
    );
    assert_eq!(ready.pilot.unwrap()[2], flying);
    radio.request_owner(Owner::Drone);
    let back = wait_for(radio, "reprise", |s| !s.owner_pending);
    assert_eq!((back.owner, back.held_throttle_us), (Owner::Drone, 0));
    assert!(armed(&back));

    // Réapparaître depuis une pause : désarmé, sans réaligner les gaz.
    radio.request_owner(Owner::Menu);
    wait_for(radio, "seconde pause", |s| s.owner == Owner::Menu);
    throttle(false);
    radio.force_disarm(true);
    radio.force_disarm(false);
    wait_for(radio, "désarmé", |s| s.held_throttle_us == 0);
}

/// Une manette sert aussi aux menus : elle reste lisible par le jeu.
#[test]
#[ignore = "demande /dev/uinput"]
fn a_virtual_gamepad_is_shared_and_resumes_only_when_aligned() {
    let name = unique("manette");
    let mut device = virtual_pad(&name);
    let info = find(&name);
    let radio = RadioThread::spawn(default_calibration(&info).unwrap()).unwrap();
    let status = wait_for(&radio, "connexion", |s| s.connected);
    assert!(!status.grabbed, "une manette n'est pas réservée");
    radio.request_owner(Owner::Drone);
    wait_for(&radio, "drone", |s| s.owner == Owner::Drone);
    button(&mut device, 0x133, true);
    button(&mut device, 0x133, false);
    emit(&mut device, 1, 60);
    pause_and_resume(&radio, |on| emit(&mut device, 1, if on { 60 } else { 128 }));
    radio.request_owner(Owner::Drone);
    let back = wait_for(&radio, "manches rendus", |s| s.owner == Owner::Drone);
    assert_eq!(back.channels.unwrap()[4], 1000);
}

#[test]
#[ignore = "demande /dev/uinput"]
fn a_virtual_radio_resumes_only_when_aligned() {
    let name = unique("pause");
    let mut device = virtual_radio(&name);
    let info = find(&name);
    let radio = RadioThread::spawn(default_calibration(&info).unwrap()).unwrap();
    wait_for(&radio, "connexion", |s| s.connected);
    radio.request_owner(Owner::Drone);
    wait_for(&radio, "drone", |s| s.owner == Owner::Drone);
    emit(&mut device, 4, 2047);
    emit(&mut device, 2, 900);
    pause_and_resume(&radio, |on| emit(&mut device, 2, if on { 900 } else { 0 }));
    radio.request_owner(Owner::Drone);
    let refused = wait_for(&radio, "interrupteur levé", |s| !s.owner_pending);
    assert_eq!(refused.owner_refusal, Some(OwnerRefusal::ArmSwitchNotLow));
    emit(&mut device, 4, 0);
    wait_for(&radio, "interrupteur baissé", |s| s.raw.axis(4) == 0);
    radio.request_owner(Owner::Drone);
    let back = wait_for(&radio, "manches rendus", |s| s.owner == Owner::Drone);
    assert_eq!(back.channels.unwrap()[4], 1000);
}

/// Crée un manche virtuel : demande l'accès à `/dev/uinput` et à l'appareil créé.
#[test]
#[ignore = "demande /dev/uinput"]
fn virtual_device_is_read_unplugged_and_found_again() {
    let name = unique("radio");
    let mut device = virtual_radio(&name);
    let info = find(&name);
    let radio = RadioThread::spawn(default_calibration(&info).unwrap()).unwrap();
    let status = wait_for(&radio, "connexion", |s| s.connected);
    assert!(status.grabbed && status.fuzz_cleared, "{status:?}");

    radio.request_owner(Owner::Drone);
    wait_for(&radio, "drone", |s| s.owner == Owner::Drone);
    emit(&mut device, 0, 2047);
    wait_for(&radio, "roulis", |s| {
        s.channels.is_some_and(|c| c[0] == 2000)
    });
    emit(&mut device, 0, 2040);
    wait_for(&radio, "petit mouvement", |s| s.raw.axis(0) == 2040);
    emit(&mut device, 4, 2047);
    wait_for(&radio, "armement", |s| {
        s.channels.is_some_and(|c| c[4] == 2000)
    });
    radio.force_disarm(true);
    assert_eq!(radio.status().channels.unwrap()[4], 1000, "effet immédiat");
    radio.force_disarm(false);
    assert_eq!(
        radio.status().channels.unwrap()[4],
        1000,
        "impulsion courte"
    );

    drop(device);
    let lost = wait_for(&radio, "débranchement", |s| !s.connected);
    assert_eq!(lost.channels, None);

    let mut device = virtual_radio(&name);
    wait_for(&radio, "reconnexion", |s| s.connected);
    emit(&mut device, 4, 2047);
    wait_for(&radio, "réarmement", |s| {
        s.channels.is_some_and(|c| c[4] == 2000)
    });
    radio.stop();
}
