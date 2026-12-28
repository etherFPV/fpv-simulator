//! Tracé d'un tour, dans le fichier [`Trace::file_name`], à côté du paquet : ce que suit un drone piloté
//! par l'ordinateur. Le paquet `.dsmap` ne le contient pas et ne change pas.
use content_id::ContentId;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub const TRACE_FORMAT: u32 = 1;
/// Taille du fichier. Un tour de 200 m pour un 5 pouces en fait moins d'un centième.
pub const MAX_TRACE: u64 = 32 << 20;
/// Écart admis entre les deux bouts du tour, et entre une distance écrite et la place des points.
const CLOSED_M: f64 = 1e-3;
// Bornes larges : elles écartent un fichier absurde, pas un tour difficile.
/// Distance à l'origine, sur chaque axe [supposé].
const MAX_PLACE_M: f64 = 10_000.0;
/// D'un point au suivant [supposé] ; un 5 pouces a un point tous les 9 cm.
const MAX_STEP_M: f64 = 1.0;
/// Virage de 1 cm de rayon [supposé].
const MAX_CURVATURE: f64 = 100.0;
/// Bien plus que tout drone de course [supposé].
const MAX_SPEED_MPS: f64 = 200.0;
/// Plus lent, le drone n'avance plus [supposé]. Seul le départ est arrêté.
const MIN_SPEED_MPS: f64 = 0.1;

/// Un point du tracé. Dans le fichier, une ligne de douze nombres : place, direction, courbure,
/// distance, vitesse, durée.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 12]", into = "[f64; 12]")]
pub struct TracePoint {
    pub position_m: [f64; 3],
    /// Unitaire.
    pub direction: [f64; 3],
    /// Vers le centre du virage, en 1/m.
    pub curvature: [f64; 3],
    /// Distance depuis le début.
    pub along_m: f64,
    /// Vitesse possible, estimée.
    pub speed_mps: f64,
    pub time_s: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TracePass {
    /// Rang du point du tour où l'élément est franchi.
    pub point: usize,
    pub element: String,
    /// Faux pour un point de contournement.
    pub counted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub format: u32,
    /// Version des règles qui ont donné les vitesses.
    pub rules: String,
    /// Carte, comme dans le manifeste de son paquet.
    pub content_id: String,
    pub version: String,
    pub map_hash: String,
    pub drone_id: String,
    pub params_blake3: String,
    /// Du départ, à hauteur de vol, au premier passage.
    pub approach: Vec<TracePoint>,
    /// Un tour : le dernier point est au même endroit que le premier.
    pub points: Vec<TracePoint>,
    pub passes: Vec<TracePass>,
}

#[derive(Debug)]
pub enum TraceRefused {
    TooBig,
    Io(std::io::Error),
    Unreadable(serde_json::Error),
    UnknownFormat(u32),
    /// Le tracé d'une autre carte, ou d'une autre version.
    OtherMap(String),
    /// Un autre drone, ou d'autres réglages physiques : ses vitesses ne valent pas.
    OtherDrone(String),
    /// Contenu incohérent.
    Broken(&'static str),
}

impl fmt::Display for TraceRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig => write!(f, "tracé refusé : plus de {} Mio", MAX_TRACE >> 20),
            Self::Io(e) => write!(f, "tracé illisible : {e}"),
            Self::Unreadable(e) => write!(f, "tracé illisible : {e}"),
            Self::UnknownFormat(v) => write!(f, "tracé au format {v}, inconnu de ce programme"),
            Self::OtherMap(id) => write!(f, "tracé refusé : fait pour une autre carte, {id}"),
            Self::OtherDrone(id) => write!(f, "tracé refusé : fait pour un autre drone, {id}"),
            Self::Broken(why) => write!(f, "tracé refusé : {why}"),
        }
    }
}

impl std::error::Error for TraceRefused {}

impl From<[f64; 12]> for TracePoint {
    fn from(n: [f64; 12]) -> Self {
        let [x, y, z, dx, dy, dz, cx, cy, cz, along_m, speed_mps, time_s] = n;
        Self {
            position_m: [x, y, z],
            direction: [dx, dy, dz],
            curvature: [cx, cy, cz],
            along_m,
            speed_mps,
            time_s,
        }
    }
}

impl From<TracePoint> for [f64; 12] {
    fn from(p: TracePoint) -> Self {
        let ([x, y, z], [dx, dy, dz], [cx, cy, cz]) = (p.position_m, p.direction, p.curvature);
        [
            x,
            y,
            z,
            dx,
            dy,
            dz,
            cx,
            cy,
            cz,
            p.along_m,
            p.speed_mps,
            p.time_s,
        ]
    }
}

impl Trace {
    /// Lit le tracé fait pour cette carte et ce drone. Ne suit pas un lien, et ne lit jamais plus
    /// que la taille permise.
    pub fn read(path: &Path, map_hash: &str, params_blake3: &str) -> Result<Self, TraceRefused> {
        let mut options = OpenOptions::new();
        // Sans attendre l'autre bout d'un tube.
        options
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = options.open(path).map_err(TraceRefused::Io)?;
        if !file.metadata().map_err(TraceRefused::Io)?.is_file() {
            return Err(TraceRefused::Broken("ce n'est pas un fichier ordinaire"));
        }
        let mut bytes = vec![];
        let mut limited = file.take(MAX_TRACE + 1);
        limited.read_to_end(&mut bytes).map_err(TraceRefused::Io)?;
        Self::from_json(&bytes, map_hash, params_blake3)
    }

