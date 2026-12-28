//! Un adversaire dans le vent, avec le vrai Betaflight.
use drone_pilot::message::now_ns;
use glam::{DQuat, DVec3};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Troisième adversaire de la course 117863840733165103 : le jeu ajoute 2 à la graine.
const SEED: &str = "117863840733165105";
/// Décompte et attente tirés de cette course, en ns : le vent dépend de l'heure du départ.
const COUNTDOWN_NS: u64 = 4_319_565_500;
/// Entre les portiques 7 et 8, sur 32 vols sans correction : 37° au plus dans 9 vols, 113° au moins
/// dans les 23 autres. Ailleurs, le tracé demande lui-même 95°.
const FLIPPED_DEG: f64 = 75.0;

/// Inclinaison la plus forte entre les portiques 7 et 8, puis `true` si le 8 est passé.
fn fly(k: usize) -> (f64, bool) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("vent-{k}"));
    let _ = fs::remove_dir_all(&dir);
    let mut pilot = Command::new(env!("CARGO_BIN_EXE_drone-pilot"))
        .args([
            "anneau-10",
            "--niveau",
            "bon",
            "--tours",
            "1",
            "--place",
            "3",
        ])
        .args(["--drone", "etherfpv.base/5inch-6s", "--graine", SEED])
        .args(["--meteo", "etherfpv.base/venteux", "48213", "0"])
        .arg("--dossier")
        .arg(&dir)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut orders = pilot.stdin.take().unwrap();
    let (mut watched, mut worst, mut passed) = (false, 0.0_f64, false);
    for line in BufReader::new(pilot.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "PRET" => {
                writeln!(orders, "DEPART {}", now_ns() + COUNTDOWN_NS).unwrap();
            }
            "POSE" if watched => {
                let q: Vec<f64> = words[5..9].iter().map(|x| x.parse().unwrap()).collect();
                let up = DQuat::from_xyzw(q[0], q[1], q[2], q[3]) * DVec3::Z;
                worst = worst.max(up.angle_between(DVec3::Z).to_degrees());
            }
            "PASSAGE" if words[1] == "7" => watched = true,
            "PASSAGE" if words[1] == "8" => {
                passed = true;
                break;
            }
            "ABANDON" | "IMPOSSIBLE" => println!("vol {k} : {line}"),
            _ => {}
        }
    }
    let _ = pilot.kill();
    pilot.wait().unwrap();
    (worst, passed)
}

/// Repoussé vers le haut, gaz au minimum, le pilote visait le sol pour redescendre : il se
/// retournait à 1 m du sol avant le portique 8. Le vol change un peu à chaque essai, d'où trois
/// vols ; la règle elle-même est contrôlée à coup sûr dans `level.rs`.
#[test]
#[ignore = "Betaflight"]
fn a_push_upward_does_not_flip_it_near_the_ground() {
    let flights = std::thread::scope(|s| {
        [0, 1, 2]
            .map(|k| s.spawn(move || fly(k)))
            .map(|f| f.join().unwrap())
    });
    println!("{flights:.0?}");
    assert!(
        flights
            .iter()
            .all(|(tilt, passed)| *passed && *tilt < FLIPPED_DEG),
        "inclinaison, portique 8 passé : {flights:.0?}"
    );
}
