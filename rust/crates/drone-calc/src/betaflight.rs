//! Réglages Betaflight de départ : conception de l'atelier, section 9.
use crate::endurance::full_throttle;
use drone_params::DroneParams;
use drone_power::Air;
use std::fmt::Write as _;

/// Le 5 pouces livré : son bloc requis, et l'autorité pour laquelle les gains d'usine
/// conviennent. [Supposé]
const SETTINGS: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt");
const PHYSICS: &str =
    include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");

/// Gains d'usine P, I, D, D max et anticipation, lus avec `get` dans Betaflight 2026.12.2 SITL le
/// 28/12/2026.
const FACTORY: [(&str, [f64; 5]); 3] = [
    ("roll", [45.0, 80.0, 30.0, 40.0, 120.0]),
    ("pitch", [47.0, 84.0, 34.0, 46.0, 125.0]),
    ("yaw", [45.0, 80.0, 0.0, 0.0, 120.0]),
];
const GAINS: [&str; 5] = ["p", "i", "d", "d_max", "f"];
const BOUNDS: [f64; 2] = [0.7, 1.3];

/// Accélération angulaire possible autour de chaque axe : poussée × bras / inertie. En lacet,
/// le couple des hélices tient lieu de poussée × bras.
fn authority(p: &DroneParams) -> [f64; 3] {
    let thrust = full_throttle(p, &Air::default(), true).thrust_n;
    let mean = |f: &dyn Fn(&drone_params::Rotor) -> f64| p.rotors.iter().map(f).sum::<f64>() / 4.0;
    let arms = [
        mean(&|r| r.pos_m[1].abs()),
        mean(&|r| r.pos_m[0].abs()),
        mean(&|r| r.prop.kq / r.prop.kf),
    ];
    std::array::from_fn(|k| thrust * arms[k] / p.body.inertia_kg_m2[k][k])
}

/// Fichier de premier lancement : bloc commun à tous les drones, puis gains d'usine mis à
/// l'échelle. Ralenti et filtres d'usine.
pub fn settings(p: &DroneParams) -> String {
    let reference = DroneParams::from_toml(PHYSICS).expect("fiche livrée avec le programme");
    let (own, wanted) = (authority(p), authority(&reference));
    let mut out = String::from(
        "# Réglages Betaflight de départ, écrits par l'atelier pour Betaflight 2026.12.2 SITL.\n\
         # Ensuite, seul le fichier de réglages du pilote compte.\n",
    );
    for line in SETTINGS.lines().skip_while(|l| !l.is_empty()) {
        if line.starts_with("set yaw_motors_reversed") {
            let on = p.bf_required.yaw_motors_reversed;
            let _ = writeln!(
                out,
                "set yaw_motors_reversed = {}",
                if on { "ON" } else { "OFF" }
            );
        } else {
            out += line;
            out.push('\n');
        }
    }
    out += "\n# Gains d'usine, multipliés selon la poussée, les bras et l'inertie, à 30 % près. [Supposé]\n\
            set simplified_pids_mode = OFF\n";
    for (k, (axis, gains)) in FACTORY.iter().enumerate() {
        let factor = (wanted[k] / own[k]).clamp(BOUNDS[0], BOUNDS[1]);
        for (name, v) in GAINS.iter().zip(gains) {
            let _ = writeln!(out, "set {name}_{axis} = {:.0}", (v * factor).round());
        }
    }
    out
}
