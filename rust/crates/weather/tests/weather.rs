//! Le vent assemblé : bornes, mouvement du champ, cohérence entre hélices.
use glam::{DVec3, dvec3};
use weather::*;

/// Vent de l'ouest : il souffle vers +x.
fn setup(wind_mps: f64, gust_mps: f64, seed: u64) -> Setup {
    Setup {
        scenario: Scenario {
            id: "essai".into(),
            seed: 48213,
            turbulence_height_m: 3.0,
            sun: Sun {
                elevation_deg: 35.0,
                azimuth_deg: 150.0,
            },
            wind_mps,
            wind_from_deg: 270.0,
            gust_mps,
            gust_interval_s: 20.0,
            gust_length_m: 40.0,
            turbulence: 1.0,
            roughness_m: 0.03,
            air: None,
            visibility_m: 20_000.0,
            cloud_cover: 0.2,
        },
        seed,
        shelter: 0.0,
        ground_z_m: 0.0,
    }
}

fn weather(wind_mps: f64, gust_mps: f64, seed: u64) -> Weather {
    Weather::new(setup(wind_mps, gust_mps, seed)).unwrap()
}

/// Suite de nombres entre 0 et 1, de qualité suffisante pour choisir des points.
fn numbers() -> impl FnMut() -> f64 {
    let mut seed = 1u64;
    move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn calm_is_exactly_zero() {
    let mut closed = setup(10.0, 12.0, 1);
    closed.shelter = 1.0;
    let zero = DVec3::ZERO.to_array().map(f64::to_bits);
    for w in [weather(0.0, 0.0, 1), Weather::new(closed).unwrap()] {
        assert!(w.is_calm());
        let got = w.wind(1234, dvec3(-3.0, 4.0, 2.0));
        assert_eq!(got.to_array().map(f64::to_bits), zero);
    }
    assert!(!weather(1.0, 1.0, 1).is_calm());
}

#[test]
fn shelter_and_start_height() {
    let at = dvec3(5.0, 6.0, 4.0);
    let open = weather(6.0, 9.0, 3).wind(500, at);
    let mut s = setup(6.0, 9.0, 3);
    (s.shelter, s.ground_z_m) = (0.75, 100.0);
    let got = Weather::new(s).unwrap().wind(500, at + 100.0 * DVec3::Z);
    assert!((got - 0.25 * open).length() < 1e-12);
    for (shelter, ground, name) in [
        (1.1, 0.0, "shelter"),
        (f64::NAN, 0.0, "shelter"),
        (0.0, f64::INFINITY, "ground_z_m"),
    ] {
        let mut s = setup(6.0, 9.0, 3);
        (s.shelter, s.ground_z_m) = (shelter, ground);
        assert_eq!(Weather::new(s).err(), Some(ScenarioError::Range(name)));
    }
    // Un scénario jamais lu depuis un texte est contrôlé aussi.
    assert!(Weather::new(setup(16.0, 16.0, 3)).is_err());
}

#[test]
fn never_above_25() {
    let mut u = numbers();
    let mut reached = 0;
    for seed in 0..100 {
        let w = weather(13.0, 18.0, seed);
        for _ in 0..1_000 {
            let across = 10_000.0 * dvec3(u() - 0.5, u() - 0.5, 0.0);
            let speed = w
                .wind((3.6e6 * u()) as u64, across + 500.0 * u() * DVec3::Z)
                .length();
            assert!(speed <= MAX_WIND_MPS + 1e-9, "{speed}");
            reached += u32::from(speed > MAX_WIND_MPS - 1e-9);
        }
    }
    assert!(reached > 0);
}

#[test]
fn field_moves_with_the_wind() {
    let w = weather(6.0, 6.0, 5);
    let at = dvec3(12.0, -7.0, 10.0);
    for minutes in [10u32, 600] {
        let t = f64::from(minutes) * 60.0;
        let now = w.wind(u64::from(minutes) * 60_000, at);
        let gap = now - w.wind(0, at - 6.0 * t * DVec3::X);
        assert!(gap.length() < 1e-9, "{minutes} min : {gap}");
    }
}

/// Sans turbulence : du vent seul à la rafale entière, les deux plus faibles près du sol.
#[test]
fn a_gust_adds_its_strength_along_the_wind() {
    let mut s = setup(6.0, 9.0, 48213);
    s.scenario.turbulence = 0.0;
    let w = Weather::new(s).unwrap();
    for (height, part) in [(10.0, 1.0), (3.0, 0.7927451938550316)] {
        let (mut low, mut high) = (f64::MAX, 0.0f64);
        // Deux espacements entiers, soit deux rafales.
        for k in 0..40_000 {
            let v = w.wind(k, height * DVec3::Z);
            assert!(v.y.abs() < 1e-12 && v.z == 0.0);
            (low, high) = (low.min(v.x), high.max(v.x));
        }
        let ok = (low - 6.0 * part).abs() < 1e-9 && (high - 9.0 * part).abs() < 1e-6;
        assert!(ok, "{height} m : {low} {high}");
    }
}

/// Écart efficace entre deux moyeux d'un drone immobile, pendant la minute qui suit `start`.
fn hub_gap(start: u64) -> f64 {
    let mut sum = 0.0;
    for seed in 0..100 {
        let w = weather(6.0, 6.0, seed);
        for k in 0..600 {
            let at = dvec3(0.0, 0.0, 3.0);
            let step = start + k * 100;
            sum += (w.wind(step, at) - w.wind(step, at + 0.156 * DVec3::X)).length_squared();
        }
    }
    (sum / 6e4).sqrt()
}

#[test]
fn hubs_stay_coherent_after_ten_minutes() {
    let (first, tenth) = (hub_gap(0), hub_gap(600_000));
    assert!(first > 0.05, "{first}");
    assert!((tenth / first - 1.0).abs() < 0.15, "{first} {tenth}");
}

#[test]
fn smooth_from_step_to_step() {
    for seed in 0..20 {
        let w = weather(6.0, 9.0, seed);
        let mut before = w.wind(0, DVec3::ZERO);
        for step in 1..60_000 {
            let now = w.wind(step, DVec3::ZERO);
            assert!((now - before).length() < 0.05, "graine {seed}, pas {step}");
            before = now;
        }
    }
}

/// Le vent d'une graine ne change jamais : un vol enregistré doit se rejouer.
#[test]
fn golden_wind() {
    let w = weather(6.0, 9.0, 48213);
    let got = [
        (0, dvec3(0.0, 0.0, 1.0)),
        (1_234, dvec3(0.078, -0.078, 3.0)),
        (60_000, dvec3(-40.0, 25.0, 12.0)),
        (600_000, dvec3(300.0, -200.0, 50.0)),
        (3_600_000, dvec3(0.0, 1_000.0, 400.0)),
    ]
    .map(|(step, at)| w.wind(step, at).to_array());
    let written = [
        [3.504959644543024, 0.09979483152280157, 1.0729100895234143],
        [4.180172966109991, -1.2662967075403593, 0.4298619037440814],
        [9.331826712512736, 0.6263814039792943, -0.13552377279409178],
        [11.796480357832404, 1.0181604013326604, 0.29918577995565476],
        [10.173877661751563, 0.4623330598916533, -0.25227584334346764],
    ];
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1.0);
    assert!(
        got.as_flattened()
            .iter()
            .zip(written.as_flattened())
            .all(|(a, b)| same(*a, *b)),
        "le vent a changé : si c'est voulu, augmenter PHYSICS_VERSION (drone-core/src/lib.rs), \
         puis écrire ici ces valeurs :\n{got:?}"
    );
}

