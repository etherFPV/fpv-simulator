//! Fichier d'une leçon.
use crate::ModeError;
use crate::measure::{LANDED_MPS, LANDED_STEPS};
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

impl Measure {
    /// Valeurs possibles, ou `None` si elle peut n'avoir aucune valeur.
    fn domain(self) -> Option<(f64, f64)> {
        Some(match self {
            Self::Inside
            | Self::Landed
            | Self::GateMarginM
            | Self::GateOffsetUpM
            | Self::GateOffsetSideM
            | Self::TouchdownSpeedMps => return None,
            Self::HeightM | Self::VerticalSpeedMps => (-MAX_M, MAX_M),
            Self::TiltDeg => (0.0, 180.0),
            Self::AxisMoved => (-1.0, 1.0),
            _ => (0.0, MAX_M),
        })
    }

    /// Comptée depuis le début de l'étape, à partir de 0.
    fn restarts(self) -> bool {
        matches!(
            self,
            Self::PathM | Self::GatesPassed | Self::ThrottleReversalsPerS
        )
    }
}

impl LessonStep {
    /// Où aller, depuis le départ : la zone de la première réussite qui en demande une.
    pub fn aim(&self, zones: &[LessonZone]) -> Option<(DVec3, Shape)> {
        self.success.iter().find_map(|c| {
            let zone = zones.iter().find(|z| Some(&z.id) == c.target.as_ref());
            match c.measure {
                Measure::Inside => zone.map(|z| (z.center_m, z.shape)),
                Measure::DistanceM => zone
                    .zip(c.max)
                    .map(|(z, radius_m)| (z.center_m, Shape::Sphere { radius_m })),
                _ => None,
            }
        })
    }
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

    fn contains(&self, x: f64) -> bool {
        let (min, max) = self.range();
        (min..=max).contains(&x)
    }

    /// Elle, et ce qu'elle impose à la vitesse : un drone posé est immobile, et ne descend jamais
    /// plus vite qu'il n'avance.
    fn implied(&self) -> Vec<Self> {
        let limit = |measure, from: &Self, min, max| Self {
            measure,
            target: None,
            min,
            max: Some(max),
            ..from.clone()
        };
        let mut all = vec![self.clone()];
        if self.measure == Measure::Landed {
            let mut slow = limit(Measure::SpeedMps, self, None, LANDED_MPS);
            slow.for_s = f64::from(LANDED_STEPS - 1 + self.steps()) * 1e-3;
            all.push(slow);
        }
        let speed = all.iter().find(|c| c.measure == Measure::SpeedMps);
        let vertical = speed.and_then(|c| {
            let max = c.max?;
            Some(limit(Measure::VerticalSpeedMps, c, Some(-max), max))
        });
        all.extend(vertical);
        all
    }

    /// Où elle oblige le drone à être. `None` : pas une condition de lieu.
    fn region(&self, zones: &[LessonZone]) -> Option<Region> {
        let zone = || zones.iter().find(|z| Some(&z.id) == self.target.as_ref());
        Some(match self.measure {
            Measure::Inside => zone()?.into(),
            Measure::DistanceM => Region::Ball(zone()?.center_m, self.max?),
            Measure::HeightM => {
                let (min, max) = self.range();
                let far = DVec3::splat(f64::INFINITY);
                Region::Box(DVec3 { z: min, ..-far }, DVec3 { z: max, ..far })
            }
            _ => return None,
        })
    }

    /// Vraie sans jouer : drone au sol au départ, ou étape à peine commencée. `before` : réussite
    /// de l'étape d'avant.
    fn is_given(&self, before: Option<&LessonStep>, zones: &[LessonZone]) -> bool {
        if self.measure.domain().is_some_and(|d| self.contains_all(d)) {
            return true;
        }
        let Some(before) = before else {
            return match self.measure {
                Measure::Inside => self.region(zones).is_some_and(|r| r.contains(DVec3::ZERO)),
                Measure::DistanceM => {
                    let zone = zones.iter().find(|z| Some(&z.id) == self.target.as_ref());
                    zone.is_some_and(|z| self.contains(z.center_m.length()))
                }
                Measure::AxisMoved if self.target.as_deref() == Some("throttle") => {
                    self.contains(-1.0)
                }
                m => m.domain().is_some() && self.contains(0.0),
            };
        };
        if self.steps() > 1 {
            return false;
        }
        if self.measure.restarts() {
            return self.contains(0.0);
        }
        let lasts = self.measure == Measure::Inside || self.measure.domain().is_some();
        let mut had = before.success.iter().flat_map(Self::implied);
        lasts && had.any(|p| p.same_measure(self) && self.contains_all(p.range()))
    }

    fn contains_all(&self, (low, high): (f64, f64)) -> bool {
        let (min, max) = self.range();
        min <= low && high <= max
    }
}

/// Lieu imposé, depuis le départ.
enum Region {
    Ball(DVec3, f64),
    /// Deux coins opposés.
    Box(DVec3, DVec3),
}

impl From<&LessonZone> for Region {
    fn from(z: &LessonZone) -> Self {
        match z.shape {
            Shape::Sphere { radius_m } => Self::Ball(z.center_m, radius_m),
            Shape::Box { half_m } => Self::Box(z.center_m - half_m, z.center_m + half_m),
        }
    }
}

