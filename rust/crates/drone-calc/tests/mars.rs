//! Fiche du drone martien, et ce que valent les drones terrestres sur Mars.
mod bench;

use bench::{MARS_G, MARS_RHO, bench, disc, prop};
use drone_calc::full_throttle;
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use drone_power::Air;
use glam::DVec3;

/// NASA/TM-2020-220485, tableau 1, en Pa·s : air à 15 °C, comme au banc, et CO₂ à −50 °C.
const AIR_VISCOSITY: f64 = 1.75e-5;
const MARS_VISCOSITY: f64 = 1.13e-5;
const MARS_SOUND: f64 = 233.1;
/// Vitesse de bout de pale du banc, tirée de ses courbes de puissance et de poussée.
const BENCH_TIP_MPS: f64 = 248.8;
/// Rayon du banc : celui des pales en vol, puis celui que donnent ses courbes, retenu. Contradiction non
/// résolue : l'article donne une solidité de 0,148, celle d'Ingenuity à 0,605 m.
const BENCH_RADII: [f64; 2] = [0.605, 0.723];
/// Pas de 10,5° dans la table du banc.
const COLLECTIVE: usize = 1;

fn mars_drone() -> DroneParams {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/mars-5kg/physics.toml");
    DroneParams::from_toml(text).unwrap()
}

fn earth_drones() -> [DroneParams; 3] {
    [
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"),
        include_str!(
            "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
        ),
        include_str!("../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"),
    ]
    .map(|text| DroneParams::from_toml(text).unwrap())
}

fn weight(p: &DroneParams) -> f64 {
    p.body.mass_kg * MARS_G
}

/// Vitesse de bout de pale qui donne `share` fois le poids.
fn tip(p: &DroneParams, share: f64) -> f64 {
    let r = &p.rotors[0].prop;
    (share * weight(p) / (4.0 * r.kf)).sqrt() * r.diameter_m / 2.0
}

/// Reynolds sur le diamètre, en logarithme.
fn drone_reynolds(p: &DroneParams, share: f64) -> f64 {
    (MARS_RHO * tip(p, share) * p.rotors[0].prop.diameter_m / MARS_VISCOSITY).ln()
}

fn bench_reynolds(rho: f64, radius: f64) -> f64 {
    (rho * BENCH_TIP_MPS * 2.0 * radius / AIR_VISCOSITY).ln()
}

/// kf et kq de la fiche : ceux du banc, au Reynolds du drone en stationnaire.
#[test]
fn mars_propellers_come_from_the_bench() {
    let p = mars_drone();
    let own = &p.rotors[0].prop;
    let runs = bench().fixed_pitch.run;
    let re = drone_reynolds(&p, 1.0);
    let found = BENCH_RADII.map(|radius| {
        let i = (0..runs.len() - 1)
            .find(|i| {
                let [a, b] = [runs[*i].rho_kg_m3, runs[i + 1].rho_kg_m3];
                (bench_reynolds(a, radius)..=bench_reynolds(b, radius)).contains(&re)
            })
            .expect("stationnaire hors du domaine essayé");
        let (a, b) = (&runs[i], &runs[i + 1]);
        let start = bench_reynolds(a.rho_kg_m3, radius);
        let t = (re - start) / (bench_reynolds(b.rho_kg_m3, radius) - start);
        let mix = |x: &[f64], y: &[f64]| x[COLLECTIVE] + t * (y[COLLECTIVE] - x[COLLECTIVE]);
        let (ct, cp) = (mix(&a.ct, &b.ct), mix(&a.cp, &b.cp));
        let q = prop(ct, cp, MARS_RHO, own.diameter_m / 2.0);
        println!(
            "rayon {radius} : C_T {ct:.5}, C_P {cp:.5}, kf {:.3e}, kq {:.3e}",
            q.kf, q.kq
        );
        [q.kf, q.kq]
    });
    // La fiche suit le second rayon ; le premier changerait moins que la précision du banc.
    for (used, limit) in found.into_iter().zip([0.03, 0.002]) {
        assert!((own.kf / used[0] - 1.0).abs() < limit, "kf {used:?}");
        assert!((own.kq / used[1] - 1.0).abs() < limit, "kq {used:?}");
    }
}

