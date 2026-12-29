//! Après un choc, réglage réaliste : le drone tombe, tourne et s'arrête selon les forces qui
//! lui restent. Sans Betaflight : commandes fixes. Avec lui : `tests/session.rs`.
use drone_core::{Environment, Faults, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Part, Phase, Pose, Sim, SimConfig, TickInput, TickOutput};
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::FRAC_PI_2;

mod energie;

const G: f64 = 9.80665;
/// Commande qui tient à peu près le stationnaire du 5 pouces d'exemple.
const HOVER: f32 = 0.26;

fn sim(level: Level, env: Environment) -> Sim {
    sim_of(level, env, |_| {})
}

fn sim_of(level: Level, env: Environment, change: impl FnOnce(&mut DroneParams)) -> Sim {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let mut params = DroneParams::from_toml(text).unwrap();
    change(&mut params);
    let mut sim = Sim::new(SimConfig {
        params,
        world: World::flat(0.0),
        env,
        wind: DVec3::ZERO,
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 7,
        damage: level,
    });
    sim.advance(&input(0.0));
    sim
}

fn vacuum() -> Environment {
    Environment {
        rho: 0.0,
        ..Environment::default()
    }
}

fn input(cmd: f32) -> TickInput {
    TickInput {
        motors: Some([cmd; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    }
}

fn run(sim: &mut Sim, cmd: f32, steps: usize) -> TickOutput {
    let i = input(cmd);
    (0..steps).map(|_| sim.advance(&i)).last().unwrap()
}

/// En l'air, à plat, rotors au régime du stationnaire.
fn hovering(sim: &mut Sim, height: f64) {
    let mut s = State::new(sim.params(), DVec3::Z * height, DQuat::IDENTITY);
    s.omega = [1063.0; 4];
    s.set_omega_body(sim.params(), DVec3::ZERO);
    sim.set_state(s);
}

fn lose_propeller(sim: &mut Sim, rotor: usize) {
    (0..3).for_each(|blade| sim.wear_blade(rotor, blade, 1.0));
}

/// Énergie du drone, rotors compris. Convention du noyau : le régime d'un rotor est compté dans
/// le monde, le moment cinétique total vaut `I·w + Σ J·spin·Ω`, donc sans terme croisé entre le
/// lacet et les régimes [Simplification : un vrai moteur tourne par rapport au châssis, écart de
/// `w.z/Ω`, 3 % à 30 rad/s de lacet].
fn energy(sim: &Sim) -> f64 {
    let (s, p) = (sim.state(), sim.worn());
    let w = s.omega_body(p);
    let i = glam::DMat3::from_cols_array_2d(&p.body.inertia_kg_m2);
    let rotors = p.rotors.iter().zip(&s.omega);
    p.body.mass_kg * (0.5 * s.velocity.length_squared() + G * s.position.z)
        + 0.5 * w.dot(i * w)
        + rotors.map(|(r, o)| 0.5 * r.j_kg_m2 * o * o).sum::<f64>()
        + energie::unbalance_energy(sim, DVec3::ZERO)
}

/// Moteurs coupés, sans air : la chute suit exactement la gravité, quel que soit le réglage et
/// même avec une hélice en moins.
#[test]
fn a_free_fall_follows_gravity_exactly() {
    for level in [Level::Off, Level::Simplified, Level::Realistic] {
        let mut sim = sim(level, vacuum());
        let start = State::new(sim.params(), DVec3::Z * 50.0, DQuat::from_rotation_x(0.7));
        sim.set_state(start);
        lose_propeller(&mut sim, 2);
        for k in 1..=2_000 {
            run(&mut sim, 0.0, 1);
            let (t, s) = (k as f64 * 1e-3, sim.state());
            assert!((s.velocity.z + G * t).abs() < 1e-11, "{level:?}, {t} s");
            assert!((s.position.z - 50.0 + 0.5 * G * t * t).abs() < 1e-11);
            assert!(s.velocity.truncate().length() == 0.0 && s.attitude == start.attitude);
        }
    }
}

/// Stationnaire, commandes fixes, une hélice perdue : le drone descend et bascule du côté de
/// l'hélice perdue. Son moteur, sans charge, s'emballe.
#[test]
fn a_lost_propeller_tips_and_drops_the_drone() {
    for rotor in 0..4 {
        let mut whole = sim(Level::Realistic, Environment::default());
        let mut hurt = sim(Level::Realistic, Environment::default());
        for sim in [&mut whole, &mut hurt] {
            hovering(sim, 20.0);
        }
        lose_propeller(&mut hurt, rotor);
        assert_eq!(hurt.worn().rotors[rotor].prop.kf, 0.0);
        for sim in [&mut whole, &mut hurt] {
            run(sim, HOVER, 150);
        }
        let (r, s) = (&hurt.params().rotors[rotor], hurt.state());
        let rate = s.omega_body(hurt.worn());
        let calm = whole.state().omega_body(whole.worn());
        assert!(calm.length() < 0.01 && (whole.state().position.z - 20.0).abs() < 0.2);
        // Poussée en moins à (x, y) : couple (−y, +x) autour du centre.
        assert!(
            rate.x * -r.pos_m[1].signum() > 5.0,
            "rotor {rotor} : {rate}"
        );
        assert!(rate.y * r.pos_m[0].signum() > 5.0, "rotor {rotor} : {rate}");
        assert!(s.position.z < whole.state().position.z - 0.02);
        assert!(
            s.omega[rotor] > 1.1 * s.omega[(rotor + 1) % 4],
            "{:?}",
            s.omega
        );
    }
}

/// Deux hélices opposées perdues : aucun basculement, mais plus rien n'équilibre le couple des
/// deux autres. Le drone tombe en tournant dans le sens des hélices perdues.
#[test]
fn two_lost_propellers_leave_a_pure_spin() {
    for pair in [[0, 3], [1, 2]] {
        let mut sim = sim(Level::Realistic, Environment::default());
        hovering(&mut sim, 20.0);
        pair.iter().for_each(|r| lose_propeller(&mut sim, *r));
        run(&mut sim, HOVER, 1_000);
        let (s, spin) = (sim.state(), sim.params().rotors[pair[0]].spin);
        let rate = s.omega_body(sim.worn());
        assert!(rate.z * spin > 10.0, "{pair:?} : {rate}");
        assert!(rate.truncate().length() < 0.5, "{pair:?} : {rate}");
        // Moitié de la poussée : l'accélération vers le bas approche g/2.
        assert!((16.0..18.5).contains(&s.position.z), "{}", s.position.z);
    }
}

/// Le réglage simplifié garde 45 % de poussée : c'est lui qui laissait le drone pilotable.
#[test]
fn the_simplified_level_keeps_a_lost_propeller_pushing() {
    let mut sim = sim(Level::Simplified, Environment::default());
    lose_propeller(&mut sim, 1);
    let (worn, new) = (&sim.worn().rotors[1].prop, &sim.params().rotors[1].prop);
    assert!((worn.kf / new.kf - 0.45).abs() < 1e-12 && worn.diameter_m == new.diameter_m);
    assert_eq!(*sim.damage().faults(), Faults::default());
}

/// Un atterrissage un peu dur ne casse rien.
#[test]
fn a_hard_landing_breaks_nothing() {
    for height in [0.3, 1.0] {
        let mut sim = sim(Level::Realistic, Environment::default());
        let s = State::new(sim.params(), DVec3::Z * (height + 0.025), DQuat::IDENTITY);
        sim.set_state(s);
        let hurt = (0..1_500).any(|_| sim.advance(&input(0.0)).damage.iter().any(Option::is_some));
        assert!(!hurt && sim.worn() == sim.params(), "{height} m");
        assert_eq!(sim.state().velocity, DVec3::ZERO);
    }
}

/// Hélices en marche contre le sol, sans air ni moteur : les pales frappent, les rotors
/// paient, et l'énergie totale, rotors compris, ne monte jamais.
#[test]
fn a_crash_with_spinning_propellers_never_creates_energy() {
    for (roll, speed) in [(FRAC_PI_2, 6.0), (1.2, 10.0), (2.8, 4.0)] {
        let mut sim = sim(Level::Realistic, vacuum());
        let mut s = State::new(sim.params(), DVec3::Z * 0.2, DQuat::from_rotation_x(roll));
        s.velocity = dvec3(1.0, 0.0, -speed);
        s.omega = [1063.0; 4];
        s.set_omega_body(sim.params(), dvec3(0.0, 3.0, 1.0));
        sim.set_state(s);
        let start = energy(&sim);
        let (mut last, mut lost, mut struck) = (start, 0, false);
        for k in 0..1_500 {
            let spin = sim.state().omega;
            let out = sim.advance(&input(0.0));
            let blades = out.damage.iter().flatten();
            lost += blades
                .filter(|c| c.part == Part::Blade && c.after > c.before)
                .count();
            // Un frein d'ESC enlève 20 rad/s par pas ; un coup de pale, bien plus.
            struck |= (0..4).any(|r| spin[r] - sim.state().omega[r] > 40.0);
            // Règle du noyau pour un choc : jamais plus de 0,1 % de hausse.
            let now = energy(&sim);
            assert!(
                now <= last * 1.001 + 1e-6 && now <= start,
                "pas {k}, roulis {roll} : {last} → {now} J, départ {start}"
            );
            last = now;
        }
        assert!(
            lost > 0 && struck,
            "roulis {roll} : {lost} pales, coup {struck}"
        );
        assert_eq!(sim.phase(), Phase::Flying);
    }
}

/// Après la chute, moteurs coupés : le drone s'arrête au sol et n'en bouge plus. La
/// réapparition rend un drone neuf.
#[test]
fn the_drone_stays_where_it_fell_until_the_respawn() {
    let mut sim = sim(Level::Realistic, Environment::default());
    hovering(&mut sim, 6.0);
    lose_propeller(&mut sim, 3);
    // Commandes du stationnaire jusqu'au sol, puis moteurs coupés par le pilote.
    let mut steps = 0;
    while run(&mut sim, HOVER, 1).impact.is_none() {
        steps += 1;
        assert!(steps < 3_000, "le drone ne tombe pas");
    }
    let fall = steps as f64 * 1e-3;
    // Il reste de la poussée : plus lent qu'une chute libre, plus rapide que 3 fois sa durée.
    let free = (2.0 * 6.0 / G).sqrt();
    assert!(
        fall > free && fall < 3.0 * free,
        "{fall} s pour {free} en chute libre"
    );
    run(&mut sim, 0.0, 4_000);
    let rest = *sim.state();
    assert_eq!((rest.velocity, rest.omega), (DVec3::ZERO, [0.0; 4]));
    assert!(rest.position.z < 0.15 && rest.position.truncate().length() < 15.0);
    run(&mut sim, 0.0, 2_000);
    assert!(sim.state().position == rest.position && sim.state().attitude == rest.attitude);
    assert_eq!(sim.damage().thrust_left(3), 0.0);

    sim.reset();
    assert!(sim.worn() == sim.params());
    assert_eq!(*sim.damage().faults(), Faults::default());
    assert!((0..4).all(|r| sim.damage().blades(r) == [0.0; 3]));
    assert_eq!(sim.state().position.truncate(), DVec3::ZERO.truncate());
}

/// Choc très fort : la batterie part, tout s'éteint, et le drone pèse moins.
#[test]
fn an_ejected_battery_cuts_everything() {
    let mut sim = sim(Level::Realistic, Environment::default());
    let mut s = State::new(sim.params(), DVec3::Z * 0.2, DQuat::from_rotation_y(0.3));
    s.velocity = DVec3::NEG_Z * 22.0;
    sim.set_state(s);
    run(&mut sim, 0.0, 200);
    assert_eq!(sim.damage().part(Part::Strap, 0), 1.0);
    assert!(sim.damage().faults().rotors.iter().all(|f| f.cut));
    assert!((sim.worn().body.mass_kg - 0.49).abs() < 1e-12);
    // Plus de courant : les commandes n'ont plus d'effet.
    run(&mut sim, 0.0, 3_000);
    run(&mut sim, 1.0, 500);
    assert_eq!(sim.state().omega, [0.0; 4]);
    run(&mut sim, 0.0, 1);
    // Réparé sur place : le centre de gravité remonte de 5 mm, le drone reste posé.
    let (low, up) = (sim.state().position, sim.state().attitude * DVec3::Z);
    sim.repair().unwrap();
    assert!(sim.worn() == sim.params());
    let back = sim.state().position - low;
    assert!(
        (back - up * (0.012 * 0.21 / 0.49)).length() < 1e-12,
        "{back}"
    );
    run(&mut sim, 0.0, 1_000);
    assert!(sim.state().velocity == DVec3::ZERO && sim.state().position.z < 0.2);
}

/// Réparation de terrain : la batterie éjectée est remise et les hélices changées, mais le
/// bras fendu et le moteur faussé restent. Refusée tant que le drone bouge.
#[test]
fn a_field_repair_puts_the_battery_back_and_keeps_the_rest() {
    let mut sim = sim(Level::Realistic, Environment::default());
    let mut s = State::new(sim.params(), DVec3::Z * 0.2, DQuat::from_rotation_y(0.3));
    s.velocity = DVec3::NEG_Z * 22.0;
    sim.set_state(s);
    assert_eq!(sim.mend(), Err(drone_runtime::DamageRefused::Moving));
    run(&mut sim, 0.0, 200);
    assert_eq!(sim.damage().part(Part::Strap, 0), 1.0);
    sim.wear_part(Part::Arm, 1, 0.5);
    sim.wear_part(Part::Motor, 2, 0.4);
    sim.wear_blade(0, 0, 1.0);
    run(&mut sim, 0.0, 3_000);
    assert_eq!(sim.damage().verdict(), drone_runtime::Verdict::Field);
    let (low, up) = (sim.state().position, sim.state().attitude * DVec3::Z);
    sim.mend().unwrap();
    assert_eq!(sim.damage().verdict(), drone_runtime::Verdict::Fit);
    assert!((sim.worn().body.mass_kg - sim.params().body.mass_kg).abs() < 1e-12);
    let back = sim.state().position - low;
    assert!(
        (back - up * (0.012 * 0.21 / 0.49)).length() < 1e-12,
        "{back}"
    );
    assert_eq!(sim.damage().blades(0), [0.0; 3]);
    assert_eq!(sim.damage().part(Part::Arm, 1), 0.5);
    assert_eq!(sim.damage().part(Part::Motor, 2), 0.4);
    assert!(sim.worn() != sim.params());
    // Le courant est revenu : les moteurs répondent.
    run(&mut sim, 0.3, 300);
    assert!(sim.state().omega.iter().all(|w| *w > 300.0));
}

/// Même choc lent avec une sangle très fragile, puis incassable : au pas de l'éjection, le
/// châssis est au même endroit et tourne pareil. Seul le centre de gravité descend de 5 mm, et
/// sa vitesse devient `v + ω × δ`.
#[test]
fn an_ejection_moves_only_the_centre_of_gravity() {
    let strap = |limits: [f64; 2]| {
        let mut sim = sim_of(Level::Realistic, vacuum(), |p| {
            p.damage.as_mut().unwrap().strap_mps = limits;
        });
        let turn = DQuat::from_rotation_x(0.2);
        let mut s = State::new(sim.params(), DVec3::Z * 0.06, turn);
        s.velocity = DVec3::NEG_Z * 0.8;
        s.set_omega_body(sim.params(), dvec3(0.0, 0.0, 6.0));
        sim.set_state(s);
        sim
    };
    let (mut weak, mut strong) = (strap([0.31, 0.4]), strap([100.0, 200.0]));
    let shift = DVec3::NEG_Z * (0.012 * 0.21 / 0.49);
    for _ in 0..100 {
        let out = weak.advance(&input(0.0));
        strong.advance(&input(0.0));
        let strap = out.damage.iter().flatten().find(|c| c.part == Part::Strap);
        if strap.is_some_and(|c| c.after >= 1.0) {
            let (now, whole) = (weak.state(), strong.state());
            let rate = whole.omega_body(strong.worn());
            assert!(rate.length() > 3.0);
            assert!((now.omega_body(weak.worn()) - rate).length() < 1e-9);
            assert!(now.attitude == whole.attitude);
            let moved = now.position - whole.position - now.attitude * shift;
            assert!(moved.length() < 1e-12, "saut de {moved}");
            let faster = now.velocity - whole.velocity - now.attitude * rate.cross(shift);
            assert!(faster.length() < 1e-12, "vitesse : {faster}");
            let (light, full) = (&weak.worn().body, &strong.worn().body);
            assert!(light.inertia_kg_m2[2][2] < full.inertia_kg_m2[2][2]);
            return;
        }
        assert!(weak.state() == strong.state());
    }
    panic!("batterie restée en place");
}

/// Reprise à chaque pas d'un choc avec hélices en marche, balourd, coups de pale et batterie
/// éjectée : la suite est identique.
#[test]
fn a_realistic_crash_survives_every_checkpoint() {
    let mut sim = sim(Level::Realistic, Environment::default());
    let mut s = State::new(sim.params(), DVec3::Z * 0.25, DQuat::from_rotation_x(1.3));
    s.velocity = dvec3(2.0, 0.0, -18.0);
    s.omega = [1063.0; 4];
    sim.set_state(s);
    sim.wear_blade(0, 1, 0.3);
    let mut points = vec![];
    let mut parts = std::collections::BTreeSet::new();
    for _ in 0..80 {
        points.push(sim.checkpoint());
        let out = run(&mut sim, HOVER, 1);
        parts.extend(out.damage.iter().flatten().map(|c| c.part as u8));
    }
    assert!(parts.len() >= 4, "pièces touchées : {parts:?}");
    let end = sim.checkpoint();
    for (k, point) in points.iter().enumerate() {
        let mut again = self::sim(Level::Off, Environment::default());
        again.restore(point);
        run(&mut again, HOVER, 80 - k);
        assert!(again.checkpoint() == end, "reprise au pas {k}");
    }
}

/// Une pale qui part emporte son moment cinétique : le châssis ne reçoit aucun coup.
#[test]
fn losing_a_blade_does_not_kick_the_frame() {
    let mut sim = sim(Level::Realistic, Environment::default());
    hovering(&mut sim, 20.0);
    let mut s = *sim.state();
    let rate = dvec3(0.3, -0.2, 0.1);
    s.set_omega_body(sim.worn(), rate);
    sim.set_state(s);
    for blade in 0..3 {
        sim.wear_blade(2, blade, 1.0);
        let now = sim.state().omega_body(sim.worn());
        assert!((now - rate).length() < 1e-12, "pale {blade} : {now}");
    }
    assert!(sim.worn().rotors[2].j_kg_m2 < 0.25 * sim.params().rotors[2].j_kg_m2);
}

/// Sans pales, le rotor est cinq fois plus léger : le moteur monte à son régime à vide sans
/// osciller, même à pleine commande.
#[test]
fn a_bare_motor_spins_up_smoothly() {
    let mut sim = sim(Level::Realistic, Environment::default());
    hovering(&mut sim, 50.0);
    lose_propeller(&mut sim, 1);
    let i = input(1.0);
    let (mut last, mut top) = (sim.state().omega[1], 0.0f64);
    // Changements de sens : le régime monte, puis suit la tension de la batterie, que les trois
    // autres moteurs font varier [Mesuré : 12 en 400 pas]. Un calcul instable change de sens
    // presque à chaque pas.
    let (mut turns, mut rising) = (0, true);
    for _ in 0..400 {
        sim.advance(&i);
        let now = sim.state().omega[1];
        assert!(now.is_finite());
        if (now > last) != rising && now != last {
            (turns, rising) = (turns + 1, now > last);
        }
        (last, top) = (now, top.max(now));
    }
    assert!(turns < 40, "{turns} changements de sens");
    // Régime à vide : KV × tension, soit au plus 2 400 tr/min/V × 25,2 V.
    assert!(
        top > 3_000.0 && top < 2_400.0 * 25.2 * std::f64::consts::TAU / 60.0,
        "{top}"
    );
}

fn wall_at(x: f32) -> World {
    use dscol::{Instance, Material, Mesh, Scene};
    let mesh = Mesh {
        vertices: vec![
            [x, -9.0, -1.0],
            [x, 9.0, -1.0],
            [x, 9.0, 19.0],
            [x, -9.0, 19.0],
        ],
        triangles: vec![[0, 2, 1], [0, 3, 2]],
        triangle_materials: vec![0; 2],
    };
    let scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        meshes: vec![mesh],
        instances: vec![Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Scene::default()
    };
    World::from_scene(&scene).unwrap()
}

/// Mur à plat, hélices au régime du stationnaire, commandes fixes. Les pales avant passent
/// l'une après l'autre devant le mur : plus le choc est fort, plus il en part.
#[test]
fn a_wall_takes_the_blades_one_after_the_other() {
    let after = |speed: f64| {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let mut sim = Sim::new(SimConfig {
            params: DroneParams::from_toml(text).unwrap(),
            world: wall_at(1.0),
            env: Environment::default(),
            wind: DVec3::ZERO,
            start: Pose {
                ground: DVec3::ZERO,
                yaw: 0.0,
            },
            seed: 7,
            damage: Level::Realistic,
        });
        sim.advance(&input(0.0));
        // 15 cm avant le mur : le drone n'a pas le temps de s'incliner.
        let mut s = State::new(sim.params(), dvec3(0.72, 0.0, 5.0), DQuat::IDENTITY);
        s.omega = [1063.0; 4];
        s.velocity = DVec3::X * speed;
        s.set_omega_body(sim.params(), DVec3::ZERO);
        sim.set_state(s);
        let start = energy(&sim);
        run(&mut sim, HOVER, 200);
        assert!(energy(&sim) <= start, "{speed} m/s : énergie créée");
        let front: Vec<f64> = [1, 3]
            .iter()
            .flat_map(|r| sim.damage().blades(*r).to_vec())
            .collect();
        let rear: f64 = [0, 2]
            .iter()
            .flat_map(|r| sim.damage().blades(*r).to_vec())
            .sum();
        let lost = front.iter().filter(|x| **x >= 1.0).count();
        println!(
            "DEGATS calcul, mur à {speed} m/s : {lost} pales avant perdues sur 6, {front:.2?}, arrière {rear:.2}, moteurs {:.2} {:.2}",
            sim.damage().part(Part::Motor, 1),
            sim.damage().part(Part::Motor, 3)
        );
        let d = sim.damage();
        let seized = d.part(Part::Motor, 1) >= 1.0 && d.part(Part::Motor, 3) >= 1.0;
        (lost, front.iter().sum::<f64>(), seized)
    };
    let speeds = [2.0, 5.0, 7.0, 10.0, 15.0, 20.0];
    let seen = speeds.map(after);
    // 2 m/s : aucune pale perdue. 5 m/s : une par hélice au moins. 7 et 10 m/s : deux par
    // hélice. Au-delà le moteur se bloque au choc : l'hélice ne tourne plus, une pale seule
    // est devant le mur.
    assert_eq!(seen[0].0, 0);
    assert!(seen[1].0 >= 2);
    assert!(seen[2].0 >= 4 && seen[3].0 >= 4, "{seen:?}");
    assert!(seen[4].2 && seen[5].2, "{seen:?}");
    // Jamais moins de dégâts aux pales quand le choc est plus fort, jusqu'à 10 m/s.
    assert!(seen[..4].windows(2).all(|w| w[0].1 <= w[1].1), "{seen:?}");
}

/// Bras rompu : les fils du moteur partent avec lui [Supposé]. Plus de courant dans ce moteur,
/// qui ralentit au lieu de s'emballer à vide, et la batterie ne paie que les trois autres.
#[test]
fn a_broken_arm_takes_the_motor_wires_with_it() {
    let fly = |broken: bool| {
        let mut sim = sim(Level::Realistic, Environment::default());
        let mut s = State::new(sim.params(), DVec3::Z * 50.0, DQuat::IDENTITY);
        s.omega = [1063.0; 4];
        sim.set_state(s);
        // Même vol jusqu'à la rupture : au pas suivant, seul le courant du moteur diffère.
        run(&mut sim, 0.6, 300);
        let before = sim.state().omega[3];
        if broken {
            sim.wear_part(Part::Arm, 3, 1.0);
        }
        run(&mut sim, 0.6, 1);
        let amps = sim.state().current;
        let mut fastest = 0.0f64;
        for _ in 0..500 {
            run(&mut sim, 0.6, 1);
            fastest = fastest.max(sim.state().omega[3]);
        }
        (before, amps, fastest, sim.state().omega)
    };
    let (_, whole_a, ..) = fly(false);
    let (before, amps, fastest, omega) = fly(true);
    let mut sim = sim(Level::Realistic, Environment::default());
    sim.wear_part(Part::Arm, 3, 1.0);
    let cut = sim.damage().faults().rotors.map(|f| f.cut);
    assert_eq!(cut, [false, false, false, true]);
    assert!(
        fastest <= before,
        "le moteur du bras rompu accélère : {fastest} rad/s"
    );
    assert!(omega[3] < 0.9 * before && omega[0] > 1500.0, "{omega:?}");
    // Trois moteurs au lieu de quatre. Un peu plus des trois quarts : la batterie, moins
    // chargée, tient mieux sa tension et chaque moteur restant tire davantage.
    assert!(
        amps / whole_a > 0.75 && amps / whole_a < 0.82,
        "{amps} A contre {whole_a} A"
    );
}

/// Sol, mur en x = 0, et plafond bas si demandé.
fn room_with_a_wall(ceiling: Option<f32>) -> World {
    use dscol::{Instance, Material, Mesh, Scene};
    let quad = |v: [[f32; 3]; 4]| Mesh {
        vertices: v.to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        triangle_materials: vec![0; 2],
    };
    let flat = |z: f32| {
        quad([
            [-9.0, -9.0, z],
            [9.0, -9.0, z],
            [9.0, 9.0, z],
            [-9.0, 9.0, z],
        ])
    };
    let wall = quad([
        [0.0, -9.0, -1.0],
        [0.0, -9.0, 9.0],
        [0.0, 9.0, 9.0],
        [0.0, 9.0, -1.0],
    ]);
    let mut meshes = vec![flat(0.0), wall];
    meshes.extend(ceiling.map(flat));
    let instances = (0..meshes.len() as u32).map(|mesh| Instance {
        mesh,
        object_id: u64::from(mesh) + 1,
        position: [0.0; 3],
        rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
        scale: 1.0,
    });
    let scene = Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.0,
            friction: 0.8,
        }],
        instances: instances.collect(),
        meshes,
        ..Scene::default()
    };
    World::from_scene(&scene).unwrap()
}

