//! Retournements de la poussée plus brefs que le drone ne peut tourner.
use crate::line::{Line, Point};
use crate::rules::PIVOT_S;
use glam::DVec3;

/// Un instant du tracé, et la force par kilo que le drone doit y donner, sans traînée.
pub(crate) struct Moment {
    pub time_s: f64,
    pub at: DVec3,
    force: DVec3,
}

/// L'arrivée, un tour, puis de quoi finir un retournement commencé à la fin du tour.
pub(crate) fn moments(line: &Line, gravity: f64) -> Vec<Moment> {
    let mut all = vec![];
    let mut begin = 0.0;
    let mut add = |points: &[Point], until: f64| {
        for w in points.windows(2).take_while(|w| w[0].time_s <= until) {
            let (a, b) = (&w[0], &w[1]);
            let gap = (b.along_m - a.along_m).max(1e-9);
            let gain = (b.speed_mps * b.speed_mps - a.speed_mps * a.speed_mps) / (2.0 * gap);
            all.push(Moment {
                time_s: begin + a.time_s,
                at: a.position_m,
                force: a.curvature * a.speed_mps * a.speed_mps
                    + a.direction * gain
                    + DVec3::Z * gravity,
            });
        }
        begin += points.last().map_or(0.0, |p| p.time_s);
    };
    add(&line.approach, f64::INFINITY);
    add(&line.points, f64::INFINITY);
    add(&line.points, 4.0 * PIVOT_S);
    all
}

/// Depuis le premier instant : rang où la force demandée s'oppose à sa direction de départ, si
/// elle le fait puis en revient chaque fois en moins d'un pivot, et dérive en mètres d'un drone
/// qui couperait les gaz pendant ce temps.
pub(crate) fn reversal(path: &[Moment]) -> Option<(usize, f64)> {
    let first = path.first()?;
    let along = |m: &Moment| m.force.dot(first.force);
    let within = |from: usize| {
        let end = path[from].time_s + PIVOT_S;
        move |m: &&Moment| m.time_s < end
    };
    let start = path
        .iter()
        .take_while(within(0))
        .position(|m| along(m) < 0.0)?;
    let rest = &path[start..];
    rest.iter()
        .take_while(within(start))
        .position(|m| along(m) >= 0.0)?;
    let toward = first.force.normalize();
    let (mut speed, mut drift) = (0.0, 0.0);
    for w in rest.windows(2).take_while(|w| within(start)(&&w[0])) {
        let step = w[1].time_s - w[0].time_s;
        speed += (-w[0].force.dot(toward)).max(0.0) * step;
        drift += speed * step;
    }
    Some((start, drift))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Poussée vers le haut, puis `force` pendant `lasts` secondes, puis de nouveau vers le haut.
    fn turned(force: DVec3, lasts: f64) -> Option<(usize, f64)> {
        let path: Vec<_> = (0..1000)
            .map(|k| {
                let time_s = f64::from(k) * 1e-3;
                let away = time_s > 0.1 && time_s <= 0.1 + lasts;
                Moment {
                    time_s,
                    at: DVec3::ZERO,
                    force: if away { force } else { DVec3::Z * 9.8 },
                }
            })
            .collect();
        reversal(&path)
    }

    /// 0,3 s à 4,9 m/s², puis 0,08 s à la vitesse acquise : 0,2205 + 0,1176 m.
    #[test]
    fn a_brief_reversal_drifts() {
        let (start, drift) = turned(DVec3::Z * -4.9, 0.3).unwrap();
        assert_eq!(start, 101);
        assert!((drift - 0.338).abs() < 0.002, "{drift}");
    }

    #[test]
    fn a_reversal_long_enough_or_too_slight_is_nothing() {
        assert!(turned(DVec3::Z * -4.9, 0.36).is_some());
        assert!(turned(DVec3::Z * -4.9, 0.40).is_none());
        // Presque à plat : la poussée peut encore aider.
        assert!(turned(DVec3::new(9.0, 0.0, 0.1), 0.3).is_none());
        assert!(turned(DVec3::new(9.0, 0.0, -0.1), 0.3).is_some());
    }
}
