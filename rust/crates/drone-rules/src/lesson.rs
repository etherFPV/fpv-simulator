//! Fichier d'une leçon.
use crate::ModeError;
use crate::measure::LANDED_STEPS;
use crate::mode::{ANY, SCHEMA, bad, probe};
use content_id::{ContentId, check_part, is_line};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Consigne ou conseil. Une leçon apprend à voler dans le jeu : aucun texte ne promet de savoir
/// piloter un vrai drone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub fr: String,
    pub en: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sphere {
        radius_m: f64,
    },
    /// Demi-côtés, le long des axes du monde.
    Box {
        half_m: DVec3,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LessonZone {
    pub id: String,
    /// Depuis le départ, en ENU.
    pub center_m: DVec3,
    pub shape: Shape,
}

/// Tout repart de zéro à chaque étape. Positions et hauteurs depuis le départ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// Dans la zone `target`. Sans borne.
    Inside,
    /// Jusqu'au centre de la zone `target`.
    DistanceM,
    HeightM,
    SpeedMps,
    VerticalSpeedMps,
    TiltDeg,
    /// Longueur du chemin parcouru.
    PathM,
    GatesPassed,
    /// Plus petite marge entre le drone et le bord des portiques, négative pour un manqué.
    GateMarginM,
    /// Du dernier portique passé ou manqué : au-dessus du centre.
    GateOffsetUpM,
    /// Du dernier portique passé ou manqué : à gauche du centre, vu du pilote.
    GateOffsetSideM,
    /// Vitesse de descente au contact, la plus forte.
    TouchdownSpeedMps,
    ThrottleReversalsPerS,
    /// Position du manche `target`, de -1 à 1 : `roll`, `pitch`, `throttle` ou `yaw`.
    AxisMoved,
    /// Posé et arrêté. Sans borne.
    Landed,
}

/// Vraie quand la mesure est entre ses bornes, comprises, pendant `for_s` sans interruption.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub measure: Measure,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default)]
    pub for_s: f64,
}

impl Condition {
    /// Pas de suite où elle doit être vraie.
    pub(crate) fn steps(&self) -> u32 {
        ((self.for_s * 1e3).round() as u32).max(1)
    }

    fn range(&self) -> (f64, f64) {
        let max = self.max.unwrap_or(f64::INFINITY);
        (self.min.unwrap_or(f64::NEG_INFINITY), max)
    }

    fn same_measure(&self, other: &Self) -> bool {
        self.measure == other.measure && self.target == other.target
    }

    /// Jamais vraies ensemble.
    fn excludes(&self, other: &Self) -> bool {
        let ((a, b), (c, d)) = (self.range(), other.range());
        self.same_measure(other) && a.max(c) > b.min(d)
    }

