//! La météo du joueur, refaite par un adversaire : même fiche, même graine, mêmes murs, donc même vent.
use content_id::ContentId;
use drone_runtime::Weather;
use drone_runtime::catalog::ContentCatalog;
use dscol::Scene;
use glam::DVec3;
use map_format::Package;
use std::sync::Arc;
use weather::Setup;

pub fn wind(
    catalog: &ContentCatalog,
    id: &ContentId,
    (seed, shelter): (u64, f64),
    map: &Package,
) -> Result<Arc<Weather>, String> {
    let setup = Setup {
        scenario: catalog.weather(id).map_err(|e| e.to_string())?,
        seed,
        shelter,
        ground_z_m: map.course.start.position_m[2],
    };
    let open = Weather::new(setup.clone()).map_err(|e| e.to_string())?;
    Ok(Arc::new(Weather::around(setup, &map.scene).unwrap_or(open)))
}

/// Vrai si `at` est dans une maison fermée : aucun vent n'y entre, quelle que soit la météo. Dehors,
/// le vent n'est jamais tout à fait nul. Par temps calme, un vent d'essai le dit.
pub fn is_closed(weather: &Weather, map: &Package, at: DVec3) -> bool {
    if !weather.is_calm() {
        return weather.wind(0, at) == DVec3::ZERO;
    }
    house_is_closed(weather.setup().clone(), &map.scene, at)
}

/// La même question sans météo volée : un vent d'essai de 5 m/s souffle sur ce décor.
pub fn house_is_closed(mut setup: Setup, scene: &Scene, at: DVec3) -> bool {
    (setup.scenario.wind_mps, setup.scenario.gust_mps) = (5.0, 5.0);
    let walls = Weather::around(setup, scene);
    walls.is_some_and(|w| w.wind(0, at) == DVec3::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Dehors, même par temps calme et même dans une ruine, l'adversaire part comme avant.
    #[test]
    fn only_a_closed_house_keeps_the_wind_out() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let catalog = ContentCatalog::open(&base).unwrap();
        let id = |name| ContentId::resolve(name, "etherfpv.base").unwrap();
        for (name, closed) in [("maison", true), ("anneau-10", false), ("bando", false)] {
            let map = catalog.map(&id(name)).unwrap();
            let at = DVec3::from(map.course.start.position_m) + DVec3::Z * 1.4;
            for sky in ["calme", "venteux", "rafales"] {
                let weather = wind(&catalog, &id(sky), (1, 0.0), &map).unwrap();
                assert_eq!(is_closed(&weather, &map, at), closed, "{name}, {sky}");
            }
        }
    }
}
