//! Au-dessus de 7 m, un tronc solide arrête le drone ; sans l'option, il passe.
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3};
use map_core::{Document, Quality, build};
use serde_json::{Value, json};

/// Le drone lancé à 10 m/s vers l'axe d'un arbre, 8 m au-dessus de son pied : jusqu'où il va.
fn beyond(solid: &str) -> Vec<f64> {
    let text = include_str!("../../../../maps/tests/petit-bois.json");
    let mut d: Value = serde_json::from_str(text).unwrap();
    let layers = d["layers"].as_array_mut().unwrap();
    let wood = layers.iter_mut().find(|l| l["gen"] == "vegetation.forest");
    wood.unwrap()["params"]["solid_branches"] = json!(solid);
    let b = build(
        &Document::from_json(&d.to_string()).unwrap(),
        Quality::Final,
    )
    .unwrap();
    let world = World::from_scene(&b.scene).unwrap();
    let p = DroneParams::from_toml(include_str!(
        "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap();
    let still = Inputs {
        motor_cmd: [0.0; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    };
    let trunks = b.scene.instances.iter().filter(|i| {
        let key = &b.objects[&i.object_id];
        key.matches('/').count() == 2 && !key.contains("/couche/")
    });
    let throw = |foot: [f64; 3]| {
        let axis = DVec3::from_array(foot) + DVec3::Z * 8.0;
        let from = axis - DVec3::X * 1.0 + DVec3::Z * 0.1;
        // Un autre arbre à cet endroit fausserait l'essai.
        world.is_clear(from, 0.3).then(|| {
            let mut s = State::new(&p, from, DQuat::IDENTITY);
            s.velocity = DVec3::X * 10.0;
            let mut most = f64::NEG_INFINITY;
            for _ in 0..(0.2 / SUBSTEP_S) as usize {
                step(&mut s, &p, &still, &world, SUBSTEP_S);
                most = most.max(s.position.x - axis.x);
            }
            most
        })
    };
    trunks.filter_map(|i| throw(i.position)).collect()
}

#[test]
fn a_solid_trunk_stops_the_drone_above_seven_metres() {
    let (image, solid) = (beyond("none"), beyond("trunk"));
    assert!(
        image.len() > 15 && solid.len() > 15,
        "{} {}",
        image.len(),
        solid.len()
    );
    assert!(image.iter().all(|x| *x > 0.5), "{image:?}");
    // La moitié du drone reste devant l'axe.
    assert!(solid.iter().all(|x| *x < 0.0), "{solid:?}");
}
