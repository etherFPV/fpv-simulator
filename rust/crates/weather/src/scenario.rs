use crate::MAX_WIND_MPS;
use crate::air::AirSample;
use crate::field::NEUTRAL;
use crate::mean::friction;
use content_id::IdError;
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::RangeBounds;

const SCHEMA: u32 = 1;
/// Seul mode possible pour l'instant : la même météo pendant tout le vol.
const FIXED: &str = "fixed";
/// [supposé]
const WARMEST_SNOW_C: f64 = 3.0;

/// Position du soleil, en degrés ; azimut depuis le nord, sens horaire.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sun {
    pub elevation_deg: f64,
    pub azimuth_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fall {
    Rain,
    Snow,
}

/// Pluie ou neige : une image. Aucune source ne chiffre son effet sur un multirotor, le vol
/// l'ignore donc.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Precipitation {
    pub kind: Fall,
    /// Équivalent en eau.
    pub rate_mm_h: f64,
}

/// Une météo. Vents à 10 m de haut.
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub id: String,
    pub seed: u64,
    /// Hauteur qui fixe la taille des tourbillons.
    pub turbulence_height_m: f64,
    /// `None` : soleil de la carte. Image seulement, comme la visibilité et les nuages.
    pub sun: Option<Sun>,
    /// `None` : temps sec.
    pub precipitation: Option<Precipitation>,
    /// Vent hors rafale : la moyenne réelle est plus forte.
    pub wind_mps: f64,
    /// D'où vient le vent, depuis le nord, sens horaire.
    pub wind_from_deg: f64,
    /// Vent et rafale ensemble, hors turbulence.
    pub gust_mps: f64,
    pub gust_interval_s: f64,
    pub gust_length_m: f64,
    /// Facteur sur la valeur théorique.
    pub turbulence: f64,
    pub roughness_m: f64,
    /// `None` : air de base du monde.
    pub air: Option<AirSample>,
    pub visibility_m: f64,
    /// De 0 à 1. `None` : ciel de la carte.
    pub cloud_cover: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScenarioError {
    /// Texte illisible, champ inconnu ou absent.
    Syntax(String),
    Schema(u32),
    /// Prévu, pas encore fait.
    Later(&'static str),
    Id(IdError),
    /// Champ hors de ses bornes.
    Range(&'static str),
    /// Rafale plus faible que le vent, sans vent pour la porter, ou trop rapprochée.
    Gusts,
    /// Neige sans température, ou au-dessus de [`WARMEST_SNOW_C`].
    WarmSnow,
    /// On ne voit pas aussi loin sous cette pluie.
    ClearRain {
        max_m: f64,
    },
    /// Rafale et turbulence pourraient dépasser le vent permis.
    TooStrong,
    /// Vent ou rafale au-dessus de ce que ce monde admet, en m/s.
    WorldWind {
        world: String,
        wind: f64,
        max: f64,
    },
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(why) => write!(f, "Fichier illisible : {why}"),
            Self::Schema(n) => write!(
                f,
                "Fichier écrit pour une autre version du jeu (schéma {n})"
            ),
            Self::Later(field) => write!(f, "{field} : pas encore possible dans cette version"),
            Self::Id(why) => write!(f, "id : {why}"),
            Self::Range(field) => write!(f, "{field} : valeur hors limites"),
            Self::Gusts => write!(
                f,
                "Rafales impossibles : plus fortes que le vent, avec 1 m/s de vent au moins, et \
                 espacées d'au moins une fois et demie leur longueur"
            ),
            Self::WarmSnow => write!(f, "Neige : écrire l'air, avec {WARMEST_SNOW_C} °C au plus"),
            Self::ClearRain { max_m } => write!(
                f,
                "visibility_m : {max_m:.0} m au plus sous une telle pluie"
            ),
            Self::TooStrong => {
                write!(f, "Rafales et turbulence dépasseraient {MAX_WIND_MPS} m/s")
            }
            Self::WorldWind { world, max, .. } if *max == 0.0 => {
                write!(
                    f,
                    "Aucun vent possible sur ce monde ({world}) : choisir « Calme »"
                )
            }
            Self::WorldWind { world, wind, max } => write!(
                f,
                "Vent trop fort pour ce monde : {wind} m/s, rafales comprises ; {world} en admet {max}"
            ),
        }
    }
}

