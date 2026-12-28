//! Milieu de vol d'un drone sur un monde.
use drone_core::Environment;
use drone_params::DroneParams;
use weather::Planet;

/// [Supposé] Poussée gardée par une hélice conçue pour un air bien plus dense.
const THIN_AIR: f64 = 0.5;

/// `None` : la Terre, exactement le milieu de base du noyau.
pub fn environment(planet: Option<&Planet>, drone: &DroneParams) -> Environment {
    let Some(p) = planet else {
        return Environment::default();
    };
    let thin = p.rho_kg_m3 < 0.5 * drone.rho_ref;
    Environment {
        gravity: p.gravity_mps2,
        rho: p.rho_kg_m3,
        sound_speed: p.sound_speed_mps,
        thin_air_factor: if thin { THIN_AIR } else { 1.0 },
        ..Environment::default()
    }
}