    pub fn from_json(
        bytes: &[u8],
        map_hash: &str,
        params_blake3: &str,
    ) -> Result<Self, TraceRefused> {
        #[derive(Deserialize)]
        struct Head {
            format: u32,
        }
        if bytes.len() as u64 > MAX_TRACE {
            return Err(TraceRefused::TooBig);
        }
        // D'abord le format : la suite peut avoir changé.
        let head: Head = serde_json::from_slice(bytes).map_err(TraceRefused::Unreadable)?;
        if head.format != TRACE_FORMAT {
            return Err(TraceRefused::UnknownFormat(head.format));
        }
        let trace: Self = serde_json::from_slice(bytes).map_err(TraceRefused::Unreadable)?;
        if trace.map_hash != map_hash {
            let id = format!("{} {}", trace.content_id, trace.version);
            return Err(TraceRefused::OtherMap(id));
        }
        if trace.params_blake3 != params_blake3 {
            return Err(TraceRefused::OtherDrone(trace.drone_id));
        }
        trace.sound()?;
        Ok(trace)
    }

    /// Nom du fichier : un par version de carte et par drone. `+` n'existe dans aucun identifiant.
    pub fn file_name(version: &str, drone: &ContentId) -> String {
        let (extension, name) = (drone.extension(), drone.name());
        format!("{version}.{extension}+{name}.trace.json")
    }

    /// Le fichier, contrôlé comme à la lecture.
    pub fn to_json(&self) -> Result<String, TraceRefused> {
        self.sound()?;
        let text = serde_json::to_string(self).map_err(TraceRefused::Unreadable)? + "\n";
        if text.len() as u64 > MAX_TRACE {
            return Err(TraceRefused::TooBig);
        }
        Ok(text)
    }

    /// Un pilote peut le suivre sans rien vérifier d'autre.
    fn sound(&self) -> Result<(), TraceRefused> {
        let must = |ok: bool, why| ok.then_some(()).ok_or(TraceRefused::Broken(why));
        must(!self.approach.is_empty(), "arrivée absente")?;
        must(self.points.len() >= 2, "tour absent")?;
        for list in [&self.approach, &self.points] {
            for p in list {
                let numbers = <[f64; 12]>::from(*p);
                must(numbers.iter().all(|n| n.is_finite()), "nombre infini")?;
                let [x, y, z] = p.direction;
                let unit = (x * x + y * y + z * z - 1.0).abs() < 1e-3;
                must(unit, "direction qui n'est pas unitaire")?;
                let near = p.position_m.iter().all(|n| n.abs() <= MAX_PLACE_M);
                must(near, "point trop loin")?;
                let [x, y, z] = p.curvature;
                let bend = (x * x + y * y + z * z).sqrt();
                must(bend <= MAX_CURVATURE, "virage trop serré")?;
                let speed = (0.0..=MAX_SPEED_MPS).contains(&p.speed_mps);
                must(speed, "vitesse impossible")?;
            }
            let zero = list[0].along_m == 0.0 && list[0].time_s == 0.0;
            must(zero, "distance ou durée qui ne part pas de zéro")?;
            for w in list.windows(2) {
                let (along, time) = (w[1].along_m - w[0].along_m, w[1].time_s - w[0].time_s);
                must(along >= 0.0 && time >= 0.0, "distance ou durée qui recule")?;
                let gap = apart(&w[0], &w[1]);
                must(gap <= MAX_STEP_M, "saut entre deux points")?;
                // Un arc entre deux points voisins est à peine plus long que sa corde.
                let true_length = along >= gap - CLOSED_M && along <= 2.0 * gap + CLOSED_M;
                must(true_length, "distance fausse")?;
                must(w[1].speed_mps >= MIN_SPEED_MPS, "drone arrêté")?;
                let slowest = (along + CLOSED_M) / MIN_SPEED_MPS;
                let fastest = (along - CLOSED_M) / MAX_SPEED_MPS;
                must((fastest..=slowest).contains(&time), "durée fausse")?;
                let ahead =
                    |k: usize| w[0].direction[k] * (w[1].position_m[k] - w[0].position_m[k]);
                let onward = ahead(0) + ahead(1) + ahead(2) > 0.0 || gap <= CLOSED_M;
                must(onward, "direction à l'envers")?;
            }
        }
        let (first, last) = (self.points[0], self.points[self.points.len() - 1]);
        must(apart(&first, &last) <= CLOSED_M, "tour non fermé")?;
        must(first.speed_mps >= MIN_SPEED_MPS, "drone arrêté")?;
        let end = &self.approach[self.approach.len() - 1];
        must(apart(end, &first) <= MAX_STEP_M, "arrivée loin du tour")?;
        must(
            self.passes.iter().any(|p| p.counted),
            "aucun passage compté",
        )?;
        let onward = self.passes.windows(2).all(|w| w[0].point < w[1].point);
        must(onward, "passages dans le désordre")?;
        // Le dernier point est déjà le tour suivant.
        let inside = |p: &TracePass| p.point < self.points.len() - 1;
        must(self.passes.iter().all(inside), "passage hors du tour")
    }
}

/// En ligne droite, en mètres.
fn apart(a: &TracePoint, b: &TracePoint) -> f64 {
    let gap = [0, 1, 2].map(|k| b.position_m[k] - a.position_m[k]);
    gap.iter().map(|d| d * d).sum::<f64>().sqrt()
}