/// Venteux, vent oblique, à hauteur de portique puis très haut : vent moyen, puis écarts types le
/// long du vent, de travers et vertical.
#[test]
fn many_seeds_give_the_expected_mean_and_spread() {
    for (height, speed, expected) in [
        (3.0, 4.75647116313019, [0.9853, 0.7921, 0.5157]),
        (300.0, 9.513, [0.7941, 0.6860, 0.4466]),
    ] {
        let winds: Vec<_> = (0..2_000)
            .map(|seed| {
                let mut s = setup(6.0, 6.0, seed);
                s.scenario.wind_from_deg = 240.0;
                // Repère du vent : le long, à gauche, en haut.
                let (along, left) = (
                    dvec3(0.75f64.sqrt(), 0.5, 0.0),
                    dvec3(-0.5, 0.75f64.sqrt(), 0.0),
                );
                let w = Weather::new(s).unwrap().wind(0, height * DVec3::Z);
                dvec3(w.dot(along), w.dot(left), w.z)
            })
            .collect();
        let mean = winds.iter().sum::<DVec3>() / 2e3;
        // Quatre erreurs types au plus.
        assert!(
            (mean - speed * DVec3::X).length() < 0.1,
            "{height} m : {mean}"
        );
        let average =
            |f: &dyn Fn(DVec3) -> f64| winds.iter().map(|w| f(w - mean)).sum::<f64>() / 2e3;
        let spread = [0, 1, 2].map(|i| average(&|w| w[i] * w[i]).sqrt());
        for (got, expected) in spread.into_iter().zip(expected) {
            assert!(
                (got / expected - 1.0).abs() < 0.05,
                "{height} m : {spread:?}"
            );
        }
        // Tirages séparés : aucun lien entre les trois axes.
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let link = average(&|w| w[i] * w[j]) / (spread[i] * spread[j]);
            assert!(link.abs() < 0.1, "{height} m, axes {i} et {j} : {link}");
        }
    }
}
