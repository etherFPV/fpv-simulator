//! Un vol entier, avec décor et dégâts, ne change pas sans que `PHYSICS_VERSION` le dise.
//!
//! Complète `drone-core/tests/version.rs`, qui ne voit ni les matières, ni `drone-damage`, ni
//! l'ordre des calculs de [`Sim`]. Même fiche figée.
use drone_core::{Environment, State, World};
use drone_params::DroneParams;
use drone_runtime::{Level, Pose, Sim, SimConfig, TickInput};
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::FRAC_PI_2;

/// Un sol de 40 m, qui glisse et rebondit autrement que le sol plan par défaut.
fn world() -> World {
    let scene = dscol::Scene {
        materials: vec![dscol::Material {
            id: 0,
            restitution: 0.45,
            friction: 0.35,
        }],
        meshes: vec![dscol::Mesh {
            vertices: vec![
                [-20.0, -20.0, 0.0],
                [20.0, -20.0, 0.0],
                [20.0, 20.0, 0.0],
                [-20.0, 20.0, 0.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            triangle_materials: vec![0, 0],
        }],
        instances: vec![dscol::Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1.0,
        }],
        ..Default::default()
    };
    World::from_scene(&scene).unwrap()
}

fn run(sim: &mut Sim, command: f32, steps: usize) -> [f64; 3] {
    let input = TickInput {
        motors: Some([command; 4]),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    };
    let last = (0..steps).map(|_| sim.advance(&input)).last();
    last.unwrap().fdm.gyro
}

/// Tombe sur la tranche, en glissant, hélices en marche : le moment où un dégât agit compte.
fn fall(sim: &mut Sim, roll: f64, speed: f64) {
    let turn = DQuat::from_rotation_x(roll);
    // Hauteur choisie pour que le dernier choc tombe au début d'un pas, pas à sa fin.
    let mut s = State::new(sim.params(), dvec3(0.0, 0.0, 0.401), turn);
    s.velocity = dvec3(1.5, 0.0, -speed);
    s.omega = [1000.0; 4];
    sim.set_state(s);
    run(sim, 0.2, 200);
}

#[test]
fn a_crash_then_a_flight_with_broken_propellers_never_changes() {
    let mut sim = Sim::new(SimConfig {
        params: DroneParams::from_toml(include_str!("../../drone-core/tests/reference.toml"))
            .unwrap(),
        world: world(),
        env: Environment::default(),
        wind: dvec3(1.0, -0.5, 0.2),
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 42,
        damage: Level::Simplified,
    });
    // Deux hélices jusqu'au plancher de poussée, puis les deux autres à peine touchées.
    for _ in 0..3 {
        fall(&mut sim, FRAC_PI_2, 10.0);
    }
    fall(&mut sim, -FRAC_PI_2, 3.0);
    let left: [f64; 4] = std::array::from_fn(|r| sim.damage().thrust_left(r));
    let slide = sim.state().position;
    // Vol : la poussée perdue compte.
    let mut s = State::new(sim.params(), DVec3::Z * 2.0, DQuat::IDENTITY);
    s.omega = [1500.0; 4];
    sim.set_state(s);
    let gyro = run(&mut sim, 0.4, 150);
    let s = sim.state();
    let now = [
        left.to_vec(),
        slide.to_array().to_vec(),
        s.position.to_array().to_vec(),
        s.velocity.to_array().to_vec(),
        s.attitude.to_array().to_vec(),
        s.omega.to_vec(),
        gyro.to_vec(),
    ];
    // Physique 2.0.0 (28/12/2026) : le coup de pale arrête au plus la pale contre l'obstacle,
    // et une commande nulle laisse l'hélice en roue libre.
    let version_2 = [
        vec![0.45, 0.45, 0.9704882197294488, 0.880581946041556],
        vec![
            0.22775885976784568,
            -0.0855839558994903,
            0.17156910842900472,
        ],
        vec![
            0.010906069518316908,
            -0.05097305506994508,
            2.044250086793126,
        ],
        vec![
            0.20230798324132335,
            -1.1746651008931566,
            0.19245117158034636,
        ],
        vec![
            0.7749470176896313,
            0.10829271705460423,
            -0.026137680717255616,
            0.6221307168542642,
        ],
        vec![
            1751.8040656231033,
            1751.552106263863,
            1619.138280891425,
            1638.6813152530476,
        ],
        vec![22.694323011462725, 2.696429521136443, -0.9386810554404094],
    ];
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    for (a, b) in now.iter().zip(&version_2) {
        let gap: Vec<_> = a.iter().zip(b).map(|(x, y)| x - y).collect();
        assert!(
            a.len() == b.len() && norm(&gap) <= 1e-6 * norm(b).max(1.0),
            "le vol a changé : si c'est voulu, augmenter PHYSICS_VERSION (règle dans \
             drone-core/src/lib.rs), puis écrire ici ces valeurs :\n{now:?}"
        );
    }
}
