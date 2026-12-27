use drone_radio::{
    DeviceId, Owner, OwnerRefusal, RadioStatus, RadioThread, default_calibration, list_devices,
};
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, EventType, InputEvent, InputId, KeyCode,
    UinputAbsSetup,
};
use std::time::{Duration, Instant};

const NAME: &str = "drone-radio essai virtuel";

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

fn virtual_radio() -> VirtualDevice {
    let mut keys = AttributeSet::<KeyCode>::new();
    keys.insert(KeyCode::BTN_TRIGGER);
    let mut builder = VirtualDevice::builder()
        .unwrap()
        .name(NAME)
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

/// Crée un manche virtuel : demande l'accès à `/dev/uinput` et à l'appareil créé.
#[test]
#[ignore = "demande /dev/uinput"]
fn virtual_device_is_read_unplugged_and_found_again() {
    let mut device = virtual_radio();
    let start = Instant::now();
    let info = loop {
        // udev accorde l'accès un peu après la création.
        let found = list_devices()
            .unwrap()
            .into_iter()
            .find(|d| d.id.name == NAME);
        match found {
            Some(info) if info.problem.is_none() => break info,
            other => assert!(start.elapsed() < Duration::from_secs(4), "{other:?}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    };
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

    let mut device = virtual_radio();
    wait_for(&radio, "reconnexion", |s| s.connected);
    emit(&mut device, 4, 2047);
    wait_for(&radio, "réarmement", |s| {
        s.channels.is_some_and(|c| c[4] == 2000)
    });
    radio.stop();
}
