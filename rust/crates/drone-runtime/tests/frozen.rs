//! Sans météo, un vol reste identique au bit près d'une version à l'autre.
//!
//! `version.rs` tolère 1e-6 ; ici, aucun écart. L'état physique seul est comparé, sans le bruit des
//! capteurs, qui dépend de la bibliothèque C de la machine.
use drone_core::{Environment, PHYSICS_VERSION, State, World};
use drone_params::DroneParams;
use drone_runtime::*;
use glam::{DVec3, dvec3};

const WORLD_ID: [u8; 32] = [7; 32];
const WORLD: World = World::flat(0.0);
const STEPS: u32 = 900;

/// Version majeure de la physique, puis empreinte de l'état à la fin du vol. Version 1 :
/// `f23242bd77886096991d6da0465049e9`, calculée le 27/12/2026 avec le code d'avant la météo
/// (`main`, a68b8fb). Version 2, le 28/12/2026 : une commande nulle laisse l'hélice en roue
/// libre (l'ESC ne freine plus à l'arrêt), donc ce vol, moteurs coupés à 0,5 s, finit ailleurs.
///
/// Un autre vol est voulu ? Augmenter la version **majeure** (règle dans `drone-core/src/lib.rs`),
/// puis lancer `cargo test -p drone-runtime --test frozen` et recopier ici ce qu'il affiche. Un
/// ajout neutre ne change pas l'empreinte.
const FROZEN: (&str, &str) = ("2", "59755a4f4411d841e035bf7467e3ebee");

fn config() -> SimConfig {
    let text = include_str!("../../drone-core/tests/reference.toml");
    SimConfig {
        params: DroneParams::from_toml(text).unwrap(),
        world: WORLD,
        env: Environment::default(),
        wind: dvec3(1.0, 0.3, 0.0),
        start: Pose {
            ground: DVec3::ZERO,
            yaw: 0.0,
        },
        seed: 9,
        damage: Level::Simplified,
    }
}

/// Décollage de travers, puis moteurs coupés et retour au sol.
fn input(k: u32) -> TickInput {
    let motors = match k {
        0..500 => [0.5, 0.52, 0.5, 0.51],
        _ => [0.0; 4],
    };
    TickInput {
        motors: k.is_multiple_of(10).then_some(motors),
        rc: Some([1000; 16]),
        estimated_tilt: None,
    }
}

fn fingerprint(s: &State) -> String {
    let mut h = blake3::Hasher::new();
    for x in (s.position.to_array().iter())
        .chain(&s.velocity.to_array())
        .chain(&s.attitude.to_array())
        .chain(&s.angular_momentum.to_array())
        .chain(&s.omega)
    {
        h.update(&x.to_bits().to_le_bytes());
    }
    h.finalize().to_hex()[..32].into()
}

fn check(s: &State) {
    let major = PHYSICS_VERSION.split('.').next().unwrap();
    assert_eq!(
        (major, fingerprint(s).as_str()),
        FROZEN,
        "le vol sans météo a changé : lire FROZEN"
    );
}

#[test]
fn a_flight_without_weather_is_frozen() {
    let mut sim = Sim::new(config());
    let mut highest = 0.0_f64;
    for k in 0..STEPS {
        sim.advance(&input(k));
        highest = highest.max(sim.state().position.z);
    }
    let s = sim.state();
    // L'essai vaut quelque chose : le drone a volé, dérivé et tourné.
    assert!(
        highest > 0.3 && s.position.x != 0.0 && s.attitude.w < 0.999,
        "{highest} {s:?}"
    );
    check(s);
}

/// Journal écrit avant la météo, le même vol : il se lit toujours. Rejoué par la physique
/// d'aujourd'hui, il redonne le vol d'aujourd'hui, et non celui de la version 1.
#[test]
fn an_old_journal_still_replays() {
    let bytes = include_bytes!("avant-meteo.dsvol");
    let mut replay = Replay::new(bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end().unwrap(), u64::from(STEPS));
    assert_eq!(replay.sim().laser(), &[0; 4]);
    assert!(replay.sim().weather().is_none());
    check(replay.sim().state());
}

/// Journal de `main` avant la réunion avec la météo (85f74bf), réglage réaliste : son point de
/// reprise a 256 mots et décrit un drone déjà cassé. Il se relit en entier, usure comprise.
#[test]
fn a_shorter_checkpoint_still_restores_a_broken_drone() {
    let bytes = include_bytes!("point-de-256-mots.dsvol");
    let mut replay = Replay::new(bytes, WORLD, WORLD_ID).unwrap();
    assert_eq!(replay.run_to_end(), Ok(u64::from(STEPS)));
    let sim = replay.sim();
    assert_eq!(sim.config().damage, Level::Realistic);
    assert_eq!(sim.weather_steps(), 0);
    let left: [f64; 4] = std::array::from_fn(|r| sim.damage().thrust_left(r));
    assert_eq!(left, [0.0, 0.0, 0.0, 0.014397074284933217]);
    // Écrit par 85f74bf. Tolérance de `version.rs` : le balourd passe par sinus et cosinus.
    let s = sim.state();
    let place = dvec3(0.35176368142174574, 0.1628449461354789, 0.13099070706269939);
    let speed = dvec3(
        0.24320995241859866,
        -0.17610067971622714,
        -0.1538166170351988,
    );
    assert!((s.position - place).length() < 1e-6, "{s:?}");
    assert!((s.velocity - speed).length() < 1e-6, "{s:?}");
}
