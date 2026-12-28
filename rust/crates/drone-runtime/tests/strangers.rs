//! Modes, météos et mondes écrits par des inconnus : lus dans leurs bornes ou refusés par une phrase
//! lisible, jamais d'arrêt du jeu.
use drone_core::World;
use drone_params::DroneParams;
use drone_rules::{Lesson, Mode};
use drone_runtime::*;
use glam::DVec3;
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::fmt::{Debug, Display};
use std::sync::Arc;
use weather::{Planet, Scenario, Setup, Weather};

const RACE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
const WINTER: &str = include_str!("../../../../extensions/etherfpv.base/data/weather/hiver.toml");
const MARS: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml");
const DRONE: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
const GUSTS: &str = include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml");
const LESSON: &str = include_str!("../../../../extensions/etherfpv.base/data/lessons/lecon-1.toml");

/// Valeurs qui trompent un lecteur.
const TRAPS: [&str; 16] = [
    "nan",
    "-nan",
    "inf",
    "-inf",
    "1e308",
    "-1e308",
    "5e-324",
    "-0.0",
    "0",
    "-1",
    "9223372036854775807",
    "-9223372036854775808",
    "true",
    "\"\"",
    "[]",
    "\"\\u202E\\u0007\"",
];

/// Lu : ce qu'il contient. Refusé : la phrase.
fn read<T: Debug, E: Display>(got: Result<T, E>) -> Result<String, String> {
    got.map(|x| format!("{x:?}")).map_err(|e| e.to_string())
}

type Reader = fn(&str) -> Result<String, String>;
const KINDS: [(&str, Reader); 4] = [
    (RACE, |t| read(Mode::from_toml(t, "a.b"))),
    (LESSON, |t| read(Lesson::from_toml(t, "etherfpv.base"))),
    (WINTER, |t| read(Scenario::from_toml(t))),
    (MARS, |t| read(Planet::from_toml(t))),
];

fn check(text: &str, reader: Reader) -> bool {
    match reader(text) {
        Ok(got) => {
            let odd = got.split(|c: char| !c.is_ascii_alphanumeric());
            assert!(
                !odd.into_iter().any(|w| ["NaN", "inf"].contains(&w)),
                "{got}\n{text}"
            );
            true
        }
        Err(why) => {
            assert!(why.chars().count() <= 600, "phrase de {} octets", why.len());
            assert_eq!(content_id::visible(&why), why, "caractère caché\n{text}");
            false
        }
    }
}

fn below(rng: &mut ChaCha8Rng, n: usize) -> usize {
    rng.next_u32() as usize % n
}

/// Une ligne ou un caractère changé, doublé ou retiré.
fn spoil(text: &str, rng: &mut ChaCha8Rng) -> String {
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    let k = below(rng, lines.len());
    match below(rng, 5) {
        0 => {
            lines.remove(k);
        }
        1 => {
            let again = lines[k].clone();
            lines.insert(below(rng, lines.len()), again);
        }
        2 | 3 => {
            if let Some((name, _)) = lines[k].split_once('=') {
                lines[k] = format!("{name}= {}", TRAPS[below(rng, TRAPS.len())]);
            }
        }
        _ => {
            let mut chars: Vec<char> = lines[k].chars().collect();
            let odd = ['\0', '\u{202e}', '"', '[', '=', '9', 'e', '.', '\u{1b}'][below(rng, 9)];
            chars.insert(below(rng, chars.len() + 1), odd);
            lines[k] = chars.into_iter().collect();
        }
    }
    lines.join("\n")
}

#[test]
fn spoiled_files_are_bounded_or_refused() {
    let mut rng = ChaCha8Rng::seed_from_u64(1);
    for (text, reader) in KINDS {
        assert!(check(text, reader), "{:?}", reader(text));
        let (mut kept, mut lost) = (0, 0);
        for _ in 0..3_000 {
            let mut bad = text.to_owned();
            for _ in 0..=below(&mut rng, 3) {
                bad = spoil(&bad, &mut rng);
            }
            *(if check(&bad, reader) {
                &mut kept
            } else {
                &mut lost
            }) += 1;
        }
        // Sinon l'essai ne regarderait qu'un des deux côtés.
        assert!(kept > 50 && lost > 50, "{kept} lus, {lost} refusés");
    }
}

