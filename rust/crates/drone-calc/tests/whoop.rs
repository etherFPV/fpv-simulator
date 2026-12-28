//! Petit drone caréné de 65 mm : critères du plan `2026-12-28-tiny-whoop.md`, fixés avant l'ajustement.
//!
//! Le banc du moteur voisin n'est pas dans le dépôt : `~/.local/share/drone-simul/bancs/`.
use drone_calc::{settle, steady};
use drone_core::Environment;
use drone_params::{DroneParams, Motor, Prop};
use drone_power::Air;
use serde::Deserialize;
use std::f64::consts::PI;

const G: f64 = 9.80665;
const RAD_S: f64 = PI / 30.0;
/// Fixée avant l'ajustement : le banc ne la sépare pas de `kf`. [Supposé]
const R_OHM: f64 = 0.15;
/// Ralenti publié : 7 % de commande quand le manche des gaz est en bas.
const IDLE: f64 = 0.07;

fn shipped() -> DroneParams {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml");
    DroneParams::from_toml(text).unwrap()
}

/// Commande des moteurs pour une position publiée du manche.
fn command(stick: f64) -> f64 {
    IDLE + (1.0 - IDLE) * stick
}

fn hover(p: &DroneParams) -> f64 {
    let weight = p.body.mass_kg * Environment::default().gravity;
    steady(p, &Air::default(), weight, 1.0).unwrap().command
}

#[test]
fn it_hovers_at_the_published_command() {
    let found = hover(&shipped());
    assert!((found - command(0.35)).abs() < 0.05, "{found}");
}

/// Version à 27 000 tr/min/V, jamais utilisée pour ajuster. Même cuivre : la résistance suit
/// l'inverse du carré du KV. [Supposé]
#[test]
fn the_faster_motor_hovers_at_its_published_command() {
    let mut p = shipped();
    for r in &mut p.rotors {
        let faster = 27_000.0 * RAD_S / r.motor.kv_rad_s_v;
        r.motor.kv_rad_s_v *= faster;
        r.motor.r_eff_ohm /= faster * faster;
    }
    let found = hover(&p);
    assert!((found - command(0.30)).abs() < 0.05, "{found}");
}

