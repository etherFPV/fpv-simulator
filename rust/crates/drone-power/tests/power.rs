use drone_params::DroneParams;
use drone_power::*;

fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
}
fn battery(p: &DroneParams, soc: f64, vp: f64) -> BatteryState {
    let mut b = BatteryState::new(p, soc);
    b.vp = vp;
    b
}

/// Plus haute solution, cherchée par balayage fin : lente mais sans astuce.
fn brute(p: &DroneParams, b: &BatteryState, cmd: &[f64; 4], om: &[f64; 4]) -> Option<f64> {
    let source = p.battery.cells as f64 * p.ocv.at(b.soc) - b.vp;
    let gap = |v: f64| {
        let power: f64 = (0..4)
            .map(|i| {
                let m = &p.rotors[i].motor;
                let e = om[i] / m.kv_rad_s_v;
                let im = ((cmd[i] * v - e) / m.r_eff_ohm).clamp(-m.i_brake_max_a, m.i_drive_max_a);
                // Commande nulle : roue libre.
                let im = if cmd[i] > 0.0 { im } else { 0.0 };
                (e + m.r_eff_ohm * im) * im
            })
            .sum();
        source - p.battery.r0_ohm * (p.battery.electronics_w + power) / v - v
    };
    let mut hi = source + 60.0; // le freinage peut recharger
    while hi > 0.1 {
        let lo = hi - 2e-3;
        if gap(lo) >= 0.0 && gap(hi) < 0.0 {
            return Some(lo);
        }
        hi = lo;
    }
    None
}

#[test]
fn bus_matches_a_slow_search() {
    let mut collapsed = 0;
    // La seconde batterie est usée au point de ne plus fournir la puissance demandée.
    for r0 in [0.032, 0.5] {
        let mut p = params();
        p.battery.r0_ohm = r0;
        collapsed += compare(&p);
    }
    assert!(collapsed > 0, "aucun cas effondré essayé");
}

fn compare(p: &DroneParams) -> u32 {
    let mut collapsed = 0;
    for soc in [0.0, 0.3, 1.0] {
        for vp in [0.0, 4.0, 12.0] {
            for d in [0.0, 0.26, 0.7, 1.0] {
                for w in [0.0, 1063.0, 3200.0, 4700.0] {
                    let b = battery(p, soc, vp);
                    let (cmd, om) = ([d, d, 0.0, 1.0], [w, w, w, 0.5 * w]);
                    let bus = solve_bus(p, &b, &cmd, &om, 1.0);
                    match brute(p, &b, &cmd, &om) {
                        Some(v) => {
                            assert!((bus.vb - v).abs() < 3e-3, "{} au lieu de {v}", bus.vb);
                            let source = 6.0 * p.ocv.at(soc) - vp;
                            assert!(
                                (source - p.battery.r0_ohm * bus.current - bus.vb).abs() < 1e-8
                            );
                            assert!(!bus.collapsed);
                        }
                        None => {
                            assert!(bus.collapsed);
                            collapsed += 1;
                        }
                    }
                    assert!(bus.vb.is_finite() && bus.vb > 0.0);
                    for i in bus.motor_current {
                        assert!((-20.0..=45.0).contains(&i));
                    }
                }
            }
        }
    }
    collapsed
}

#[test]
fn braking_recharges() {
    let p = params();
    let mut b = battery(&p, 0.5, 0.0);
    let bus = solve_bus(&p, &b, &[0.3; 4], &[3000.0; 4], 1.0);
    assert!(bus.current < 0.0);
    b.advance(&p, &bus, 1.0, 0.1);
    assert!(b.soc > 0.5);
}

#[test]
fn published_bench_1950_kv() {
    let mut p = params();
    let rotor = &mut p.rotors[0];
    rotor.motor.kv_rad_s_v = 1950.0 * std::f64::consts::PI / 30.0;
    rotor.motor.i_drive_max_a = 100.0;
    let (air, vb) = (Air::default(), 23.1);
    let (mut w, mut current) = (0.0, 0.0);
    for _ in 0..4000 {
        current = esc_current(&rotor.motor, 1.0, vb, w);
        w = advance_omega(rotor, &air, w, current, 0.0, 2.5e-4);
    }
    let thrust = loads(&rotor.prop, &air, w, [0.0; 3]).thrust;
    let near = |v: f64, r: f64| assert!((v / r - 1.0).abs() < 5e-3, "{v} au lieu de {r}");
    near(w * 30.0 / std::f64::consts::PI, 31_177.0);
    near(thrust / 9.80665 * 1000.0, 1_652.0);
    near(current, 39.5);
}