/// De la descente à une forte poussée, les hélices restent dans le domaine essayé.
#[test]
fn mars_drone_stays_in_the_measured_domain() {
    let p = mars_drone();
    for radius in BENCH_RADII {
        for share in [0.6, 1.0, 1.8] {
            let re = drone_reynolds(&p, share);
            let tested = bench_reynolds(0.009, radius)..=bench_reynolds(0.023, radius);
            assert!(
                tested.contains(&re),
                "rayon {radius}, {share} fois le poids"
            );
        }
    }
}

#[test]
fn mars_drone_margins() {
    let p = mars_drone();
    let air = Air {
        density_ratio: MARS_RHO / p.rho_ref,
        ..Air::default()
    };
    let full = full_throttle(&p, &air, true);
    let ratio = full.thrust_n / weight(&p);
    let mach = full.omega * p.rotors[0].prop.diameter_m / 2.0 / MARS_SOUND;
    let r = &p.rotors[0].prop;
    let omega = tip(&p, 1.0) / (r.diameter_m / 2.0);
    println!(
        "poussée/poids {ratio:.3}, Mach {mach:.3}, stationnaire {:.0} tr/min et {:.0} W, disque {:.2} m²",
        omega * 30.0 / std::f64::consts::PI,
        4.0 * r.kq * omega.powi(3),
        disc(r.diameter_m / 2.0)
    );
    assert!((1.5..=2.2).contains(&ratio), "{ratio}");
    assert!(mach <= 0.80, "{mach}");
}

/// Hauteur gagnée en 5 s de plein gaz, depuis le sol.
fn climb(p: &DroneParams, env: &Environment) -> f64 {
    let mut s = State::on_ground(p, DVec3::ZERO, 0.0);
    let start = s.position.z;
    let input = Inputs {
        motor_cmd: [1.0; 4],
        wind: [DVec3::ZERO; 5],
        env: env.clone(),
    };
    let world = World::flat(0.0);
    let mut highest = 0.0_f64;
    for _ in 0..20_000 {
        step(&mut s, p, &input, &world, SUBSTEP_S);
        highest = highest.max(s.position.z - start);
    }
    highest
}

/// Même sans la perte supposée de l'air fin, aucun drone terrestre ne quitte le sol de Mars.
#[test]
fn earth_drones_stay_on_mars_ground() {
    let mars = |thin_air_factor| Environment {
        gravity: MARS_G,
        rho: MARS_RHO,
        sound_speed: MARS_SOUND,
        thin_air_factor,
        ..Environment::default()
    };
    for p in earth_drones() {
        let name = &p.identity.drone_id;
        for factor in [0.5, 1.0] {
            let up = climb(&p, &mars(factor));
            assert!(up < 1e-3, "{name}, facteur {factor} : {up} m");
        }
        let up = climb(&p, &Environment::default());
        // Écart gardé, et normal : sans Betaflight, la montée est instable. Le vent relatif, par le
        // moment `km` des hélices, agrandit tout penché. Le sol en laisse 1e-7 rad : le petit drone
        // se retourne en 0,9 s, à 9,6 m, et le 5 pouces de référence en 1,1 s, déjà plus haut.
        let missed = name == "etherfpv.base/whoop-65-1s";
        assert_eq!(up > 10.0, !missed, "{name} sur Terre : {up} m");
        let air = Air {
            density_ratio: MARS_RHO / p.rho_ref,
            ..Air::default()
        };
        let ratio = full_throttle(&p, &air, true).thrust_n / weight(&p);
        println!("{name} sur Mars, sans perte : {ratio:.2} fois le poids");
    }
    let up = climb(&mars_drone(), &mars(1.0));
    assert!(up > 10.0, "drone martien : {up} m");
}
