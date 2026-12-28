//! La météo du joueur, refaite par un adversaire : même fiche, même graine, mêmes murs, donc même vent.
use content_id::ContentId;
use drone_runtime::Weather;
use drone_runtime::catalog::ContentCatalog;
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
