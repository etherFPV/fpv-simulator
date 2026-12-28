//! Un scénario se lit, s'écrit et refuse tout ce qui est impossible.
use weather::*;

const TEXT: &str = r#"
schema = 1
turbulence_height_m = 3.0
id = "brise"
seed = 48213
mode = "fixed"
[sun]
elevation_deg = 35.0
azimuth_deg = 150.0
[[step]]
t_s = 0.0
wind_mps = 3.0
wind_from_deg = 240.0
gust_mps = 5.0
gust_interval_s = 20.0
gust_length_m = 40.0
turbulence = 1.0
roughness_m = 0.03
temperature_c = 15.0
pressure_pa = 101325.0
humidity = 0.6
visibility_m = 20000.0
cloud_cover = 0.2
"#;

/// `TEXT` avec une ligne changée.
fn with(line: &str, new: &str) -> Result<Scenario, ScenarioError> {
    assert!(TEXT.contains(line), "{line}");
    Scenario::from_toml(&TEXT.replacen(line, new, 1))
}

#[test]
fn every_field_survives_a_round_trip() {
    let mut s = Scenario::from_toml(TEXT).unwrap();
    assert_eq!((s.id.as_str(), s.seed, s.gust_mps), ("brise", 48213, 5.0));
    assert_eq!(s.air.unwrap().humidity, 0.6);
    s.cloud_cover = Some(0.1 + 0.2);
    for (air, sun, cover) in [(s.air, s.sun, s.cloud_cover), (None, None, None)] {
        (s.air, s.sun, s.cloud_cover) = (air, sun, cover);
        assert_eq!(Scenario::from_toml(&s.to_toml()), Ok(s.clone()));
    }
}

/// Soleil et nuages : écrits en entier, ou laissés à la carte.
#[test]
fn sun_and_clouds_may_be_left_out() {
    let sun = "[sun]\nelevation_deg = 35.0\nazimuth_deg = 150.0\n";
    let full = Scenario::from_toml(TEXT).unwrap();
    assert!(full.sun.is_some() && full.cloud_cover == Some(0.2));
    assert_eq!(with(sun, "").unwrap().sun, None);
    assert_eq!(with("cloud_cover = 0.2\n", "").unwrap().cloud_cover, None);
    let half = with("azimuth_deg = 150.0\n", "");
    assert!(matches!(half, Err(ScenarioError::Syntax(_))), "{half:?}");
}

/// Pluie et neige : absentes par défaut, gardées à l'identique, refusées si elles se contredisent.
#[test]
fn rain_and_snow_must_make_sense() {
    use ScenarioError::*;
    let falling = |kind: &str, rate: &str, visibility: &str, celsius: &str| {
        let new = format!("[precipitation]\nkind = \"{kind}\"\nrate_mm_h = {rate}\n[[step]]");
        let text = TEXT.replacen("[[step]]", &new, 1);
        let text = text.replacen("= 20000.0", &format!("= {visibility}"), 1);
        Scenario::from_toml(&text.replacen("_c = 15.0", &format!("_c = {celsius}"), 1))
    };
    assert_eq!(Scenario::from_toml(TEXT).unwrap().precipitation, None);
    let rain = falling("rain", "5.0", "5000.0", "15.0").unwrap();
    let kept = Precipitation {
        kind: Fall::Rain,
        rate_mm_h: 5.0,
    };
    assert_eq!(rain.precipitation, Some(kept));
    assert_eq!(Scenario::from_toml(&rain.to_toml()), Ok(rain));
    // 13 km × 5^-0,58 = 5,11 km ; la moitié de plus, 7,67 km.
    assert!(falling("rain", "5.0", "7600.0", "15.0").is_ok());
    let clear = falling("rain", "5.0", "7700.0", "15.0");
    assert!(matches!(clear, Err(ClearRain { .. })), "{clear:?}");
    assert!(falling("snow", "1.0", "800.0", "3.0").is_ok());
    assert_eq!(falling("snow", "1.0", "800.0", "3.1"), Err(WarmSnow));
    for rate in ["0.09", "50.1", "nan"] {
        let refused = falling("rain", rate, "100.0", "15.0");
        assert_eq!(refused, Err(Range("rate_mm_h")), "{rate}");
    }
    let hail = falling("hail", "5.0", "5000.0", "15.0");
    assert!(matches!(hail, Err(Syntax(_))), "{hail:?}");
}

#[test]
fn wind_comes_from_where_it_says() {
    for (from, expected) in [
        (240.0, [2.598076211353315, 1.5, 0.0]),
        (0.0, [0.0, -3.0, 0.0]),
        (90.0, [-3.0, 0.0, 0.0]),
    ] {
        let gap = wind_vector(3.0, from) - glam::DVec3::from_array(expected);
        assert!(gap.length() < 1e-12, "{from} : {gap}");
    }
}