/// Banc du moteur et de l'hélice du drone de référence, plein gaz, à 5 % près (conception, section 12).
/// Cohérence seulement : kf, kq, R_eff et I0 viennent de ce banc, et 52,7 A est la limite de la fiche.
#[test]
fn published_bench_2020_kv() {
    let text = include_str!(
        "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
    );
    let p = DroneParams::from_toml(text).unwrap();
    let rotor = &p.rotors[0];
    let (mut w, mut current) = (0.0, 0.0);
    for _ in 0..4000 {
        current = esc_current(&rotor.motor, 1.0, 24.6, w);
        w = advance_omega(rotor, &Air::default(), w, current, 0.0, 2.5e-4);
    }
    let thrust = loads(&rotor.prop, &Air::default(), w, [0.0; 3]).thrust;
    let near = |v: f64, r: f64| assert!((v / r - 1.0).abs() < 0.05, "{v} au lieu de {r}");
    near(w * 30.0 / std::f64::consts::PI, 31_628.0);
    near(thrust / 9.80665 * 1000.0, 2_025.5);
    near(current, 52.7);
}

#[test]
fn stopped_motor_stays_stopped() {
    let p = params();
    let r = &p.rotors[0];
    let i = esc_current(&r.motor, 0.0, 24.0, 0.0);
    assert_eq!(i, 0.0);
    assert_eq!(advance_omega(r, &Air::default(), 0.0, i, 0.0, 2.5e-4), 0.0);
}

#[test]
fn loads_fade_with_speed() {
    let p = params();
    let prop = &p.rotors[0].prop;
    let air = Air::default();
    // Gaz coupés dans un fort vent de côté : la portance ne reste pas.
    assert_eq!(loads(prop, &air, 0.0, [30.0, 0.0, -5.0]), Loads::default());
    let l = loads(prop, &air, 500.0, [20.0, 0.0, 0.0]);
    assert!(l.thrust <= 1.7 * prop.kf * 500.0 * 500.0 * (1.0 + 1e-12));
    // Air nul : plus rien.
    let vacuum = Air {
        density_ratio: 0.0,
        ..air
    };
    assert_eq!(loads(prop, &vacuum, 2000.0, [5.0, 1.0, 2.0]).thrust, 0.0);
}

#[test]
fn mach_and_thin_air_reduce_thrust() {
    let p = params();
    let prop = &p.rotors[0].prop;
    let base = loads(prop, &Air::default(), 2000.0, [0.0; 3]);
    let thin = Air {
        thin_air_factor: 0.5,
        ..Air::default()
    };
    assert_eq!(
        loads(prop, &thin, 2000.0, [0.0; 3]).thrust,
        0.5 * base.thrust
    );
    let curve = MachCurve {
        thrust: drone_params::Table::new(&[0.3, 0.5], &[1.0, 0.8]).unwrap(),
        torque: drone_params::Table::new(&[0.3, 0.5], &[1.0, 1.5]).unwrap(),
    };
    let fast = Air {
        mach_curve: Some(&curve),
        sound_speed: 200.0,
        ..Air::default()
    };
    let l = loads(prop, &fast, 2000.0, [0.0; 3]); // bout de pale à Mach 0,635
    assert!((l.thrust / base.thrust - 0.8).abs() < 1e-12);
    assert!((l.torque / base.torque - 1.5).abs() < 1e-12);
}

#[test]
fn alerts_come_in_order_then_motors_stop() {
    let p = params();
    let mut b = BatteryState::new(&p, 0.3);
    let mut seen = vec![b.alert(&p)];
    for _ in 0..600_000 {
        let bus = solve_bus(&p, &b, &[0.35; 4], &[1063.0; 4], 1.0);
        b.advance(&p, &bus, 1.0, 1e-3);
        let a = b.alert(&p);
        if *seen.last().unwrap() != a {
            seen.push(a);
        }
        if a == BatteryAlert::Empty {
            break;
        }
    }
    use BatteryAlert::*;
    assert_eq!(seen, [None, Low, Land, Empty]);
    // Définitif : une tension qui remonte ne relance pas les moteurs.
    b.vp = -5.0;
    assert_eq!(b.alert(&p), Empty);
}

