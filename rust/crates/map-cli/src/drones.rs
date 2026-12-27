//! Drones livrés avec le jeu, pour lesquels une carte se contrôle sans donner de fichier.
use crate::workspace::{Refusal, Result};
use drone_params::DroneParams;

macro_rules! sheet {
    ($id:literal) => {
        (
            $id,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../extensions/etherfpv.base/data/drones/",
                $id,
                "/physics.toml"
            )),
        )
    };
}

/// Le premier sert si aucun n'est demandé.
pub const DRONES: [(&str, &str); 3] = [
    sheet!("5inch-6s"),
    sheet!("reference-5inch-6s"),
    sheet!("whoop-65-1s"),
];

/// `None` : ce n'est pas un drone livré.
pub fn known(id: &str) -> Option<Result<DroneParams>> {
    let id = id.strip_prefix("etherfpv.base/").unwrap_or(id);
    let (_, text) = DRONES.iter().find(|(name, _)| *name == id)?;
    let bad = |e: drone_params::ParamsError| Refusal::new("INTERNAL", e.to_string());
    Some(DroneParams::from_toml(text).map_err(bad))
}