#[test]
fn each_bound_is_refused_by_name() {
    // Valeur du texte, puis bornes ; `true` : la borne haute est exclue.
    let fields: [(&str, &str, f64, f64, bool); 16] = [
        ("turbulence_height_m", "3.0", 3.0, 50.0, false),
        ("elevation_deg", "35.0", -18.0, 90.0, false),
        ("azimuth_deg", "150.0", 0.0, 360.0, true),
        ("t_s", "0.0", 0.0, 0.0, false),
        ("wind_mps", "3.0", 0.0, 15.0, false),
        ("wind_from_deg", "240.0", 0.0, 360.0, true),
        ("gust_mps", "5.0", 0.0, 20.0, false),
        ("gust_interval_s", "20.0", 5.0, 120.0, false),
        ("gust_length_m", "40.0", 5.0, 200.0, false),
        ("turbulence", "1.0", 0.0, 2.0, false),
        ("roughness_m", "0.03", 0.0002, 2.0, false),
        ("temperature_c", "15.0", -20.0, 45.0, false),
        ("pressure_pa", "101325.0", 60000.0, 108000.0, false),
        ("humidity", "0.6", 0.0, 1.0, false),
        ("visibility_m", "20000.0", 100.0, 50000.0, false),
        ("cloud_cover", "0.2", 0.0, 1.0, false),
    ];
    for (name, now, low, high, open) in fields {
        let set = |x: f64| {
            let value = format!("{x:?}").to_lowercase();
            with(
                &format!("\n{name} = {now}\n"),
                &format!("\n{name} = {value}\n"),
            )
        };
        let refused = Err(ScenarioError::Range(name));
        for x in [low.next_down(), high.next_up(), f64::NAN, f64::INFINITY] {
            assert_eq!(set(x), refused, "{name} = {x:?}");
        }
        assert_eq!(set(high) == refused, open, "{name} = {high:?}");
        assert_ne!(set(low), refused, "{name} = {low:?}");
    }
    let mut s = Scenario::from_toml(TEXT).unwrap();
    s.seed = i64::MAX as u64;
    assert_eq!(Scenario::from_toml(&s.to_toml()), Ok(s));
    let too_big = with("seed = 48213", "seed = 9223372036854775808");
    assert_eq!(too_big, Err(ScenarioError::Range("seed")));
}

#[test]
fn traps_are_refused() {
    use ScenarioError::*;
    let syntax = |r: Result<Scenario, ScenarioError>| assert!(matches!(r, Err(Syntax(_))), "{r:?}");
    syntax(Scenario::from_toml(""));
    syntax(with("seed = 48213", "seed = 48213\nautre = 1"));
    syntax(with("elevation_deg", "autre = 1\nelevation_deg"));
    syntax(with("t_s = 0.0", "t_s = 0.0\nautre = 1"));
    syntax(with("wind_mps = 3.0\n", ""));
    syntax(with("pressure_pa = 101325.0\n", ""));
    assert_eq!(with("schema = 1", "schema = 2\nautre = 1"), Err(Schema(2)));
    assert_eq!(with("\"fixed\"", "\"random\""), Err(Later("mode")));
    let step = TEXT.split_once("[[step]]").unwrap().1;
    let twice = Scenario::from_toml(&format!("{TEXT}[[step]]{step}"));
    assert_eq!(twice, Err(Later("step")));
    assert!(matches!(with("\"brise\"", "\"../x\""), Err(Id(_))));
}

#[test]
fn too_strong_is_refused() {
    let set = |wind: f64, gust: f64, roughness: f64| {
        let mut s = Scenario::from_toml(TEXT).unwrap();
        (s.wind_mps, s.gust_mps, s.roughness_m) = (wind, gust, roughness);
        Scenario::from_toml(&s.to_toml()).map(drop)
    };
    let refused = Err(ScenarioError::TooStrong);
    // Pointes : 24,92 puis 25,02 et 27,41 m/s.
    assert_eq!(set(13.0, 18.5, 0.03), Ok(()));
    assert_eq!(set(13.0, 18.6, 0.03), refused);
    assert_eq!(set(15.0, 20.0, 0.03), refused);
    // En ville, 11 m/s passent, mais presque sans rafale : 24,70 puis 25,10 m/s.
    assert_eq!(set(11.0, 11.0, 1.0), Ok(()));
    assert_eq!(set(11.0, 11.4, 1.0), refused);
}

#[test]
fn a_huge_line_gives_a_short_error() {
    let text = format!("schema = 1\né = \"{}", "é".repeat(100_000));
    let error = Scenario::from_toml(&text).unwrap_err().to_string();
    assert!(
        error.chars().count() < 300,
        "{} signes",
        error.chars().count()
    );
}

#[test]
fn accepted_and_refused_gusts() {
    let set = |wind: f64, gust: f64, interval: f64| {
        let mut s = Scenario::from_toml(TEXT).unwrap();
        (s.wind_mps, s.gust_mps, s.gust_interval_s) = (wind, gust, interval);
        Scenario::from_toml(&s.to_toml()).map(drop)
    };
    let refused = Err(ScenarioError::Gusts);
    // 40 m de rafale : 60 m d'espacement au moins.
    assert_eq!(set(1.0, 2.0, 60.0), Ok(()));
    assert_eq!(set(1.0, 2.0, 59.0), refused);
    assert_eq!(set(3.0, 2.9, 20.0), refused);
    assert_eq!(set(0.9, 1.0, 120.0), refused);
    // Sans rafale, l'espacement ne compte pas.
    assert_eq!(set(0.0, 0.0, 5.0), Ok(()));
    assert_eq!(set(0.9, 0.9, 5.0), Ok(()));
}
