//! Turbulence : échelles et intensités de Dryden à basse altitude (MIL-F-8785C, 3.7.3.4).
const FOOT_M: f64 = 0.3048;

/// Hauteur où la norme lit le vent qui fixe l'intensité : 20 pieds.
pub(crate) const INTENSITY_M: f64 = 20.0 * FOOT_M;

/// Échelles Lu et Lw, en mètres, puis σu/σw. La norme ne vaut que de 10 à 1 000 pieds.
pub(crate) fn dryden(height_m: f64) -> (f64, f64, f64) {
    let feet = (height_m / FOOT_M).clamp(10.0, 1000.0);
    let base = 0.177 + 0.000823 * feet;
    (
        feet / base.powf(1.2) * FOOT_M,
        feet * FOOT_M,
        base.powf(-0.4),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dryden_values() {
        for (height, expected) in [
            (3.0, [23.05480061160221, 3.048, 1.9629781673305167]),
            (10.0, [67.365951224315, 10.0, 1.888629702262482]),
            (400.0, [304.8, 304.8, 1.0]),
        ] {
            let (lu, lw, ratio) = dryden(height);
            for (got, expected) in [lu, lw, ratio].into_iter().zip(expected) {
                assert!((got / expected - 1.0).abs() < 1e-9, "{height} m : {got}");
            }
        }
        assert_eq!(dryden(400.0), dryden(304.8));
    }
}
