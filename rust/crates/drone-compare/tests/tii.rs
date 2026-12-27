//! Lecture des CSV du jeu TII Racing et séparation des vols.
use drone_compare::flight::{Raw, is_control};
use glam::{DVec3, dvec3};
use std::fmt::Write as _;
use std::path::Path;

/// 200 lignes toutes les 4 ms, `row` donnant les cellules après le temps en microsecondes.
fn write(folder: &Path, kind: &str, header: &str, row: impl Fn(usize) -> String) {
    let mut text = format!("{header}\n");
    for k in 0..200 {
        let _ = writeln!(
            text,
            "{},{}",
            1_700_000_000_000_000_u64 + 4_000 * k as u64,
            row(k)
        );
    }
    std::fs::write(folder.join(format!("{kind}_flight-01a-essai.csv")), text).unwrap();
}

#[test]
fn a_small_recording_is_read_with_its_units_and_axes() {
    let folder = std::env::temp_dir().join(format!("drone-compare-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // Quart de tour à gauche : l'avant du drone regarde +y. Matrice rangée par colonnes.
    let rot: Vec<String> = (0..9).map(|i| format!("drone_rot[{i}]")).collect();
    let header = format!("timestamp,extra,drone_x,drone_y,drone_z,{}", rot.join(","));
    write(&folder, "mocap", &header, |k| {
        format!("99,{k},2,3,0,1,0,-1,0,0,0,0,1")
    });
    write(
        &folder,
        "imu",
        "timestamp,accel_x,gyro_x,gyro_y,gyro_z",
        |_| "9,0.1,0.2,0.3".into(),
    );
    // Colonnes dans le désordre : seul leur nom compte.
    let motors = "timestamp,thrust[3],thrust[2],thrust[1],thrust[0]";
    write(&folder, "motors_thrust", motors, |_| {
        "0.4,0.3,0.2,0.1".into()
    });
    write(&folder, "battery", "timestamp,vbat", |_| "24.5".into());
    let raw = Raw::read_tii(&folder, "01a-essai").unwrap();
    // Une cellule illisible ne passe pas en silence.
    write(&folder, "battery", "timestamp,vbat", |k| {
        if k == 50 { "nan" } else { "24" }.into()
    });
    let refused = Raw::read_tii(&folder, "01a-essai");
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(raw.pose.0.len(), 200);
    assert!((raw.pose.0[199] - 0.796).abs() < 1e-9);
    let (at, turned) = raw.pose.1[7];
    assert_eq!(at, dvec3(7.0, 2.0, 3.0));
    assert!((turned * DVec3::X - DVec3::Y).length() < 1e-9);
    assert_eq!(raw.gyro.1[0], dvec3(0.1, 0.2, 0.3));
    assert_eq!(raw.command.1[0], [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(raw.voltage.1[0], 24.5);
    assert!(refused.unwrap_err().contains("ligne 52"));
}

/// La règle du plan : les 3ᵉ et 4ᵉ vols de chaque série de six.
#[test]
fn twelve_flights_are_kept_for_control() {
    let held: Vec<u32> = (1..=18)
        .filter(|n| is_control(&format!("{n:02}a-essai")))
        .collect();
    assert_eq!(held, [3, 4, 9, 10, 15, 16]);
    assert!(is_control("16p-trackRATM") && !is_control("17p-trackRATM"));
}