/// L'air ne rend jamais plus que l'hélice ne reçoit : la portance de translation s'éteint avec
/// la poussée quand l'hélice avance trop vite dans son axe.
#[test]
fn a_propeller_never_creates_energy() {
    let p = &params().rotors[0].prop;
    let air = Air {
        density_ratio: 1.0,
        sound_speed: 340.0,
        thin_air_factor: 1.0,
        mach_curve: None,
    };
    let mut worst = (f64::NEG_INFINITY, [0.0; 3]);
    for omega in (200..=3_200).step_by(50) {
        for side in 0..=80 {
            for axial in 0..=80 {
                let (w, v, z) = (f64::from(omega), f64::from(side), f64::from(axial));
                let l = loads(p, &air, w, [v, 0.0, z]);
                let gained = l.thrust * z + l.drag[0] * v - l.torque * w;
                if gained > worst.0 {
                    worst = (gained, [w, v, z]);
                }
            }
        }
    }
    assert!(worst.0 <= 0.0, "{} W gagnés à {:?}", worst.0, worst.1);
}

/// Commande nulle (désarmé, batterie vide) : l'ESC ne freine pas, « Brake on stop » étant coupé
/// par défaut. Une commande faible mais non nulle garde son freinage.
#[test]
fn a_zero_command_lets_the_motor_coast() {
    let p = params();
    let m = &p.rotors[0].motor;
    assert_eq!(esc_current(m, 0.0, 24.0, 1063.0), 0.0);
    assert_eq!(esc_current(m, 0.02, 24.0, 1063.0), -m.i_brake_max_a);
}

/// Au-dessus de zéro, le courant reste celui de la formule de la conception, au bit près : le
/// vol armé, où Betaflight ne descend jamais sous le ralenti, ne change pas.
#[test]
fn any_command_above_zero_keeps_its_current() {
    let p = params();
    let m = &p.rotors[0].motor;
    for k in 1..=2000 {
        let (cmd, vb, w) = (
            f64::from(k) / 2000.0,
            16.0 + f64::from(k % 97) / 10.0,
            f64::from(k * 7 % 3300),
        );
        let old =
            ((cmd * vb - w / m.kv_rad_s_v) / m.r_eff_ohm).clamp(-m.i_brake_max_a, m.i_drive_max_a);
        assert_eq!(
            esc_current(m, cmd, vb, w).to_bits(),
            old.to_bits(),
            "{cmd} {vb} {w}"
        );
    }
}

/// Roue libre depuis le stationnaire : seuls le couple de l'hélice et les pertes à vide freinent.
/// Comparé à une intégration très fine de la même équation, sans le schéma du noyau.
#[test]
fn a_coasting_propeller_stops_in_about_half_a_second() {
    let p = params();
    let r = &p.rotors[0];
    let air = Air::default();
    let start = 1063.0;
    let fine = |seconds: f64| {
        let (mut w, dt) = (start, 1e-6);
        for _ in 0..(seconds / dt).round() as usize {
            let torque =
                loads(&r.prop, &air, w, [0.0; 3]).torque + r.motor.i0_a / r.motor.kv_rad_s_v;
            w = (w - dt * torque / r.j_kg_m2).max(0.0);
        }
        w
    };
    let core = |seconds: f64| {
        let (mut w, dt) = (start, 2.5e-4);
        for _ in 0..(seconds / dt).round() as usize {
            w = advance_omega(r, &air, w, esc_current(&r.motor, 0.0, 24.0, w), 0.0, dt);
        }
        w
    };
    for seconds in [0.05, 0.25, 0.5] {
        let (a, b) = (core(seconds), fine(seconds));
        println!("ROUE LIBRE {seconds} s : {a:.1} rad/s, calcul fin {b:.1}");
        assert!(
            (a - b).abs() < 0.005 * start,
            "{seconds} s : {a} au lieu de {b}"
        );
    }
    // Avec le freinage d'avant, l'hélice était arrêtée en 0,05 s.
    assert!(core(0.05) > 0.75 * start && core(0.25) > 0.25 * start && core(1.0) == 0.0);
}
