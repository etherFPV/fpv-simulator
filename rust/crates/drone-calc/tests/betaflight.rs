mod common;

use common::Build;
use drone_calc::settings;
use drone_params::DroneParams;

macro_rules! shipped {
    ($drone:literal, $file:literal) => {
        include_str!(concat!(
            "../../../../extensions/etherfpv.base/data/drones/",
            $drone,
            "/",
            $file
        ))
    };
}

fn reference() -> DroneParams {
    DroneParams::from_toml(shipped!("5inch-6s", "physics.toml")).unwrap()
}

fn lines(text: &str) -> Vec<&str> {
    let kept = |l: &&str| !l.is_empty() && !l.starts_with('#');
    text.lines().map(str::trim).filter(kept).collect()
}

fn value(text: &str, name: &str) -> f64 {
    let start = format!("set {name} = ");
    let mut found = text.lines().filter_map(|l| l.strip_prefix(&start));
    let v = found.next().unwrap_or_else(|| panic!("{name} absent"));
    assert_eq!(found.next(), None, "{name} écrit deux fois");
    v.parse().unwrap()
}

/// Lignes de l'atelier avant ses propres réglages.
fn block(text: &str) -> Vec<&str> {
    let all = lines(text);
    let end = all.iter().position(|l| l.contains("simplified_pids_mode"));
    all[..end.unwrap()].to_vec()
}

#[test]
fn required_block_is_shared() {
    let ours = settings(&reference());
    let block = block(&ours);
    assert!(block.len() >= 14, "{block:?}");
    for text in [
        shipped!("5inch-6s", "betaflight.txt"),
        shipped!("reference-5inch-6s", "betaflight.txt"),
        shipped!("whoop-65-1s", "betaflight.txt"),
    ] {
        assert_eq!(lines(text)[..block.len()], block[..]);
    }
    // Le 5 pouces n'a que ce bloc : une ligne ajoutée chez lui passerait à tous les montages.
    assert_eq!(lines(shipped!("5inch-6s", "betaflight.txt")), block);
}

/// `get` de Betaflight 2026.12.2 SITL, réglages d'usine.
const FACTORY: [(&str, f64); 14] = [
    ("p_roll", 45.0),
    ("i_roll", 80.0),
    ("d_roll", 30.0),
    ("d_max_roll", 40.0),
    ("f_roll", 120.0),
    ("p_pitch", 47.0),
    ("i_pitch", 84.0),
    ("d_pitch", 34.0),
    ("d_max_pitch", 46.0),
    ("f_pitch", 125.0),
    ("p_yaw", 45.0),
    ("i_yaw", 80.0),
    ("d_yaw", 0.0),
    ("f_yaw", 120.0),
];

fn assert_factor(p: &DroneParams, factor: f64) {
    let text = settings(p);
    for (name, v) in FACTORY {
        assert_eq!(
            value(&text, name),
            (v * factor).round(),
            "{name} × {factor}"
        );
    }
}

#[test]
fn gains_stay_in_bounds() {
    assert_factor(&reference(), 1.0);
    // Inertie dix fois plus forte : dix fois moins d'autorité, donc plus de gain.
    for (scale, factor) in [(10.0, 1.3), (0.1, 0.7), (1.2, 1.2)] {
        let mut p = reference();
        for row in &mut p.body.inertia_kg_m2 {
            row.iter_mut().for_each(|v| *v *= scale);
        }
        assert_factor(&p, factor);
    }
    // Un seul axe : bras latéraux plus longs, le tangage ne change pas.
    let mut p = reference();
    for r in &mut p.rotors {
        r.pos_m[1] *= 1.2;
    }
    let text = settings(&p);
    assert_eq!(value(&text, "p_roll"), (45.0 / 1.2f64).round());
    assert_eq!(value(&text, "p_pitch"), 47.0);
    assert_eq!(value(&text, "p_yaw"), 45.0);
}

#[test]
fn yaw_direction() {
    for (reversed, word, spin) in [(false, "OFF", -1.0), (true, "ON", 1.0)] {
        let mut b = Build::generic();
        b.sheet.yaw_motors_reversed = reversed;
        let p = b.physics().params;
        assert_eq!(p.rotors[0].spin, spin);
        let text = settings(&p);
        let line = format!("set yaw_motors_reversed = {word}");
        let found = lines(&text)
            .into_iter()
            .filter(|l| l.contains("yaw_motors_reversed"));
        assert_eq!(found.collect::<Vec<_>>(), [line]);
    }
}
