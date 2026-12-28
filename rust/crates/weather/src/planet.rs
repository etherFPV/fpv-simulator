use crate::MAX_WIND_MPS;
use crate::scenario::{Scenario, ScenarioError as Error, within};
use serde::Deserialize;

const SCHEMA: u32 = 1;
/// Nom réservé : la Terre n'est pas un fichier, mais le milieu de base du noyau, au bit près.
const EARTH: &str = "terre";
const MAX_LABEL: usize = 64;
const MAX_SOURCE: usize = 300;
const MAX_ABOUT: usize = 600;
const MAX_RHO: f64 = 10.0;
/// Donnée au noyau quand il n'y a pas d'air. Sans effet : elle évite une division par zéro.
const NO_AIR_SOUND: f64 = 340.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Monde réel : ses valeurs viennent de sources publiées.
    Real,
    /// Réglé par le joueur.
    Custom,
}

/// Réglages Betaflight qu'un monde ajoute à ceux de son drone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// Ralenti des moteurs, en dix-millièmes.
    pub motor_idle: u16,
    /// Toute la course du manche, réduite à cette part.
    pub throttle_limit_percent: u16,
    /// Confiance de l'horizon dans l'accéléromètre.
    pub imu_dcm_kp: u16,
    /// Contre les rebonds au toucher, manches au centre et gaz en bas : force laissée à la correction, en %.
    pub ez_landing_limit: u16,
}

impl Preset {
    /// Lignes de commande de Betaflight.
    pub fn lines(&self) -> String {
        format!(
            "set motor_idle = {}\nset throttle_limit_type = SCALE\nset throttle_limit_percent = {}\n\
             set imu_dcm_kp = {}\nset mixer_type = EZLANDING\nset ez_landing_limit = {}\n",
            self.motor_idle, self.throttle_limit_percent, self.imu_dcm_kp, self.ez_landing_limit
        )
    }
}

/// Phrase montrée avant d'entrer dans un monde.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub fr: String,
    pub en: String,
}

/// Gravité et air d'un autre monde que la Terre, et ce qu'il impose au vol.
#[derive(Clone, Debug, PartialEq)]
pub struct Planet {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub gravity_mps2: f64,
    /// Calculée : `p / (R·T)`. Nulle sans atmosphère.
    pub rho_kg_m3: f64,
    pub sound_speed_mps: f64,
    /// Rafales comprises, hors turbulence : voir [`Planet::check_wind`].
    pub wind_max_mps: f64,
    /// Ciel à afficher, sans effet sur le vol.
    pub sky: String,
    pub sources: Vec<String>,
    /// Seul drone essayé ici : identifiant de contenu, court ou complet.
    pub drone: String,
    pub preset: Option<Preset>,
    /// Hauteur du départ au-dessus de celui de la carte.
    pub start_height_m: f64,
    /// Ce qui est réaliste, supposé et limité.
    pub about: About,
}

