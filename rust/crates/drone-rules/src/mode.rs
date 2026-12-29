//! Fichier d'un mode de jeu.
use crate::GameError;
use content_id::ContentId;
use serde::{Deserialize, Serialize};
use std::fmt;

pub(crate) const SCHEMA: u32 = 1;
const MAX_BYTES: usize = 64 << 10;
pub(crate) const ANY: &str = "any";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Contre-la-montre : session libre, le chronomètre part à la ligne.
    Race,
    /// Ni note, ni chronomètre.
    Free,
    /// Essais suivis de conseils : voir [`crate::Lesson`], qui a son propre fichier.
    Lesson,
    /// Course à plusieurs, départ commun, nombre de tours fixé. Jamais classée.
    Versus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Best {
    #[serde(rename = "best_lap")]
    Lap,
    #[serde(rename = "best_3_laps")]
    ThreeLaps,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub id: ContentId,
    pub kind: Kind,
    /// Faux : aucun temps de ce mode n'est classé.
    pub ranked: bool,
    /// Records gardés. Vide en vol libre.
    pub records: Vec<Best>,
    /// Le meilleur tour se revoit en fantôme.
    pub ghost: bool,
    /// Tours à finir ; 0 : session libre.
    pub laps: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModeError {
    TooBig,
    /// Schéma, genre ou réglage que ce programme ne sait pas encore appliquer.
    Newer(String),
    /// Texte mal formé, champ inconnu ou valeur refusée.
    Bad(String),
    /// Bien écrit, mais d'un autre genre que celui demandé.
    OtherKind,
}

impl fmt::Display for ModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig => write!(f, "fichier de mode de plus de 64 Kio"),
            Self::Newer(what) => write!(f, "{what} : demande une version plus récente du jeu"),
            Self::Bad(why) => write!(f, "fichier de mode refusé : {why}"),
            Self::OtherKind => write!(f, "mode d'un autre genre"),
        }
    }
}

impl std::error::Error for ModeError {}

pub(crate) fn bad(e: impl fmt::Display) -> ModeError {
    ModeError::Bad(content_id::excerpt(e, 500))
}

/// Genre du fichier. Il se lit d'abord, avec la version : un format futur aura d'autres champs.
pub(crate) fn probe(text: &str) -> Result<String, ModeError> {
    #[derive(Deserialize)]
    struct Probe {
        schema: u32,
        kind: String,
    }
    if text.len() > MAX_BYTES {
        return Err(ModeError::TooBig);
    }
    let probe: Probe = toml::from_str(text).map_err(bad)?;
    if probe.schema > SCHEMA {
        return Err(ModeError::Newer(format!("schéma {}", probe.schema)));
    }
    Ok(probe.kind)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    id: String,
    kind: Kind,
    ranked: bool,
    setup: Setup,
    #[serde(skip_serializing_if = "Option::is_none")]
    course: Option<Course>,
}

/// Seul « any » est accepté : ce que le jeu ne contrôle pas encore n'est pas promis.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    world: String,
    map: String,
    drone: String,
    weather: String,
    flight_mode: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Course {
    /// 0 en contre-la-montre : session libre. De 1 à 20 contre d'autres.
    laps: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    records: Option<Vec<Best>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ghost: Option<Best>,
}

impl Mode {
    /// Ce mode peut se jouer sur un parcours de `passes` passages.
    pub fn accepts(&self, passes: usize) -> Result<(), GameError> {
        match (self.kind, passes) {
            (Kind::Race | Kind::Versus, 0) => Err(GameError::NoCourse),
            (Kind::Race | Kind::Versus, 1) => Err(GameError::OnePass),
            _ => Ok(()),
        }
    }

    /// `extension` : celle d'un identifiant écrit sans « / ».
    pub fn from_toml(text: &str, extension: &str) -> Result<Self, ModeError> {
        let kind = probe(text)?;
        // Une leçon se lit par `Lesson::from_toml`.
        if ["lesson", "challenge"].contains(&&*kind) {
            return Err(ModeError::Newer(format!("genre « {kind} »")));
        }
        let file: File = toml::from_str(text).map_err(bad)?;
        if file.schema != SCHEMA {
            return Err(bad("schema : 1 attendu"));
        }
        let s = &file.setup;
        for (name, value) in [
            ("world", &s.world),
            ("map", &s.map),
            ("drone", &s.drone),
            ("weather", &s.weather),
            ("flight_mode", &s.flight_mode),
        ] {
            if value != ANY {
                return Err(ModeError::Newer(format!("setup.{name} imposé")));
            }
        }
        let (mut records, mut ghost, mut laps) = (vec![], false, 0);
        match (file.kind, file.course) {
            (Kind::Race, Some(c)) => {
                if c.laps != 0 {
                    return Err(ModeError::Newer("nombre de tours imposé".into()));
                }
                if c.ghost == Some(Best::ThreeLaps) {
                    return Err(bad("course.ghost : best_lap attendu"));
                }
                ghost = c.ghost.is_some();
                records = c.records.ok_or_else(|| bad("course.records manque"))?;
                let twice = records.len() > 1 && records[1..].contains(&records[0]);
                if twice || records.len() > 2 {
                    return Err(bad("course.records : valeur répétée"));
                }
            }
            (Kind::Versus, Some(c)) => {
                if !(1..=20).contains(&c.laps) {
                    return Err(bad("course.laps : de 1 à 20"));
                }
                if file.ranked || c.records.is_some() || c.ghost.is_some() {
                    return Err(bad("versus : ni classement, ni records, ni fantôme"));
                }
                laps = c.laps;
            }
            (Kind::Race | Kind::Versus, None) => return Err(bad("[course] manque")),
            (Kind::Free, Some(_)) => return Err(bad("[course] : réservé aux courses")),
            (Kind::Free, None) => {}
            // Refusé plus haut.
            (Kind::Lesson, _) => return Err(bad("kind : « lesson » n'est pas un mode")),
        }
        Ok(Self {
            id: ContentId::resolve(&file.id, extension).map_err(bad)?,
            kind: file.kind,
            ranked: file.ranked,
            records,
            ghost,
            laps,
        })
    }

    /// Le même mode, écrit d'une seule façon, avec son identifiant complet.
    pub fn to_toml(&self) -> String {
        let any = || ANY.to_owned();
        let file = File {
            schema: SCHEMA,
            id: self.id.to_string(),
            kind: self.kind,
            ranked: self.ranked,
            setup: Setup {
                world: any(),
                map: any(),
                drone: any(),
                weather: any(),
                flight_mode: any(),
            },
            course: (self.kind != Kind::Free).then(|| Course {
                laps: self.laps,
                records: (self.kind == Kind::Race).then(|| self.records.clone()),
                ghost: self.ghost.then_some(Best::Lap),
            }),
        };
        toml::to_string(&file).expect("textes et nombres")
    }

    /// Empreinte des règles : ni ordre des champs, ni commentaires.
    pub fn rules_blake3(&self) -> String {
        blake3::hash(self.to_toml().as_bytes()).to_hex().to_string()
    }
}