/// Secondes tenues à cette position du manche, sans avancer, jusqu'à 20 % de charge.
fn held_at(p: &DroneParams, stick: f64) -> f64 {
    let (mut soc, mut t) = (1.0, 0.0);
    while soc > 0.2 {
        let at = |thrust| steady(p, &Air::default(), thrust, soc);
        let (mut lo, mut hi) = (0.0, 4.0);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if at(mid).is_some_and(|s| s.command < command(stick)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        soc -= at(lo).unwrap().bus_a / p.battery.capacity_c;
        t += 1.0;
    }
    t
}

/// 4 min 30 publiées, gaz de 50 à 60 %. Critère manqué, gardé tel quel : voir le plan.
/// L'échec est attendu : le jour où la fiche tient la durée publiée, cet essai le dit, et la marque part.
#[test]
#[should_panic(expected = "181 à 247 s calculées, 270 publiées")]
fn it_lasts_as_long_as_published() {
    let p = shipped();
    let (long, short) = (held_at(&p, 0.50), held_at(&p, 0.60));
    assert!(
        (short..=long).contains(&270.0),
        "{short:.0} à {long:.0} s calculées, 270 publiées"
    );
}

#[derive(Deserialize)]
struct Bench {
    volt: f64,
    idle_volt: f64,
    motor: Vec<Tested>,
}

#[derive(Deserialize)]
struct Tested {
    kv: f64,
    idle_rpm: f64,
    idle_a: f64,
    /// Courant de la batterie.
    amp: Vec<f64>,
    gram: Vec<f64>,
}

impl Tested {
    /// Résistance ramenée au KV de ce moteur, celle de la fiche valant pour 23 000.
    fn model(&self, idle_volt: f64) -> Motor {
        let r_eff_ohm = R_OHM * (23_000.0 / self.kv).powi(2);
        Motor {
            kv_rad_s_v: self.idle_rpm * RAD_S / (idle_volt - self.idle_a * r_eff_ohm),
            r_eff_ohm,
            i0_a: self.idle_a,
            i_drive_max_a: f64::INFINITY,
            i_brake_max_a: f64::INFINITY,
        }
    }
}

fn bench() -> Bench {
    let home = std::env::var("HOME").unwrap();
    let path = format!("{home}/.local/share/drone-simul/bancs/moteur-31mm.toml");
    toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Somme des carrés des écarts relatifs : courant de chaque ligne, commande de la dernière.
fn cost(b: &Bench, kf: f64, kq: f64) -> f64 {
    let mut sum = 0.0;
    for t in &b.motor {
        let m = t.model(b.idle_volt);
        for (k, (amp, gram)) in t.amp.iter().zip(&t.gram).enumerate() {
            let square = gram * 1e-3 * G / kf;
            let current = kq * square * m.kv_rad_s_v + m.i0_a;
            let cmd = (current * m.r_eff_ohm + square.sqrt() / m.kv_rad_s_v) / b.volt;
            sum += (cmd * current / amp - 1.0).powi(2);
            if k + 1 == t.amp.len() {
                sum += (cmd - 1.0).powi(2);
            }
        }
    }
    sum
}

/// Descente par pas de plus en plus fins, dans les deux directions.
fn fit(b: &Bench) -> (f64, f64) {
    let (mut kf, mut kq, mut step) = (5e-9, 2e-11, 1.2_f64);
    while step > 1.0 + 1e-7 {
        let near = [
            (step, 1.0),
            (1.0 / step, 1.0),
            (1.0, step),
            (1.0, 1.0 / step),
        ];
        // Poussée et couple montent ensemble dans la vallée.
        let along = [(step, step), (1.0 / step, 1.0 / step)];
        let next = near.into_iter().chain(along).map(|(f, q)| (kf * f, kq * q));
        let best = next.min_by(|a, c| cost(b, a.0, a.1).total_cmp(&cost(b, c.0, c.1)));
        let (f, q) = best.unwrap();
        if cost(b, f, q) < cost(b, kf, kq) {
            (kf, kq) = (f, q);
        } else {
            step = step.sqrt();
        }
    }
    (kf, kq)
}

/// `cargo test -p drone-calc --test whoop -- --ignored --nocapture` : valeurs à porter dans la
/// fiche, puis poussée et courant de la fiche à 15 % du banc, à sa tension.
#[test]
#[ignore = "banc hors du dépôt"]
fn the_sheet_matches_the_bench() {
    let b = bench();
    let (kf, kq) = fit(&b);
    println!("kf {kf:.3e}, kq {kq:.3e}, écart {:.3}", cost(&b, kf, kq));
    let sheet = &shipped().rotors[0].prop;
    let mut worst: f64 = 0.0;
    for t in &b.motor {
        let of = |kf, kq| {
            let p = Prop {
                kf,
                kq,
                ..sheet.clone()
            };
            settle(&t.model(b.idle_volt), &p, &Air::default(), 1.0, b.volt)
        };
        let (amp, gram) = (t.amp.last().unwrap(), t.gram.last().unwrap());
        for (name, s) in [("ajusté", of(kf, kq)), ("fiche", of(sheet.kf, sheet.kq))] {
            let thrust = s.thrust_n / (gram * 1e-3 * G) - 1.0;
            let current = s.bus_a / amp - 1.0;
            println!(
                "{} {name} : poussée {thrust:+.3}, courant {current:+.3}",
                t.kv
            );
            if name == "fiche" {
                worst = worst.max(thrust.abs()).max(current.abs());
            }
        }
    }
    assert!(worst < 0.15, "{worst}");
}
