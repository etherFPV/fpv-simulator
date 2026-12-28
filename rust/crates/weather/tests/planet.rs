//! Un monde se lit, et tout ce qui est impossible est refusé.
use weather::{Kind, Planet, Scenario, ScenarioError};

const MARS: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/mars.toml");
const MOON: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/lune.toml");
const TITAN: &str = include_str!("../../../../extensions/etherfpv.base/data/worlds/titan.toml");
const TITAN_WIND: &str = include_str!("../../drone-headless/essais/titan-vent.toml");

/// Le texte avec une partie changée.
fn with(text: &str, old: &str, new: &str) -> Result<Planet, ScenarioError> {
    assert!(text.contains(old), "{old}");
    Planet::from_toml(&text.replacen(old, new, 1))
}

/// Densité publiée avec cette pression et cette température : 0,017 kg/m³.
#[test]
fn mars_air() {
    let p = Planet::from_toml(MARS).unwrap();
    assert!((p.rho_kg_m3 / 0.017 - 1.0).abs() < 0.01, "{p:?}");
    assert_eq!(
        (p.kind, p.gravity_mps2, p.sound_speed_mps),
        (Kind::Real, 3.73, 233.1)
    );
}

#[test]
fn trapped_planets_are_refused() {
    for (old, new) in [
        ("schema = 1", "schema = 2"),
        ("id = \"mars\"", "id = \"terre\""),
        ("id = \"mars\"", "id = \"../mars\""),
        ("label = \"Mars\"", "label = \" \""),
        ("label = \"Mars\"", "label = \"Mars\\nTerre\""),
        ("label = \"Mars\"", "label = \"Mars\\u202e\""),
        ("sources = [", "sources = [\" \", "),
        ("sources = [", "sources = [\"NASA\\nTM\", "),
        ("sources = [", "sources = [\"NASA\\u200b\", "),
        ("kind = \"real\"", "kind = \"vrai\""),
        ("gravity_mps2 = 3.73", "gravity_mps2 = nan"),
        ("gravity_mps2 = 3.73", "gravity_mps2 = 0.4"),
        ("gravity_mps2 = 3.73", "gravite = 3.73"),
        ("pressure_pa = 716.0", "pressure_pa = -1.0"),
        ("pressure_pa = 716.0", "pressure_pa = inf"),
        // Chaque champ est permis, mais l'air ferait 16 kg/m³.
        ("pressure_pa = 716.0", "pressure_pa = 700000.0"),
        ("gas_constant = 188.9", "gas_constant = 0.0"),
        ("gas_constant = 188.9", ""),
        ("temperature_k = 223.15", ""),
        ("sound_speed_mps = 233.1", "sound_speed_mps = 0.0"),
        ("sound_speed_mps = 233.1", ""),
        ("wind_max_mps = 14.0", "wind_max_mps = 26.0"),
        ("sky = \"mars\"", "sky = \"a/b\""),
        ("sources = [", "sources = []\nautres = ["),
        ("drone = \"mars-5kg\"", ""),
        ("drone = \"mars-5kg\"", "drone = \"../mars-5kg\""),
        (
            "drone = \"mars-5kg\"",
            "drone = \"mars-5kg\"\nstart_height_m = 51.0",
        ),
        ("en = \"Realistic", "de = \"Realistic"),
        ("fr = \"Réaliste", "fr = \"Réaliste\\n"),
    ] {
        assert!(with(MARS, old, new).is_err(), "{old} -> {new}");
    }
    // Un monde réel sans source.
    let (head, tail) = MARS.split_once("sources = [").unwrap();
    let tail = tail.split_once("\n]").unwrap().1;
    let why = Planet::from_toml(&format!("{head}{tail}")).unwrap_err();
    assert!(why.to_string().contains("cite ses sources"), "{why}");
    for (old, new) in [
        ("motor_idle = 300", "motor_idle = 2001"),
        ("motor_idle = 300", "motor_idle = \"300\\nset x = 1\""),
        ("motor_idle = 300", "mixer = 300"),
        ("throttle_limit_percent = 25", "throttle_limit_percent = 24"),
        (
            "throttle_limit_percent = 25",
            "throttle_limit_percent = 101",
        ),
        ("imu_dcm_kp = 350", "imu_dcm_kp = 32001"),
        ("imu_dcm_kp = 350", ""),
        ("ez_landing_limit = 1", "ez_landing_limit = 76"),
    ] {
        assert!(with(TITAN, old, new).is_err(), "{old} -> {new}");
    }
}

