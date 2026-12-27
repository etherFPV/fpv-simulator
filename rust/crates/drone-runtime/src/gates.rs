//! Passage des portiques, contrôlé à chaque pas : à 60 images/s, l'affichage en manquerait.
use drone_course::{Crossing, Gate};
use glam::DVec3;

/// Au-delà, en un pas, le drone a été téléporté.
const JUMP_M: f64 = 1.0;

pub(crate) struct GateWatch {
    gates: Vec<Gate>,
    /// Position du pas précédent, s'il était en vol.
    last: Option<DVec3>,
}

impl GateWatch {
    pub fn new(gates: Vec<Gate>) -> Self {
        Self { gates, last: None }
    }

    /// Rang et sens des portiques franchis par ce pas. `None` : pas en vol.
    pub fn step(&mut self, position: Option<DVec3>) -> impl Iterator<Item = (usize, Crossing)> {
        let last = std::mem::replace(&mut self.last, position);
        let path = last
            .zip(position)
            .filter(|(a, b)| a.distance_squared(*b) < JUMP_M * JUMP_M);
        self.gates.iter().enumerate().filter_map(move |(i, g)| {
            let (a, b) = path?;
            Some((i, g.crossed(a.to_array(), b.to_array())?))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drone_course::GateKind;
    use glam::dvec3;

    fn watch() -> GateWatch {
        GateWatch::new(vec![Gate {
            id: "a".into(),
            kind: GateKind::Gate,
            center_m: [0.0, 0.0, 1.0],
            azimuth_deg: 0.0,
            tilt_deg: 0.0,
            width_m: 2.0,
            height_m: 2.0,
            side: None,
        }])
    }

    #[test]
    fn a_pass_is_seen_once_with_its_direction() {
        let mut w = watch();
        let mut seen = Vec::new();
        for k in -5..=5 {
            seen.extend(w.step(Some(dvec3(f64::from(k) * 0.08, 0.0, 1.0))));
        }
        assert_eq!(seen.len(), 1);
        assert!(seen[0].0 == 0 && seen[0].1.forward);
        assert!(
            !w.step(Some(dvec3(-0.1, 0.0, 1.0)))
                .next()
                .unwrap()
                .1
                .forward
        );
    }

    #[test]
    fn respawning_or_jumping_through_a_gate_does_not_count() {
        let mut w = watch();
        assert_eq!(w.step(Some(dvec3(-0.1, 0.0, 1.0))).count(), 0);
        assert_eq!(w.step(None).count(), 0);
        assert_eq!(w.step(Some(dvec3(0.1, 0.0, 1.0))).count(), 0);
        assert_eq!(w.step(Some(dvec3(-5.0, 0.0, 1.0))).count(), 0);
    }
}
