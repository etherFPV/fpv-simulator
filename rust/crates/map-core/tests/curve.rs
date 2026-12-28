//! La ligne de vol passe par chaque portique, dans son axe et dans le bon sens.
use glam::DVec3;
use map_core::curve::{Dot, axes, ends, first, nodes, trace};
use map_core::{Document, Quality, build};

/// Marge de 0,8 m, rayon de 0,18 m et 0,2 m de large : un 5 pouces [supposé].
const OFF_M: f64 = 1.18;

#[test]
fn the_line_crosses_every_gate_along_its_axis() {
    let mut crossed = [0, 0];
    for text in [
        include_str!("../../../../maps/tests/bando.json"),
        include_str!("../../../../maps/interieur/maison.json"),
    ] {
        let d = Document::from_json(text).unwrap();
        let b = build(&d, Quality::Final).unwrap();
        let nodes = nodes(&d.course.passes, &b.course.gates, &b.waypoints, OFF_M);
        assert_eq!(nodes.len(), d.course.passes.len());
        let ends = ends(&nodes);
        let mut dots: Vec<Dot> = vec![first(&ends[0])];
        for (i, pass) in d.course.passes.iter().enumerate() {
            let here = dots[dots.len() - 1];
            if let Some(gate) = b.course.gate(&pass.element) {
                let center = DVec3::from_array(gate.center_m);
                assert!(here.position_m.distance(center) < 1e-9, "{}", gate.id);
                let [ahead, _] = axes(gate.azimuth_deg, gate.tilt_deg);
                let back = pass.direction == map_core::PassDirection::Backward;
                let way = if back { -ahead } else { ahead };
                assert!(here.direction.dot(way) > 1.0 - 1e-9, "{}", gate.id);
                crossed[usize::from(back)] += 1;
            }
            trace(&ends[i], &ends[(i + 1) % ends.len()], 0.09, &mut dots);
        }
        // Le tour se referme, sans saut.
        let last = dots[dots.len() - 1];
        assert!(last.position_m.distance(dots[0].position_m) < 1e-9);
        for w in dots.windows(2) {
            assert!(w[0].position_m.distance(w[1].position_m) < 0.2);
        }
    }
    assert!(crossed.iter().all(|n| *n > 0), "{crossed:?}");
}