#[test]
fn vacuum_needs_no_gas() {
    let p = Planet::from_toml(MOON).unwrap();
    assert_eq!(p.rho_kg_m3, 0.0);
    assert!(p.sound_speed_mps > 0.0);
    assert!(with(MOON, "wind_max_mps = 0.0", "wind_max_mps = 1.0").is_err());
}

/// Lorenz et al., 2018 : 5,4 kg/m³.
#[test]
fn titan_air() {
    let p = Planet::from_toml(TITAN).unwrap();
    assert!((p.rho_kg_m3 / 5.4 - 1.0).abs() < 0.01, "{p:?}");
    assert_eq!((p.gravity_mps2, p.sound_speed_mps), (1.35, 195.0));
}

fn earth_weather() -> [Scenario; 7] {
    [
        include_str!("../../../../extensions/etherfpv.base/data/weather/calme.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/brise.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/rafales.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/hiver.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/canicule.toml"),
        include_str!("../../../../extensions/etherfpv.base/data/weather/brume.toml"),
    ]
    .map(|text| Scenario::from_toml(text).unwrap())
}

/// La borne suit la rafale, pas seulement le vent moyen, et elle est comprise.
#[test]
fn titan_refuses_a_stronger_wind() {
    let titan = Planet::from_toml(TITAN).unwrap();
    let mut s = Scenario::from_toml(TITAN_WIND).unwrap();
    assert_eq!(s.gust_mps, titan.wind_max_mps);
    titan.check_wind(&s).unwrap();
    s.gust_mps += 0.1;
    let why = titan.check_wind(&s).unwrap_err().to_string();
    assert!(why.contains("Titan") && why.contains("3.1"), "{why}");
}

/// Fait par du code, sans passer par la lecture d'un fichier.
#[test]
fn a_wind_that_is_not_a_number_is_refused() {
    let titan = Planet::from_toml(TITAN).unwrap();
    let good = Scenario::from_toml(TITAN_WIND).unwrap();
    for bad in [f64::NAN, -1.0, f64::INFINITY] {
        let mut s = good.clone();
        s.wind_mps = bad;
        assert!(titan.check_wind(&s).is_err(), "vent {bad}");
        s = good.clone();
        s.gust_mps = bad;
        assert!(titan.check_wind(&s).is_err(), "rafale {bad}");
    }
}

#[test]
fn moon_accepts_only_calm() {
    let moon = Planet::from_toml(MOON).unwrap();
    let mut accepted = 0;
    for s in earth_weather() {
        let still = s.wind_mps == 0.0 && s.gust_mps == 0.0;
        assert_eq!(moon.check_wind(&s).is_ok(), still, "{}", s.id);
        accepted += u32::from(still);
    }
    assert!(accepted > 0);
}

/// Mars garde toutes les météos d'aujourd'hui.
#[test]
fn mars_accepts_every_weather() {
    let mars = Planet::from_toml(MARS).unwrap();
    for s in earth_weather() {
        mars.check_wind(&s).unwrap();
    }
}

/// La phrase montrée au joueur et la borne appliquée ne peuvent pas se contredire.
#[test]
fn the_sentence_gives_the_wind_limit() {
    for text in [MARS, TITAN] {
        let p = Planet::from_toml(text).unwrap();
        let max = p.wind_max_mps;
        let fr = format!("Vent : {max} m/s au plus, rafales comprises");
        assert!(p.about.fr.contains(&fr), "{}", p.label);
        let en = format!("Wind: {max} m/s at most, gusts included");
        assert!(p.about.en.contains(&en), "{}", p.label);
    }
    let moon = Planet::from_toml(MOON).unwrap();
    assert!(moon.about.fr.contains("Aucun vent") && moon.about.en.contains("No wind"));
}

/// Le jeu applique ce qui a volé, pas une copie qui aurait dérivé.
#[test]
fn the_titan_preset_is_the_one_that_flew() {
    const FLOWN: &str = include_str!("../../drone-headless/essais/titan-5inch/betaflight.txt");
    const DRONE: &str =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt");
    let preset = Planet::from_toml(TITAN).unwrap().preset.unwrap().lines();
    let commands = |text: &str| {
        let lines = text.lines().map(str::trim);
        let kept = lines.filter(|l| !l.is_empty() && !l.starts_with('#'));
        kept.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(commands(FLOWN), commands(&format!("{DRONE}\n{preset}")));
}
