use drone_profile::Ghost;
use glam::{DQuat, DVec3};

/// Cercle à 40 m/s et 80 m/s², loin du départ, en vrille à 1 000 °/s.
fn flight(t: f64) -> (DVec3, DQuat) {
    let (radius, turn) = (20.0, 2.0 * t);
    let position = DVec3::new(300.0 + radius * turn.cos(), radius * turn.sin(), 5.0);
    let axis = DVec3::new(1.0, 2.0, 3.0).normalize();
    (
        position,
        DQuat::from_axis_angle(axis, 1000f64.to_radians() * t),
    )
}

#[test]
fn ghost_within_one_centimetre() {
    // La ligne est passée au milieu d'un pas : la première pose arrive 7,3 ms plus tard. La
    // boucle peut donner toutes ses poses : une sur dix est gardée.
    let [ten, all] = [10_000_000, 1_000_000].map(|every_ns| {
        let mut ghost = Ghost::default();
        for ns in (7_300_123u64..10_000_000_000).step_by(every_ns) {
            let (p, q) = flight(ns as f64 * 1e-9);
            ghost.push(ns, p, q);
        }
        // Ligne de départ comprise : premier instant à 0.
        for k in 0..1_000u64 {
            let ns = k * 9_991_237;
            let (p, q) = flight(ns as f64 * 1e-9);
            let (seen, turned) = ghost.at(ns).expect("instant du tour");
            let gap = seen.distance(p);
            assert!(gap < 0.01, "{gap} m à {ns} ns");
            let angle = turned.angle_between(q).to_degrees();
            assert!(angle < 0.5, "{angle}° à {ns} ns");
        }
        assert!(ghost.at(10_050_000_000).is_none());
        ghost
    });
    assert!(ten == all, "poses en trop");
}

#[test]
fn too_short_or_impossible_shows_nothing() {
    let mut ghost = Ghost::default();
    assert!(ghost.at(0).is_none());
    ghost.push(0, DVec3::ZERO, DQuat::IDENTITY);
    ghost.push(10_000_000, DVec3::NAN, DQuat::IDENTITY);
    ghost.push(
        10_000_000,
        DVec3::ZERO,
        DQuat::from_xyzw(0.0, 0.0, 0.0, 0.0),
    );
    assert!(ghost.at(0).is_none());
}
