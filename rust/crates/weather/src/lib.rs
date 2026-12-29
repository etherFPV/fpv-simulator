//! Météo : vent moyen, turbulence, rafales et air, en calcul pur. Ni thread, ni horloge, ni
//! entrée-sortie, ni allocation en vol. Unités SI, repère ENU.
mod air;
mod field;
mod forest;
mod grid;
mod gust;
mod mean;
mod obstacles;
mod planet;
mod roofs;
mod scenario;
mod solve;
mod wake;

use field::{Field, spread};
use glam::DVec3;
use gust::Gusts;
use mean::{friction, profile};
use std::fmt;
use std::sync::Arc;

use dscol::Scene;

pub use air::{AirSample, air};
pub use obstacles::{CELL_M, WindMap, WindMapError};
pub use planet::{About, Kind, Planet, Preset};
pub use roofs::roofs;
pub use scenario::{Fall, Precipitation, Scenario, ScenarioError, Sun, wind_vector};

/// Vent météo le plus fort, en m/s [supposé]. Le noyau de vol accepte le double.
pub const MAX_WIND_MPS: f64 = 25.0;

/// Une météo et tout ce qu'il faut pour la refaire à l'identique.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub scenario: Scenario,
    /// Celle du vol ; celle du scénario n'est qu'une valeur par défaut.
    pub seed: u64,
    /// 0 : à découvert ; 1 : fermé, aucun vent.
    pub shelter: f64,
    /// Altitude du départ : les hauteurs partent de là.
    pub ground_z_m: f64,
}

impl Setup {
    /// Les murs de la carte abritent déjà : un abri en plus compterait deux fois.
    pub fn sheltered_by_map(self) -> Self {
        Self {
            shelter: 0.0,
            ..self
        }
    }
}

/// Le vent partout et à tout instant. Ne change jamais pendant le vol : le temps est donné à
/// chaque appel. Mêmes réglages, même vent, au bit près sur une même machine.
pub struct Weather {
    setup: Setup,
    /// Vent moyen à 10 m.
    wind: DVec3,
    /// Vitesse de frottement.
    friction: f64,
    gusts: Option<Gusts>,
    field: Field,
    /// Vent autour des obstacles, calculé pour ce scénario.
    map: Option<Arc<WindMap>>,
}

impl PartialEq for Weather {
    fn eq(&self, other: &Self) -> bool {
        self.setup == other.setup && self.has_map() == other.has_map()
    }
}

impl fmt::Debug for Weather {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.setup.fmt(f)
    }
}

impl Weather {
    pub fn new(setup: Setup) -> Result<Self, ScenarioError> {
        let s = &setup.scenario;
        s.check()?;
        if !(0.0..=1.0).contains(&setup.shelter) {
            return Err(ScenarioError::Range("shelter"));
        }
        if !setup.ground_z_m.is_finite() {
            return Err(ScenarioError::Range("ground_z_m"));
        }
        let gusty = s.gust_mps > s.wind_mps;
        Ok(Self {
            wind: wind_vector(s.wind_mps, s.wind_from_deg),
            friction: friction(s.wind_mps, s.roughness_m),
            gusts: gusty
                .then(|| Gusts::new(setup.seed, s.wind_mps * s.gust_interval_s, s.gust_length_m)),
            field: Field::new(setup.seed, s.turbulence_height_m),
            map: None,
            setup,
        })
    }

    /// La météo autour des obstacles de `scene`, qui doit être valide. `None` : rien ne gêne le
    /// vent, ou carte trop grande ; [`Weather::new`] suffit alors. Une seconde pour une grande
    /// carte. Le joueur et ses adversaires passent tous par ici : même carte, même vent.
    pub fn around(setup: Setup, scene: &Scene) -> Option<Self> {
        let map = WindMap::new(scene, &setup.scenario, setup.ground_z_m, CELL_M);
        let map = map.ok().flatten()?;
        let made = Self::new(setup.sheltered_by_map()).ok()?;
        Some(made.with_map(Arc::new(map)))
    }

    /// Ajoute les obstacles d'une carte. `map` vient du même scénario et du même sol de départ.
    /// Sans vent, rien ne change.
    pub fn with_map(mut self, map: Arc<WindMap>) -> Self {
        self.map = (!self.is_calm()).then_some(map);
        self
    }

    /// Le vent tient compte des obstacles de la carte.
    pub fn has_map(&self) -> bool {
        self.map.is_some()
    }

    /// Carte trop grande : le haut des arbres ne freine pas ce vent.
    pub fn is_simplified(&self) -> bool {
        self.map.as_ref().is_some_and(|m| m.is_simplified())
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Aucun vent, nulle part.
    pub fn is_calm(&self) -> bool {
        // Sans vent, le scénario n'a ni rafale ni turbulence.
        self.setup.scenario.wind_mps == 0.0 || self.setup.shelter == 1.0
    }

    /// Vent dans le monde, après `steps` pas de 1 ms de temps météo. `at` doit être finie : une
    /// position NaN ou infinie donne un vent NaN. À refuser par l'appelant.
    pub fn wind(&self, steps: u64, at: DVec3) -> DVec3 {
        if self.is_calm() {
            // Aucun calcul : un zéro négatif changerait un bit du vol.
            return DVec3::ZERO;
        }
        let s = &self.setup.scenario;
        let height = at.z - self.setup.ground_z_m;
        // Le champ avance avec le vent à 10 m, à toute hauteur : sinon il se déchirerait.
        let place = (at - self.wind * (steps as f64 * 1e-3)).truncate();
        // Sens du vent.
        let ahead = self.wind.truncate() / s.wind_mps;
        let gust = self.gusts.as_ref().map_or(0.0, |g| {
            let along = place.dot(ahead);
            (s.gust_mps / s.wind_mps - 1.0) * g.shape(along)
        });
        let mut steady = self.wind * (profile(height, s.roughness_m) * (1.0 + gust));
        // Le long du vent et de travers n'ont pas la même intensité : on passe par les axes du vent.
        let unit = self.field.unit(place);
        let mut sigma = s.turbulence * spread(height, self.friction);
        if let Some(map) = &self.map
            && let Some((flow, swirl)) = map.at(at)
        {
            let share = map.share(at);
            steady = steady.lerp(flow * (s.wind_mps * (1.0 + gust)), share);
            sigma *= DVec3::ONE.lerp(swirl, share);
        }
        let across = ahead * (sigma.x * unit.truncate().dot(ahead))
            + ahead.perp() * (sigma.y * unit.truncate().dot(ahead.perp()));
        let swirl = across.extend(sigma.z * unit.z);
        ((steady + swirl) * (1.0 - self.setup.shelter)).clamp_length_max(MAX_WIND_MPS)
    }

    /// Densité et vitesse du son ; `None` : air de base du monde.
    pub fn air(&self) -> Option<(f64, f64)> {
        self.setup.scenario.air.as_ref().map(air)
    }
}