/// Drone sur le dos, au repos, à 5 cm d'un mur.
fn on_its_back_by_the_wall(ceiling: Option<f32>) -> Sim {
    let text =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let mut sim = Sim::new(SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: room_with_a_wall(ceiling),
        env: Environment::default(),
        wind: DVec3::ZERO,
        start: Pose {
            ground: dvec3(-5.0, 0.0, 0.0),
            yaw: 0.0,
        },
        seed: 7,
        damage: Level::Realistic,
    });
    sim.advance(&input(0.0));
    let back = DQuat::from_rotation_x(std::f64::consts::PI);
    sim.set_state(State::new(sim.params(), dvec3(-0.05, 0.0, 0.06), back));
    run(&mut sim, 0.0, 3_000);
    assert!(sim.is_still() && (sim.state().attitude * DVec3::Z).z < -0.9);
    sim
}

/// Contre un mur, le pilote pose son drone à côté : à un mètre au plus, du même côté du mur,
/// jamais au départ.
#[test]
fn by_a_wall_the_drone_is_put_upright_next_to_it() {
    let mut sim = on_its_back_by_the_wall(None);
    let from = sim.state().position;
    // Règle des épreuves chronométrées : sur place ou rien.
    assert_eq!(
        sim.upright_refusal(false),
        Some(drone_runtime::DamageRefused::NoRoom)
    );
    let before = sim.checkpoint();
    assert!(!sim.upright() && sim.checkpoint() == before);
    assert_eq!(sim.upright_refusal(true), None);
    assert!(sim.turn_over());
    run(&mut sim, 0.0, 3_000);
    let s = sim.state();
    assert!((s.attitude * DVec3::Z).z > 0.99);
    let moved = (s.position - from).truncate().length();
    // Au plus près : un quart de mètre suffit ici, pas davantage.
    assert!(moved > 0.05 && moved <= 0.25 + 1e-9, "{moved} m");
    assert!(s.position.x < -0.1, "à travers le mur : {}", s.position);
    assert!(sim.is_still());
}

