//! Le vol et le contrôle des cartes voient le même décor.
use drone_core::World;
use glam::{DVec3, dvec3};
use map_check::Space;
use map_core::{Document, Quality, build};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

#[test]
fn the_flight_and_the_map_check_see_the_same_distance() {
    let text = include_str!("../../../../maps/base/bando.json");
    let document = Document::from_json(text).unwrap();
    let built = build(&document, Quality::Final).unwrap();
    let (space, world) = (
        Space::new(&document, &built),
        World::from_scene(&built.scene).unwrap(),
    );
    let mut rng = ChaCha8Rng::seed_from_u64(7);
    let mut draw = || f64::from(rng.next_u32()) / f64::from(u32::MAX);
    let [low, high] = space.bounds();
    let high = high.with_z(high.z.min(low.z + 15.0));
    let mut place = || low + (high - low) * dvec3(draw(), draw(), draw());
    let (mut hits, mut wrong) = (0, vec![]);
    for _ in 0..10_000 {
        let (from, to): (DVec3, DVec3) = (place(), place());
        let far = from.distance(to);
        let expected = space.ray(from, (to - from) / far, far).map(|h| h.distance);
        let seen = world.ray(from, to);
        hits += u32::from(seen.is_some());
        let same = match (seen, expected) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            (None, None) => true,
            // Un obstacle juste au bout du trait.
            (Some(a), None) | (None, Some(a)) => far - a < 1e-3,
        };
        if !same {
            wrong.push((from, to, seen, expected));
        }
    }
    assert!((1_000..9_900).contains(&hits), "{hits} touchés");
    assert!(wrong.is_empty(), "{} : {:?}", wrong.len(), wrong[0]);
}