/// Chaque nombre de chaque fichier, remplacé par chaque piège.
#[test]
fn no_number_escapes_its_bounds() {
    for (text, reader) in KINDS {
        let lines: Vec<&str> = text.lines().collect();
        for (k, line) in lines.iter().enumerate() {
            let Some((name, _)) = line.split_once('=') else {
                continue;
            };
            for trap in TRAPS {
                let bad = format!("{name}= {trap}");
                let mut all = lines.clone();
                all[k] = &bad;
                check(&all.join("\n"), reader);
            }
        }
    }
}

/// Des milliers de niveaux tiennent en 64 Kio : la pile du programme ne doit pas y passer.
#[test]
fn deep_or_huge_files_are_refused() {
    let n = 30_000;
    let deep = [
        format!("x = {}{}", "[".repeat(n), "]".repeat(n)),
        format!("x = {}", "{a=".repeat(n / 2)),
        format!("{}a = 1", "a.".repeat(n)),
        format!("[{}a]", "a.".repeat(n)),
        format!("[[{}a]]", "a.".repeat(n)),
        "[[step]]\n".repeat(6_000),
        "[[zone]]\n".repeat(6_000),
        format!("x = \"{}\"", "\u{202e}".repeat(20_000)),
    ];
    for (text, reader) in KINDS {
        for bad in &deep {
            assert!(!check(bad, reader));
            assert!(!check(&format!("{text}\n{bad}"), reader));
            assert!(!check(&format!("{bad}\n{text}"), reader));
        }
    }
}

/// Les mondes aux coins des bornes, sous de fortes rafales : le calcul reste fini, plein gaz ou
/// moteurs coupés.
#[test]
fn extreme_worlds_still_fly() {
    let params = DroneParams::from_toml(DRONE).unwrap();
    let scenario = Scenario::from_toml(GUSTS).unwrap();
    let weather = Weather::new(Setup {
        seed: scenario.seed,
        scenario,
        shelter: 0.0,
        ground_z_m: 0.0,
    });
    let weather = Arc::new(weather.unwrap());
    for gravity in [0.5, 25.0] {
        for pressure in [0.0, 1.0, 1e6] {
            for sound in [100.0, 1500.0] {
                let text = format!(
                    "schema = 1\nid = \"coin\"\nlabel = \"Coin\"\nkind = \"custom\"\nsky = \"x\"\n\
                     gravity_mps2 = {gravity:?}\npressure_pa = {pressure:?}\ngas_constant = 250.0\n\
                     temperature_k = 400.0\nsound_speed_mps = {sound:?}\nwind_max_mps = 0.0\n\
                     drone = \"5inch-6s\"\n[about]\nfr = \"Coin\"\nen = \"Corner\""
                );
                let planet = Planet::from_toml(&text).unwrap();
                let mut sim = Sim::new(SimConfig {
                    world: World::flat(0.0),
                    env: environment(Some(&planet), &params).unwrap(),
                    params: params.clone(),
                    wind: DVec3::ZERO,
                    start: Pose {
                        ground: DVec3::ZERO,
                        yaw: 0.0,
                    },
                    seed: 1,
                    damage: Level::Off,
                });
                sim.set_weather(Some(weather.clone())).unwrap();
                for k in 0..6_000 {
                    let command = if k < 3_000 { 1.0 } else { 0.0 };
                    sim.advance(&TickInput {
                        motors: Some([command, command, command, command * 0.9]),
                        rc: Some([1000; 16]),
                        estimated_tilt: None,
                    });
                }
                let s = sim.state();
                let finite = s.position.is_finite() && s.velocity.is_finite();
                assert!(
                    finite && s.omega.iter().all(|w| w.is_finite()),
                    "{text}\n{s:?}"
                );
                assert!(s.position.length() < 10_000.0, "{text}\n{s:?}");
            }
        }
    }
}