/// Nulle part où le poser à un mètre à la ronde : refusé, et rien ne bouge. Le retour au
/// départ reste un choix du joueur.
#[test]
fn with_no_room_within_a_metre_nothing_moves() {
    let mut sim = on_its_back_by_the_wall(Some(0.09));
    let before = sim.checkpoint();
    assert_eq!(
        sim.upright_refusal(true),
        Some(drone_runtime::DamageRefused::NoRoom)
    );
    assert!(!sim.turn_over() && !sim.upright());
    assert!(sim.checkpoint() == before);
}

/// En pause, armé ou en mouvement : le geste ne fait rien, et dit pourquoi.
#[test]
fn turning_the_drone_over_is_refused_in_pause_armed_or_moving() {
    use drone_runtime::DamageRefused::{Armed, Moving, Paused, Settling};
    let mut sim = on_its_back_by_the_wall(None);
    sim.set_paused(true);
    assert_eq!(sim.upright_refusal(true), Some(Paused));
    assert!(!sim.turn_over());
    sim.set_paused(false);
    // Tout juste retourné, Betaflight recale son horizon : ce n'est pas une pause.
    assert!(sim.turn_over());
    assert_eq!(sim.phase(), Phase::Respawning);
    assert_eq!(sim.upright_refusal(true), Some(Settling));
    let mut sim = on_its_back_by_the_wall(None);
    sim.advance(&TickInput {
        motors: Some([0.0; 4]),
        rc: Some([
            1500, 1500, 1000, 1500, 2000, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]),
        estimated_tilt: None,
    });
    assert_eq!(sim.upright_refusal(true), Some(Armed));
    let mut falling = sim_of(Level::Realistic, Environment::default(), |_| {});
    falling.set_state(State::new(
        falling.params(),
        DVec3::Z * 5.0,
        DQuat::IDENTITY,
    ));
    run(&mut falling, 0.0, 10);
    assert_eq!(falling.upright_refusal(true), Some(Moving));
}