    /// Toujours vraie quand `other` l'est.
    fn covers(&self, other: &Self) -> bool {
        let ((a, b), (c, d)) = (self.range(), other.range());
        self.same_measure(other) && a <= c && d <= b && self.steps() <= other.steps()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LessonStep {
    pub text: Text,
    /// Toutes vraies au même instant : étape suivante.
    pub success: Vec<Condition>,
    /// Une seule vraie : essai raté.
    #[serde(default)]
    pub fail: Vec<Condition>,
}

/// Donné après un échec si `when` a été vraie dans au moins `count` des `last` derniers essais.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Advice {
    pub when: Condition,
    #[serde(default = "once")]
    pub count: u8,
    #[serde(default = "once")]
    pub last: u8,
    pub text: Text,
}

fn once() -> u8 {
    1
}

/// Demandé au pilote, jamais imposé. `Angle` : une assistance active, quelle qu'elle soit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FlightMode {
    Any,
    Angle,
    Acro,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lesson {
    pub id: ContentId,
    pub text: Text,
    /// Ordre conseillé, jamais imposé.
    pub requires: Vec<ContentId>,
    pub map: ContentId,
    pub drone: ContentId,
    pub flight: FlightMode,
    pub time_limit_s: f64,
    pub zones: Vec<LessonZone>,
    pub steps: Vec<LessonStep>,
    /// Leçon finie : `needed` réussites sur les `last` derniers essais.
    pub needed: u8,
    pub last: u8,
    /// Le premier vrai est donné.
    pub advice: Vec<Advice>,
}

/// Noms des manches, dans l'ordre de `Tick::sticks`.
pub(crate) const AXES: [&str; 4] = ["roll", "pitch", "throttle", "yaw"];
const WORLD: &str = "etherfpv.base/terre";
const CALM: &str = "etherfpv.base/calme";
/// Zones, et conditions en tout.
const MAX_ZONES: usize = 64;
const MAX_RULES: usize = 64;
const MAX_CHARS: usize = 200;
/// Une heure [Supposé].
const MAX_S: f64 = 3_600.0;
/// Plus loin qu'aucune carte [Supposé].
const MAX_M: f64 = 10_000.0;
/// Essais dont un conseil ou la réussite se souviennent [Supposé].
const MAX_TRIES: u8 = 20;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    id: String,
    kind: String,
    ranked: bool,
    #[serde(default)]
    requires: Vec<String>,
    text: Text,
    setup: Setup,
    #[serde(default)]
    zone: Vec<ZoneFile>,
    #[serde(default)]
    step: Vec<LessonStep>,
    repeat: Repeat,
    #[serde(default)]
    advice: Vec<Advice>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    world: String,
    map: String,
    drone: String,
    weather: String,
    flight_mode: FlightMode,
    time_limit_s: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ZoneFile {
    id: String,
    shape: String,
    center_m: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    radius_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    half_m: Option<[f64; 3]>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Repeat {
    needed: u8,
    last: u8,
}

impl Lesson {
    /// `extension` : celle d'un identifiant écrit sans « / ».
    pub fn from_toml(text: &str, extension: &str) -> Result<Self, ModeError> {
        let kind = probe(text)?;
        if kind == "challenge" {
            return Err(ModeError::Newer(format!("genre « {kind} »")));
        }
        let file: File = toml::from_str(text).map_err(bad)?;
        if file.schema != SCHEMA {
            return Err(bad("schema : 1 attendu"));
        }
        if file.kind != "lesson" || file.ranked {
            return Err(bad("kind = \"lesson\" et ranked = false attendus"));
        }
        let id = |text: &str| ContentId::resolve(text, extension).map_err(bad);
        let s = &file.setup;
        if s.world != WORLD {
            return Err(ModeError::Newer("setup.world autre que la Terre".into()));
        }
        if id(&s.weather)?.as_str() != CALM {
            return Err(bad("setup.weather : une leçon se vole par temps calme"));
        }
        if s.map == ANY || s.drone == ANY {
            return Err(bad("setup : une leçon nomme sa carte et son drone"));
        }
        let lesson = Self {
            id: id(&file.id)?,
            text: file.text,
            requires: file
                .requires
                .iter()
                .map(|r| id(r))
                .collect::<Result<_, _>>()?,
            map: id(&s.map)?,
            drone: id(&s.drone)?,
            flight: s.flight_mode,
            time_limit_s: s.time_limit_s,
            zones: file.zone.into_iter().map(zone).collect::<Result<_, _>>()?,
            steps: file.step,
            needed: file.repeat.needed,
            last: file.repeat.last,
            advice: file.advice,
        };
        lesson.check()?;
        Ok(lesson)
    }

    fn check(&self) -> Result<(), ModeError> {
        if self.requires.contains(&self.id) {
            return Err(bad("requires : la leçon elle-même"));
        }
        if !(self.time_limit_s > 0.0 && self.time_limit_s <= MAX_S) {
            return Err(bad("setup.time_limit_s : de 0 à 3 600 s"));
        }
        let twice = |k: usize| self.zones[..k].iter().any(|z| z.id == self.zones[k].id);
        if self.zones.len() > MAX_ZONES || (0..self.zones.len()).any(twice) {
            return Err(bad("[[zone]] : 64 au plus, chacune son nom"));
        }
        if self.steps.is_empty() || self.steps.iter().any(|s| s.success.is_empty()) {
            return Err(bad("[[step]] : une étape au moins, avec `success`"));
        }
        if self.conditions().count() > MAX_RULES {
            return Err(bad("plus de 64 conditions"));
        }
        for c in self.conditions() {
            self.check_condition(c)?;
        }
        self.check_success()?;
        let texts = self.steps.iter().map(|s| &s.text);
        let texts = texts.chain(self.advice.iter().map(|a| &a.text));
        for t in texts.chain([&self.text]).flat_map(|t| [&t.fr, &t.en]) {
            if !is_line(t, MAX_CHARS) || t.trim().is_empty() {
                return Err(bad("text : une ligne de 1 à 200 caractères en fr et en en"));
            }
        }
        let tries = self.advice.iter().map(|a| (a.count, a.last));
        for (needed, last) in tries.chain([(self.needed, self.last)]) {
            if needed == 0 || needed > last || last > MAX_TRIES {
                return Err(bad("essais : au moins 1, pas plus que `last`, 20 au plus"));
            }
        }
        Ok(())
    }

    /// Refuse ce que rien ne peut réussir : conditions qui se contredisent sur une même mesure,
    /// étapes plus longues que le temps permis. Le reste demanderait de connaître la carte.
    fn check_success(&self) -> Result<(), ModeError> {
        let mut steps = 0;
        for s in &self.steps {
            let against = |c: &Condition| s.success.iter().any(|o| c.excludes(o));
            let lost = |c: &Condition| s.fail.iter().any(|f| f.covers(c));
            if s.success.iter().any(|c| against(c) || lost(c)) {
                return Err(bad("[[step]] : conditions contradictoires, jamais réussie"));
            }
            let least = |c: &Condition| match c.measure {
                Measure::Landed => LANDED_STEPS - 1 + c.steps(),
                _ => c.steps(),
            };
            steps += s.success.iter().map(least).max().unwrap_or(0);
        }
        if f64::from(steps) > (self.time_limit_s * 1e3).round() {
            return Err(bad("[[step]] : durées plus longues que le temps permis"));
        }
        Ok(())
    }

    fn conditions(&self) -> impl Iterator<Item = &Condition> {
        let steps = self
            .steps
            .iter()
            .flat_map(|s| s.success.iter().chain(&s.fail));
        steps.chain(self.advice.iter().map(|a| &a.when))
    }

    fn check_condition(&self, c: &Condition) -> Result<(), ModeError> {
        let wrong = |why: &str| Err(bad(format!("{:?} : {why}", c.measure)));
        let known = match (c.measure, c.target.as_deref()) {
            (Measure::Inside | Measure::DistanceM, Some(t)) => self.zones.iter().any(|z| z.id == t),
            (Measure::AxisMoved, Some(t)) => AXES.contains(&t),
            (Measure::Inside | Measure::DistanceM | Measure::AxisMoved, None) => false,
            (_, target) => target.is_none(),
        };
        if !known {
            return wrong("target absente ou inconnue");
        }
        // Zéro compris ; NaN refusé.
        if !(0.0..=self.time_limit_s).contains(&c.for_s) {
            return wrong("for_s : de 0 au temps limite");
        }
        let (low, high) = match c.measure {
            Measure::Inside | Measure::Landed => {
                return match (c.min, c.max) {
                    (None, None) => Ok(()),
                    _ => wrong("sans borne"),
                };
            }
            Measure::HeightM
            | Measure::VerticalSpeedMps
            | Measure::GateMarginM
            | Measure::GateOffsetUpM
            | Measure::GateOffsetSideM => (-MAX_M, MAX_M),
            Measure::TiltDeg => (0.0, 180.0),
            Measure::AxisMoved => (-1.0, 1.0),
            _ => (0.0, MAX_M),
        };
        let possible = |x: Option<f64>| x.is_none_or(|x| (low..=high).contains(&x));
        if c.min.is_none() && c.max.is_none() {
            return wrong("min ou max attendu");
        }
        if !possible(c.min) || !possible(c.max) {
            return wrong("borne impossible");
        }
        if c.min.zip(c.max).is_some_and(|(min, max)| min > max) {
            return wrong("min plus grand que max");
        }
        Ok(())
    }

    /// La leçon regarde les portiques du parcours.
    pub(crate) fn needs_gates(&self) -> bool {
        self.conditions().any(|c| {
            matches!(
                c.measure,
                Measure::GatesPassed
                    | Measure::GateMarginM
                    | Measure::GateOffsetUpM
                    | Measure::GateOffsetSideM
            )
        })
    }

    /// La même leçon, écrite d'une seule façon, avec ses identifiants complets.
    pub fn to_toml(&self) -> String {
        let zone = |z: &LessonZone| {
            let (shape, radius_m, half_m) = match z.shape {
                Shape::Sphere { radius_m } => ("sphere", Some(radius_m), None),
                Shape::Box { half_m } => ("box", None, Some(half_m.to_array())),
            };
            ZoneFile {
                id: z.id.clone(),
                shape: shape.into(),
                center_m: z.center_m.to_array(),
                radius_m,
                half_m,
            }
        };
        let file = File {
            schema: SCHEMA,
            id: self.id.to_string(),
            kind: "lesson".into(),
            ranked: false,
            requires: self.requires.iter().map(ContentId::to_string).collect(),
            text: self.text.clone(),
            setup: Setup {
                world: WORLD.into(),
                map: self.map.to_string(),
                drone: self.drone.to_string(),
                weather: CALM.into(),
                flight_mode: self.flight,
                time_limit_s: self.time_limit_s,
            },
            zone: self.zones.iter().map(zone).collect(),
            step: self.steps.clone(),
            repeat: Repeat {
                needed: self.needed,
                last: self.last,
            },
            advice: self.advice.clone(),
        };
        toml::to_string(&file).expect("textes et nombres")
    }

    /// Empreinte des règles. Ni textes, ni ordre conseillé : les corriger garde la progression.
    pub fn rules_blake3(&self) -> String {
        let mut bare = self.clone();
        bare.requires.clear();
        bare.text = Text::default();
        for t in bare.steps.iter_mut().map(|s| &mut s.text) {
            *t = Text::default();
        }
        for t in bare.advice.iter_mut().map(|a| &mut a.text) {
            *t = Text::default();
        }
        blake3::hash(bare.to_toml().as_bytes()).to_hex().to_string()
    }
}

fn zone(z: ZoneFile) -> Result<LessonZone, ModeError> {
    check_part(&z.id).map_err(bad)?;
    let size = |x: &f64| *x > 0.0 && *x <= MAX_M;
    let shape = match (&*z.shape, z.radius_m, z.half_m) {
        ("sphere", Some(radius_m), None) if size(&radius_m) => Shape::Sphere { radius_m },
        ("box", None, Some(half)) if half.iter().all(size) => Shape::Box {
            half_m: half.into(),
        },
        _ => return Err(bad(format!("zone {} : forme ou taille refusée", z.id))),
    };
    if !z.center_m.iter().all(|x| x.abs() <= MAX_M) {
        return Err(bad(format!("zone {} : centre trop loin", z.id)));
    }
    Ok(LessonZone {
        id: z.id,
        center_m: z.center_m.into(),
        shape,
    })
}