impl Region {
    /// Aucun point commun.
    fn is_apart(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ball(a, r), Self::Ball(b, s)) => a.distance(*b) > r + s,
            (Self::Box(a, b), Self::Box(c, d)) => a.max(*c).cmpgt(b.min(*d)).any(),
            (Self::Ball(p, r), Self::Box(a, b)) | (Self::Box(a, b), Self::Ball(p, r)) => {
                p.distance(p.clamp(*a, *b)) > *r
            }
        }
    }

    fn contains(&self, p: DVec3) -> bool {
        !self.is_apart(&Self::Ball(p, 0.0))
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

/// Donné après un échec si `when` a été vraie dans cet essai, et dans au moins `count` des `last`
/// derniers.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Advice {
    /// Regardé pendant cette étape seulement, à partir de 1. `None` : pendant tout l'essai.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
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
    /// Pieds d'une personne simulée, depuis le départ, en ENU : le jeu y montre une silhouette, et
    /// le drone la heurte. Les distances se mesurent depuis des zones posées au même endroit.
    pub person_m: Option<DVec3>,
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
/// L'affichage reçoit le texte entier dans 256 octets, zéro final compris.
const MAX_TEXT_BYTES: usize = 255;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    person_m: Option<[f64; 3]>,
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
            person_m: file.person_m.map(DVec3::from_array),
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
        if self
            .person_m
            .is_some_and(|p| !p.is_finite() || p.abs().max_element() > MAX_M)
        {
            return Err(bad("person_m : à 10 km du départ au plus"));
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
            if !is_line(t, MAX_CHARS) || t.len() > MAX_TEXT_BYTES || t.trim().is_empty() {
                return Err(bad(
                    "text : une ligne de 1 à 200 caractères et 255 octets en fr et en en",
                ));
            }
        }
        let steps = 1..=self.steps.len() as u32;
        if self
            .advice
            .iter()
            .any(|a| a.step.is_some_and(|n| !steps.contains(&n)))
        {
            return Err(bad("[[advice]] step : étape inconnue"));
        }
        let tries = self.advice.iter().map(|a| (a.count, a.last));
        for (needed, last) in tries.chain([(self.needed, self.last)]) {
            if needed == 0 || needed > last || last > MAX_TRIES {
                return Err(bad("essais : au moins 1, pas plus que `last`, 20 au plus"));
            }
        }
        Ok(())
    }

    /// Refuse une étape réussie sans rien faire, et ce qui se voit d'une étape impossible. Pas vu,
    /// à essayer en vol : trois lieux qui se touchent deux à deux sans point commun, `distance_m
    /// min` contre une zone, un échec par zones ou par nombre de portiques, une condition que
    /// l'étape d'avant rend seulement probable, et tout ce qui dépend de la carte ou du drone.
    fn check_success(&self) -> Result<(), ModeError> {
        let mut steps = 0;
        for (k, s) in self.steps.iter().enumerate() {
            let before = k.checked_sub(1).map(|k| &self.steps[k]);
            let refuse = |why: &str| Err(bad(format!("[[step]] numéro {} : {why}", k + 1)));
            // Un échec donné, au plus aussi long, empêche de réussir sans rien faire.
            let given = |c: &&Condition| c.is_given(before, &self.zones);
            let last = s.success.iter().map(Condition::steps).max().unwrap_or(0);
            let fails = s.fail.iter().filter(given).any(|f| f.steps() <= last);
            if s.success.iter().all(|c| given(&c)) && !fails {
                return refuse("réussie sans rien faire");
            }
            if self.never(s, k == 0) {
                return refuse("conditions contradictoires, jamais réussie");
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

    fn never(&self, s: &LessonStep, first: bool) -> bool {
        let success: Vec<_> = s.success.iter().flat_map(Condition::implied).collect();
        let places: Vec<_> = success
            .iter()
            .filter_map(|c| c.region(&self.zones))
            .collect();
        // Un échec qui dure peut être évité ; un échec immédiat, non.
        let now: Vec<_> = s.fail.iter().filter(|f| f.steps() == 1).collect();
        let lost_at_once = |f: &&Condition| match f.measure {
            // Le décollage se fait sous 1 m.
            Measure::HeightM => first && f.contains_all((0.0, 1.0)),
            m => m.restarts() && f.contains(0.0),
        };
        success
            .iter()
            .any(|c| success.iter().any(|o| c.excludes(o)) || s.fail.iter().any(|f| f.covers(c)))
            || places.iter().any(|a| places.iter().any(|b| a.is_apart(b)))
            || now.iter().any(lost_at_once)
            || now.iter().any(|f| all_lost(f, &now, &success))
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
            Measure::GateMarginM | Measure::GateOffsetUpM | Measure::GateOffsetSideM => {
                (-MAX_M, MAX_M)
            }
            m => m.domain().unwrap_or((0.0, MAX_M)),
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
            person_m: self.person_m.map(|p| p.to_array()),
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

/// Ensemble, les échecs `now` couvrent toutes les valeurs permises de la mesure de `f`.
fn all_lost(f: &Condition, now: &[&Condition], success: &[Condition]) -> bool {
    let wanted = success.iter().filter(|c| c.same_measure(f));
    let wanted = wanted.map(Condition::range);
    let allowed = wanted.chain(f.measure.domain());
    let Some((low, high)) = allowed.reduce(|(a, b), (c, d)| (a.max(c), b.min(d))) else {
        return false;
    };
    let same = now.iter().filter(|o| o.same_measure(f));
    let mut fails: Vec<_> = same.map(|o| o.range()).collect();
    fails.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lost = low;
    for (min, max) in fails {
        if min <= lost {
            lost = lost.max(max);
        }
    }
    // Rien avant `low` ne compte : il faut au moins un échec qui parte de là.
    lost >= high && now.iter().any(|o| o.same_measure(f) && o.contains(low))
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