/// Moteur bloqué en stationnaire, commandes inchangées, sans Betaflight : le rotor donne son
/// moment cinétique au châssis, un coup de lacet de `J·Ω/Izz`, 1,7 rad/s. La suite n'est plus un
/// lacet régulier : le drone bascule, et sa rotation autour de son axe vertical change de signe.
#[test]
fn a_seized_motor_gives_its_spin_to_the_frame() {
    let mut sim = sim(Level::Realistic, Environment::default());
    let mut s = State::new(sim.params(), DVec3::Z * 50.0, DQuat::IDENTITY);
    s.omega = [1063.0; 4];
    sim.set_state(s);
    run(&mut sim, 0.249, 200);
    let p = sim.params().clone();
    let (spin, before) = (sim.state().omega[3], sim.state().omega_body(&p).z);
    sim.wear_part(Part::Motor, 3, 1.0);
    run(&mut sim, 0.249, 1);
    let kick = sim.state().omega_body(sim.worn()).z - before;
    let rotor = &p.rotors[3];
    let expected = rotor.spin * rotor.j_kg_m2 * spin / p.body.inertia_kg_m2[2][2];
    let mut later = vec![];
    for _ in 0..3 {
        run(&mut sim, 0.249, 100);
        later.push(sim.state().omega_body(sim.worn()).z - before);
    }
    println!(
        "LACET moteur bloqué, sans Betaflight : coup {kick:.2} rad/s (calculé {expected:.2}), \
         puis {:.2} à 0,1 s, {:.2} à 0,2 s, {:.2} à 0,3 s",
        later[0], later[1], later[2]
    );
    assert!(
        (kick - expected).abs() < 0.05 * expected.abs(),
        "{kick} contre {expected}"
    );
}

/// Sans obstacle, le drone est retourné là où il est : pas de déplacement inutile.
#[test]
fn in_the_open_the_drone_is_put_upright_where_it_lies() {
    let mut sim = sim(Level::Realistic, Environment::default());
    let back = DQuat::from_rotation_x(std::f64::consts::PI);
    sim.set_state(State::new(sim.params(), dvec3(3.0, -2.0, 0.06), back));
    run(&mut sim, 0.0, 3_000);
    let from = sim.state().position;
    assert!(sim.is_still() && sim.turn_over());
    let moved = (sim.state().position - from).truncate().length();
    assert!(moved < 1e-9, "{moved} m");
    run(&mut sim, 0.0, 3_000);
    let moved = (sim.state().position - from).truncate().length();
    assert!(
        moved < 0.1 && (sim.state().attitude * DVec3::Z).z > 0.99,
        "{moved} m"
    );
}
