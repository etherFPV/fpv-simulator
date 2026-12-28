//! Milieu de vol d'un drone sur un monde.
use drone_core::Environment;
use drone_params::DroneParams;
use std::fmt;
use weather::Planet;

/// [Supposé] Poussée gardée par une hélice conçue pour un air bien plus dense.
const THIN_AIR: f64 = 0.5;
/// [Supposé] Une fiche donnée à la densité d'un autre monde ne vaut qu'autour d'elle, à ce facteur
/// près : à densité triplée, la prédiction est déjà fausse de 10 à 13 % (essai V4).
const REACH: f64 = 2.0;

/// Ce drone est fait pour l'air d'un autre monde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WrongWorld {
    /// Densité pour laquelle la fiche est donnée, puis celle d'ici, en kg/m³.
    pub made_for: f64,
    pub here: f64,
}

impl fmt::Display for WrongWorld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { made_for, here } = self;
        write!(
            f,
            "drone fait pour un air de {made_for} kg/m³ ; ici, {here:.3} kg/m³ : ses hélices n'y sont pas connues"
        )
    }
}

impl std::error::Error for WrongWorld {}

/// `None` : la Terre, exactement le milieu de base du noyau.
pub fn environment(
    planet: Option<&Planet>,
    drone: &DroneParams,
) -> Result<Environment, WrongWorld> {
    let earth = Environment::default();
    let env = match planet {
        None => earth.clone(),
        Some(p) => Environment {
            gravity: p.gravity_mps2,
            rho: p.rho_kg_m3,
            sound_speed: p.sound_speed_mps,
            thin_air_factor: if p.rho_kg_m3 < drone.rho_ref / REACH {
                THIN_AIR
            } else {
                1.0
            },
            ..earth.clone()
        },
    };
    check_air(drone, &env)?;
    Ok(env)
}

/// Un drone de la Terre s'essaie partout ; celui d'un autre monde, seulement dans son air.
pub fn check_air(drone: &DroneParams, env: &Environment) -> Result<(), WrongWorld> {
    let near = |rho: f64| (drone.rho_ref / REACH..=drone.rho_ref * REACH).contains(&rho);
    if near(Environment::default().rho) || near(env.rho) {
        return Ok(());
    }
    Err(WrongWorld {
        made_for: drone.rho_ref,
        here: env.rho,
    })
}
