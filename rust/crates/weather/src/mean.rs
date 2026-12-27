/// Hauteur où les vents d'un scénario sont donnés.
pub(crate) const REFERENCE_M: f64 = 10.0;
/// En dessous, le vent ne change plus.
pub(crate) const LOWEST_M: f64 = 1.0;

/// Vent moyen à cette hauteur, divisé par celui à 10 m. Nul sous la rugosité.
pub(crate) fn profile(height_m: f64, roughness_m: f64) -> f64 {
    let height = height_m.max(LOWEST_M);
    if height <= roughness_m {
        return 0.0;
    }
    (height / roughness_m).ln() / (REFERENCE_M / roughness_m).ln()
}

/// Vitesse de frottement au sol, en air neutre, pour ce vent à 10 m.
pub(crate) fn friction(wind_mps: f64, roughness_m: f64) -> f64 {
    const KARMAN: f64 = 0.4;
    KARMAN * wind_mps / (REFERENCE_M / roughness_m).ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_values() {
        for (height, expected) in [
            (0.2, 0.6036274030724842),
            (1.0, 0.6036274030724842),
            (3.0, 0.7927451938550316),
            (6.096, 0.9147977119112117),
            (30.0, 1.1891177907825472),
        ] {
            let got = profile(height, 0.03);
            assert!((got - expected).abs() < 1e-12, "{height} m : {got}");
        }
        assert_eq!(profile(10.0, 0.03), 1.0);
        assert_eq!(profile(1.0, 2.0), 0.0);
    }
}
