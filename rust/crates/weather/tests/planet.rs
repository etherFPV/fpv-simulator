//! Un monde se lit, et tout ce qui est impossible est refusé.
use weather::{Kind, Planet, ScenarioError};

const MARS: &str = include_str!("../../drone-headless/essais/mars.toml");
const MOON: &str = r#"
schema = 1
id = "lune"
label = "Lune"
kind = "custom"
gravity_mps2 = 1.62
pressure_pa = 0.0
wind_max_mps = 0.0
sky = "lune"
"#;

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
        ("wind_max_mps = 25.0", "wind_max_mps = 26.0"),
        ("sky = \"mars\"", "sky = \"a/b\""),
        ("sources = [", "sources = []\nautres = ["),
    ] {
        assert!(with(MARS, old, new).is_err(), "{old} -> {new}");
    }
    // Un monde réel sans source.
    let cut = MARS.split("sources").next().unwrap();
    assert!(Planet::from_toml(cut).is_err());
}

#[test]
fn vacuum_needs_no_gas() {
    let p = Planet::from_toml(MOON).unwrap();
    assert_eq!(p.rho_kg_m3, 0.0);
    assert!(p.sound_speed_mps > 0.0);
    assert!(with(MOON, "wind_max_mps = 0.0", "wind_max_mps = 1.0").is_err());
}
