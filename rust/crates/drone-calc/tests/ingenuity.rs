//! Contrôles V1 à V4 : le calcul du jeu contre des chiffres publiés d'Ingenuity.
//! Tolérances du plan « mondes-mars ». Un échec se rapporte : la tolérance ne bouge pas.
//!
//! V1 à V3 avaient été calculés à la main avant de fixer leur tolérance : ils contrôlent les
//! formules. V4 est aveugle : ce code et sa tolérance sont commités avant le relevé des points.
mod bench;

use bench::{MARS_G, bench, prop, rad_s};
use drone_params::Prop;
use drone_power::{Air, Loads, loads};

/// Rayon des pales en vol ; les deux rotors comptent pour un seul disque, comme à la NASA.
const RADIUS: f64 = 0.605;

fn turn(p: &Prop, rho_ref: f64, rho: f64, omega: f64) -> Loads {
    let air = Air {
        density_ratio: rho / rho_ref,
        ..Air::default()
    };
    loads(p, &air, omega, [0.0; 3])
}

fn near(what: &str, got: f64, published: f64, tolerance: f64) {
    let error = got / published - 1.0;
    println!(
        "{what} : {got:.5} pour {published:.5}, écart {:+.1} %",
        100.0 * error
    );
    assert!(error.abs() <= tolerance, "{what} : {:+.1} %", 100.0 * error);
}

/// V1. Koning et al. 2019 : jusqu'à 13,25 N à 2 600 tr/min dans 0,0175 kg/m³. Koning et al.
/// 2018, figure 22 : le dernier point mesuré est à C_T = 0,0245. Calage à une autre densité.
#[test]
fn chamber_thrust_coefficient() {
    let p = prop(0.0245, 0.0, 1.225, RADIUS);
    let thrust = turn(&p, 1.225, 0.0175, rad_s(2600.0)).thrust;
    near("V1, poussée en N", thrust, 13.25, 0.03);
}

/// V2. Calage à 0,015 kg/m³, prédiction à 0,009 et 0,023, au même pas et au même régime.
#[test]
fn density_law_holds_on_the_bench() {
    let b = bench().fixed_pitch;
    let known = b.run.iter().find(|r| r.rho_kg_m3 == 0.015).unwrap();
    let (radius, omega) = (0.723, rad_s(3300.0));
    let mut compared = 0;
    for run in b.run.iter().filter(|r| r.rho_kg_m3 != 0.015) {
        for (i, deg) in b.collective_deg.iter().enumerate() {
            let p = prop(known.ct[i], known.cp[i], 0.015, radius);
            let got = turn(&p, 0.015, run.rho_kg_m3, omega);
            let own = prop(run.ct[i], run.cp[i], run.rho_kg_m3, radius);
            let square = omega * omega;
            let name = format!("V2, {} kg/m³, {deg}°", run.rho_kg_m3);
            near(
                &format!("{name}, poussée"),
                got.thrust,
                own.kf * square,
                0.10,
            );
            near(
                &format!("{name}, couple"),
                got.torque,
                own.kq * square,
                0.15,
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 10);
}

/// V3. Régime qui porte 1,8 kg à C_T = 0,015, bas de la plage de conception ; JPL annonce environ
/// 2 400 tr/min (source non recontrôlée : le site a refusé la relecture). Contrôle faible : Ingenuity change le pas de ses pales.
#[test]
fn hover_speed_of_ingenuity() {
    let p = prop(0.015, 0.0, 1.225, RADIUS);
    let (mut lo, mut hi) = (0.0, 5000.0);
    for _ in 0..50 {
        let rpm = 0.5 * (lo + hi);
        if turn(&p, 1.225, bench::MARS_RHO, rad_s(rpm)).thrust < 1.8 * MARS_G {
            lo = rpm;
        } else {
            hi = rpm;
        }
    }
    near("V3, tr/min", lo, 2400.0, 0.10);
}

/// V4. Koning et al., essais EDM1, deux rotors : C_T/σ selon le pas, à 0,0100 kg/m³ et
/// 2 200 tr/min (figure 16), puis à 0,0300 et 2 043 tr/min (figure 20). Calage sur le premier,
/// prédiction du second.
///
/// Règle fixée avant le relevé : ronds de l'expérience seulement ; à chaque pas de la figure 20,
/// valeur de la figure 16 interpolée en ligne droite, jamais prolongée ; points de C_T/σ < 0,05
/// écartés, car l'erreur de lecture y domine. Chaque point restant doit tenir dans 10 %.
///
/// **Résultat : échec**, −9,7 à −13,4 % : la tolérance de 10 % n'est pas tenue. La poussée réelle monte
/// plus vite que la densité. Cause plausible, non prouvée : le Reynolds monte aussi, et le jeu ne le
/// calcule pas. D'où une fiche martienne donnée à la densité de Mars.
///
/// L'essai garde cet échec tel qu'il a été mesuré. Les bornes de −14 et −9 % ne sont pas une tolérance :
/// elles signalent une formule ou un point qui change.
#[test]
fn blind_density_prediction_fails_as_measured() {
    const SOLIDITY: f64 = 0.148;
    let c = bench().coaxial.expect("points de V4");
    let mut errors = vec![];
    for [deg, blade] in c.at_0_0300 {
        let low = &c.at_0_0100;
        let Some(w) = low.windows(2).find(|w| (w[0][0]..=w[1][0]).contains(&deg)) else {
            continue;
        };
        if blade < 0.05 {
            continue;
        }
        let known = w[0][1] + (deg - w[0][0]) / (w[1][0] - w[0][0]) * (w[1][1] - w[0][1]);
        let omega = rad_s(2043.0);
        let p = prop(known * SOLIDITY, 0.0, 0.0100, RADIUS);
        let got = turn(&p, 0.0100, 0.0300, omega).thrust;
        let measured = prop(blade * SOLIDITY, 0.0, 0.0300, RADIUS).kf * omega * omega;
        let error = got / measured - 1.0;
        println!(
            "V4, {deg}° : {got:.2} N pour {measured:.2}, écart {:+.1} %",
            100.0 * error
        );
        errors.push(error);
    }
    assert_eq!(errors.len(), 9);
    for e in &errors {
        assert!(
            (-0.14..=-0.09).contains(e),
            "V4 : la tolérance de 10 % n'est pas tenue, et l'échec n'est plus celui mesuré, −9,7 à \
             −13,4 % : {errors:.3?}"
        );
    }
}