impl std::error::Error for ScenarioError {}

impl Scenario {
    pub fn from_toml(text: &str) -> Result<Self, ScenarioError> {
        // Lu avant le reste : un autre schéma peut avoir d'autres champs.
        #[derive(Deserialize)]
        struct Probe {
            schema: u32,
        }
        let bad = |e: toml::de::Error| ScenarioError::Syntax(content_id::excerpt(e, 200));
        let probe: Probe = toml::from_str(text).map_err(bad)?;
        if probe.schema != SCHEMA {
            return Err(ScenarioError::Schema(probe.schema));
        }
        let file: File = toml::from_str(text).map_err(bad)?;
        if file.mode != FIXED {
            return Err(ScenarioError::Later("mode"));
        }
        let [step] = <[Step; 1]>::try_from(file.step).map_err(|_| ScenarioError::Later("step"))?;
        within("t_s", step.t_s, 0.0..=0.0)?;
        let air = match (step.temperature_c, step.pressure_pa, step.humidity) {
            (None, None, None) => None,
            (Some(temperature_c), Some(pressure_pa), Some(humidity)) => Some(AirSample {
                temperature_c,
                pressure_pa,
                humidity,
            }),
            _ => {
                let why = "temperature_c, pressure_pa et humidity vont ensemble";
                return Err(ScenarioError::Syntax(why.into()));
            }
        };
        let scenario = Self {
            id: file.id,
            seed: file.seed,
            turbulence_height_m: file.turbulence_height_m,
            sun: file.sun,
            precipitation: file.precipitation,
            wind_mps: step.wind_mps,
            wind_from_deg: step.wind_from_deg,
            gust_mps: step.gust_mps,
            gust_interval_s: step.gust_interval_s,
            gust_length_m: step.gust_length_m,
            turbulence: step.turbulence,
            roughness_m: step.roughness_m,
            air,
            visibility_m: step.visibility_m,
            cloud_cover: step.cloud_cover,
        };
        scenario.check()?;
        Ok(scenario)
    }

    /// Relu par [`Scenario::from_toml`] si le scénario est possible.
    pub fn to_toml(&self) -> String {
        let file = File {
            schema: SCHEMA,
            id: self.id.clone(),
            seed: self.seed,
            mode: FIXED.into(),
            turbulence_height_m: self.turbulence_height_m,
            sun: self.sun,
            precipitation: self.precipitation,
            step: vec![Step {
                t_s: 0.0,
                wind_mps: self.wind_mps,
                wind_from_deg: self.wind_from_deg,
                gust_mps: self.gust_mps,
                gust_interval_s: self.gust_interval_s,
                gust_length_m: self.gust_length_m,
                turbulence: self.turbulence,
                roughness_m: self.roughness_m,
                temperature_c: self.air.map(|a| a.temperature_c),
                pressure_pa: self.air.map(|a| a.pressure_pa),
                humidity: self.air.map(|a| a.humidity),
                visibility_m: self.visibility_m,
                cloud_cover: self.cloud_cover,
            }],
        };
        // Que des nombres et du texte : rien qui ne s'écrive pas en TOML.
        toml::to_string(&file).expect("scénario simple")
    }