impl Planet {
    pub fn from_toml(text: &str) -> Result<Self, Error> {
        // Lu avant le reste : un autre schéma peut avoir d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema: u32,
        }
        // Le message recopie la ligne fautive, qui peut être immense.
        let bad = |e: toml::de::Error| Error::Syntax(e.to_string().chars().take(200).collect());
        let probe: Probe = toml::from_str(text).map_err(bad)?;
        if probe.schema != SCHEMA {
            return Err(Error::Schema(probe.schema));
        }
        let f: File = toml::from_str(text).map_err(bad)?;
        content_id::check_part(&f.id).map_err(Error::Id)?;
        content_id::check_part(&f.sky).map_err(Error::Id)?;
        let refused = |why: &str| Err(Error::Syntax(why.into()));
        if f.id == EARTH {
            return refused("« terre » est réservé au milieu de base");
        }
        // Affichés : une ligne lisible, sans caractère caché.
        let shown = |t: &str, max| !t.trim().is_empty() && content_id::is_line(t, max);
        if !shown(&f.label, MAX_LABEL) {
            return Err(Error::Range("label"));
        }
        if !f.sources.iter().all(|s| shown(s, MAX_SOURCE)) {
            return Err(Error::Range("sources"));
        }
        if f.kind == Kind::Real && f.sources.is_empty() {
            return refused("un monde réel cite ses sources");
        }
        // L'extension ne compte pas ici : seule la forme du nom est contrôlée.
        content_id::ContentId::resolve(&f.drone, "etherfpv.base").map_err(Error::Id)?;
        if ![&f.about.fr, &f.about.en]
            .iter()
            .all(|t| shown(t, MAX_ABOUT))
        {
            return Err(Error::Range("about"));
        }
        if let Some(p) = &f.preset {
            // Bornes de Betaflight ; un ralenti au-delà de 20 % n'aurait aucun sens.
            if p.motor_idle > 2000 {
                return Err(Error::Range("motor_idle"));
            }
            if !(25..=100).contains(&p.throttle_limit_percent) {
                return Err(Error::Range("throttle_limit_percent"));
            }
            if p.imu_dcm_kp > 32000 {
                return Err(Error::Range("imu_dcm_kp"));
            }
            if p.ez_landing_limit > 75 {
                return Err(Error::Range("ez_landing_limit"));
            }
        }
        within("start_height_m", f.start_height_m, 0.0..=50.0)?;
        within("gravity_mps2", f.gravity_mps2, 0.5..=25.0)?;
        within("pressure_pa", f.pressure_pa, 0.0..=1e6)?;
        within("wind_max_mps", f.wind_max_mps, 0.0..=MAX_WIND_MPS)?;
        let gas = f
            .gas_constant
            .map(|x| within("gas_constant", x, 100.0..=5000.0).map(|()| x));
        let kelvin = f
            .temperature_k
            .map(|x| within("temperature_k", x, 50.0..=400.0).map(|()| x));
        let sound = f
            .sound_speed_mps
            .map(|x| within("sound_speed_mps", x, 100.0..=1500.0).map(|()| x));
        let (gas, kelvin, sound) = (gas.transpose()?, kelvin.transpose()?, sound.transpose()?);
        let (rho, sound) = if f.pressure_pa == 0.0 {
            if f.wind_max_mps != 0.0 {
                return refused("sans atmosphère, aucun vent");
            }
            (0.0, sound.unwrap_or(NO_AIR_SOUND))
        } else {
            let (Some(gas), Some(kelvin), Some(sound)) = (gas, kelvin, sound) else {
                return refused("gas_constant, temperature_k et sound_speed_mps décrivent l'air");
            };
            (f.pressure_pa / (gas * kelvin), sound)
        };
        within("densité", rho, 0.0..=MAX_RHO)?;
        Ok(Self {
            id: f.id,
            label: f.label,
            kind: f.kind,
            gravity_mps2: f.gravity_mps2,
            rho_kg_m3: rho,
            sound_speed_mps: sound,
            wind_max_mps: f.wind_max_mps,
            sky: f.sky,
            sources: f.sources,
            drone: f.drone,
            preset: f.preset,
            start_height_m: f.start_height_m,
            about: f.about,
        })
    }

    /// Refuse une météo trop forte pour ce monde, plutôt que de la réduire sans le dire.
    pub fn check_wind(&self, scenario: &Scenario) -> Result<(), Error> {
        // Un scénario fait par du code n'est pas passé par ses bornes : `max` y cacherait un NaN.
        within("wind_mps", scenario.wind_mps, 0.0..)?;
        within("gust_mps", scenario.gust_mps, 0.0..)?;
        let wind = scenario.wind_mps.max(scenario.gust_mps);
        if wind > self.wind_max_mps {
            return Err(Error::WorldWind {
                world: self.label.clone(),
                wind,
                max: self.wind_max_mps,
            });
        }
        Ok(())
    }
}

/// Le fichier, tel qu'il est écrit.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(rename = "schema")]
    _schema: u32,
    id: String,
    label: String,
    kind: Kind,
    gravity_mps2: f64,
    pressure_pa: f64,
    gas_constant: Option<f64>,
    temperature_k: Option<f64>,
    sound_speed_mps: Option<f64>,
    wind_max_mps: f64,
    sky: String,
    #[serde(default)]
    sources: Vec<String>,
    drone: String,
    preset: Option<Preset>,
    #[serde(default)]
    start_height_m: f64,
    about: About,
}