    /// Bornes de chaque champ, puis règles entre champs.
    pub(crate) fn check(&self) -> Result<(), ScenarioError> {
        content_id::check_part(&self.id).map_err(ScenarioError::Id)?;
        // Limite d'un entier TOML.
        if i64::try_from(self.seed).is_err() {
            return Err(ScenarioError::Range("seed"));
        }
        within("turbulence_height_m", self.turbulence_height_m, 3.0..=50.0)?;
        if let Some(sun) = &self.sun {
            within("elevation_deg", sun.elevation_deg, -18.0..=90.0)?;
            within("azimuth_deg", sun.azimuth_deg, 0.0..360.0)?;
        }
        within("wind_mps", self.wind_mps, 0.0..=15.0)?;
        within("wind_from_deg", self.wind_from_deg, 0.0..360.0)?;
        within("gust_mps", self.gust_mps, 0.0..=20.0)?;
        within("gust_interval_s", self.gust_interval_s, 5.0..=120.0)?;
        within("gust_length_m", self.gust_length_m, 5.0..=200.0)?;
        within("turbulence", self.turbulence, 0.0..=2.0)?;
        within("roughness_m", self.roughness_m, 0.0002..=2.0)?;
        if let Some(air) = &self.air {
            within("temperature_c", air.temperature_c, -20.0..=45.0)?;
            within("pressure_pa", air.pressure_pa, 60_000.0..=108_000.0)?;
            within("humidity", air.humidity, 0.0..=1.0)?;
        }
        within("visibility_m", self.visibility_m, 100.0..=50_000.0)?;
        if let Some(cover) = self.cloud_cover {
            within("cloud_cover", cover, 0.0..=1.0)?;
        }
        if let Some(fall) = &self.precipitation {
            within("rate_mm_h", fall.rate_mm_h, 0.1..=50.0)?;
            match fall.kind {
                Fall::Snow if self.air.is_none_or(|a| a.temperature_c > WARMEST_SNOW_C) => {
                    return Err(ScenarioError::WarmSnow);
                }
                // Mesure publiée, à la moitié près [supposé] : Atmósfera 39, 53491, Juriquilla.
                Fall::Rain => {
                    let max_m = 1.5 * 13_000.0 * fall.rate_mm_h.powf(-0.58);
                    if self.visibility_m > max_m {
                        return Err(ScenarioError::ClearRain { max_m });
                    }
                }
                Fall::Snow => {}
            }
        }
        let spacing = self.wind_mps * self.gust_interval_s;
        if self.gust_mps < self.wind_mps
            || self.gust_mps > self.wind_mps
                && (self.wind_mps < 1.0 || spacing < 1.5 * self.gust_length_m)
        {
            return Err(ScenarioError::Gusts);
        }
        // Vent à 10 m ; intensité la plus forte, celle du sol.
        let sigma = self.turbulence * NEUTRAL.x * friction(self.wind_mps, self.roughness_m);
        if self.gust_mps + 3.0 * sigma >= MAX_WIND_MPS {
            return Err(ScenarioError::TooStrong);
        }
        Ok(())
    }
}

/// Vecteur du vent dans ENU, depuis sa provenance : degrés depuis le nord, sens horaire.
pub fn wind_vector(speed_mps: f64, from_deg: f64) -> DVec3 {
    let (sin, cos) = from_deg.to_radians().sin_cos();
    -speed_mps * DVec3::new(sin, cos, 0.0)
}

pub(crate) fn within(
    name: &'static str,
    value: f64,
    range: impl RangeBounds<f64>,
) -> Result<(), ScenarioError> {
    if range.contains(&value) {
        Ok(())
    } else {
        Err(ScenarioError::Range(name))
    }
}

/// Le fichier, tel qu'il est écrit.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    id: String,
    seed: u64,
    mode: String,
    turbulence_height_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    sun: Option<Sun>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precipitation: Option<Precipitation>,
    step: Vec<Step>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Step {
    t_s: f64,
    wind_mps: f64,
    wind_from_deg: f64,
    gust_mps: f64,
    gust_interval_s: f64,
    gust_length_m: f64,
    turbulence: f64,
    roughness_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pressure_pa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    humidity: Option<f64>,
    visibility_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cloud_cover: Option<f64>,
}
