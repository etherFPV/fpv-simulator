//! Catalogue de contenus : un identifiant donne des données contrôlées, jamais d'autres à la place.
//!
//! Une extension est un dossier : `extension.toml` y liste chaque contenu et chaque fichier, avec
//! sa taille, son empreinte, son origine et sa licence. L'ouverture contrôle la liste, les noms et
//! les tailles : un problème dans un contenu ne touche que lui, ailleurs il refuse l'extension.
//! L'empreinte se vérifie au chargement, sur les octets mêmes qui servent ensuite.
//! À résoudre avant le vol : rien n'est lu pendant.
use content_id::{ContentId, check_extension, check_part};
use drone_params::DroneParams;
use drone_rules::{DuelMode, Lesson, Mode, ModeError};
use map_format::{MAX_TRACE, Package, Trace, is_version};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use weather::{Planet, Scenario};

pub const MANIFEST: &str = "extension.toml";
/// Signature du manifeste, absente de sa liste. Le catalogue l'admet sans la juger.
pub const SIGNATURE: &str = "extension.sig";
const SCHEMA: u32 = 1;
/// Nom pendant l'écriture, avant de prendre la place du manifeste.
const PART: &str = ".extension.toml.part";
/// Limites de la conception, section 5. Celles du manifeste et des chemins bornent la mémoire.
const MAX_FILES: usize = 20_000;
const MAX_TOTAL: u64 = 4 << 30;
const MAX_FILE: u64 = 512 << 20;
const MAX_MANIFEST: u64 = 4 << 20;
const MAX_PATH: usize = 200;
/// Un manifeste de quelques Mio ne doit pas faire créer des millions de dossiers.
const MAX_DEPTH: usize = 8;
const MAX_FOLDERS: usize = 2_000;
/// Des données seulement, même signées : ni programme, ni contenu d'Unreal.
const FILE_TYPES: [&str; 5] = [".toml", ".json", ".txt", ".md", ".dscol"];
/// Fiche ou réglages d'un drone.
const MAX_DRONE_FILE: u64 = 1 << 20;
/// Météo, mode de jeu ou monde : un seul fichier.
const MAX_SMALL_FILE: u64 = 64 << 10;
const MAX_TITLE: usize = 64;

type Check = fn(&ContentCatalog, &ContentId) -> Result<(), CatalogError>;

/// Tous les genres connus, avec leur contrôle complet.
const KINDS: [(&str, Check); 6] = [
    (DRONE, |c, id| c.drone(id).map(drop)),
    (MAP, |c, id| c.map(id).map(drop)),
    (WEATHER, |c, id| c.weather(id).map(drop)),
    (MODE, |c, id| match c.duel(id) {
        Err(CatalogError::NotFound { .. }) => c.mode(id).map(drop),
        duel => duel.map(drop),
    }),
    (LESSON, |c, id| c.lesson(id).map(drop)),
    (WORLD, |c, id| c.world(id).map(drop)),
];
const DRONE: &str = "drone";
const MAP: &str = "map";
const WEATHER: &str = "weather";
const MODE: &str = "mode";
/// À part des modes : un menu qui ne connaît pas les leçons les ignore.
const LESSON: &str = "lesson";
const WORLD: &str = "world";
/// Ambiances que le jeu sait montrer.
const LOOKS: [&str; 4] = ["clear", "overcast", "evening", "night"];
/// Dans l'ordre alphabétique.
const DRONE_FILES: [&str; 2] = ["betaflight.txt", "physics.toml"];

/// Octets contrôlés, par chemin relatif au contenu.
type Files = BTreeMap<String, Vec<u8>>;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Title {
    pub fr: String,
    pub en: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: ContentId,
    pub kind: &'static str,
    pub title: Title,
    /// Drone comparé à de vrais vols. Faux si l'extension n'en dit rien.
    pub calibrated: bool,
    /// Ambiances d'une carte, la première par défaut. Vide : temps clair.
    pub looks: Vec<&'static str>,
    /// Drone conseillé pour une carte : celui de son contrôle.
    pub drone: Option<ContentId>,
}

#[derive(Clone, Debug)]
pub struct DroneContent {
    pub params: DroneParams,
    /// Réglages Betaflight.
    pub settings: String,
}

#[derive(Debug)]
pub enum CatalogError {
    Io(PathBuf, std::io::Error),
    /// Manifeste illisible, champ inconnu ou valeur refusée.
    Manifest(String),
    UnknownSchema(u32),
    /// Fichier présent mais absent du manifeste, ou lien.
    Unlisted(String),
    /// Fichier ou dossier que le système refuse d'ouvrir.
    Unreadable(String),
    /// Fichier du manifeste absent du disque.
    Missing(String),
    /// Le fichier n'a plus la taille ou l'empreinte du manifeste.
    Changed(String),
    NotFound {
        id: String,
        kind: &'static str,
    },
    Content {
        id: String,
        reason: String,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(p, e) => write!(f, "{} : {}", p.display(), content_id::system(e)),
            Self::Manifest(reason) => write!(f, "extension refusée : {MANIFEST} : {reason}"),
            Self::UnknownSchema(v) => write!(f, "extension au format {v}, inconnu de ce jeu"),
            Self::Unlisted(p) => write!(f, "extension refusée : {p} n'est pas dans {MANIFEST}"),
            Self::Unreadable(p) => write!(f, "extension illisible : {p} ne s'ouvre pas"),
            Self::Missing(p) => write!(f, "extension incomplète : {p} manque"),
            Self::Changed(p) => write!(f, "extension abîmée : {p} ne correspond plus à {MANIFEST}"),
            Self::NotFound { id, kind } => write!(f, "contenu manquant : {id} ({kind})"),
            Self::Content { id, reason } => write!(f, "contenu {id} refusé : {reason}"),
        }
    }
}

impl std::error::Error for CatalogError {}

fn bad(reason: impl ToString) -> CatalogError {
    CatalogError::Manifest(content_id::excerpt(reason.to_string(), 500))
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> CatalogError {
    let path = path.to_path_buf();
    move |e| CatalogError::Io(path.clone(), e)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    schema: u32,
    id: String,
    version: String,
    title: Title,
    author: String,
    license: String,
    requires: Option<Requires>,
    content: Vec<Declared>,
    #[serde(default)]
    file: Vec<Listed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Requires {
    /// Version la plus ancienne du jeu qui sait lire cette extension.
    game: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declared {
    kind: String,
    /// Nom court.
    id: String,
    title: Title,
    /// Un fichier, ou un dossier entier.
    path: String,
    #[serde(default)]
    calibrated: bool,
    #[serde(default)]
    looks: Vec<String>,
    drone: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    path: String,
    bytes: u64,
    blake3: String,
    origin: String,
    license: String,
}

impl Manifest {
    fn parse(text: &str) -> Result<Self, CatalogError> {
        #[derive(Deserialize)]
        struct Probe {
            schema: u32,
        }
        // La version d'abord : un format futur aura d'autres champs.
        let probe: Probe = toml::from_str(text).map_err(bad)?;
        if probe.schema != SCHEMA {
            return Err(CatalogError::UnknownSchema(probe.schema));
        }
        toml::from_str(text).map_err(bad)
    }

    /// Contrôle tout ce qui se voit sans lire les autres fichiers.
    fn check(self, dir: &Path) -> Result<ContentCatalog, CatalogError> {
        if self.format != "drone-extension" || self.schema != SCHEMA {
            return Err(bad(format!("format « {} » inconnu", self.format)));
        }
        check_extension(&self.id).map_err(bad)?;
        if !is_version(&self.version) {
            let message = "trois nombres attendus, comme 1.0.0";
            return Err(bad(format!("version « {} » : {message}", self.version)));
        }
        check_title(&self.title, "extension")?;
        // Montré au joueur, comme les titres.
        if self.author.trim().is_empty() || !content_id::is_line(&self.author, MAX_TITLE) {
            let message = format!("author : 1 à {MAX_TITLE} caractères affichables attendus");
            return Err(bad(message));
        }
        filled(&self.license, "license")?;
        let game = self.requires.map(|r| r.game);
        if game.as_deref().is_some_and(|v| !is_version(v)) {
            return Err(bad("requires.game : trois nombres attendus, comme 1.0.0"));
        }

        if self.file.len() > MAX_FILES {
            return Err(bad(format!("plus de {MAX_FILES} fichiers")));
        }
        let total = self
            .file
            .iter()
            .fold(0, |t: u64, f| t.saturating_add(f.bytes));
        if total > MAX_TOTAL {
            return Err(bad("plus de 4 Gio en tout"));
        }
        let mut files = BTreeMap::new();
        let mut names = Names::default();
        names.add(MANIFEST)?;
        names.add(SIGNATURE)?;
        for f in self.file {
            check_path(&f.path)?;
            if !FILE_TYPES.iter().any(|end| f.path.ends_with(end)) {
                let types = FILE_TYPES.join(", ");
                return Err(bad(format!("{} : seuls {types} sont permis", f.path)));
            }
            names.add(&f.path)?;
            filled(&f.origin, &format!("{} : origin", f.path))?;
            filled(&f.license, &format!("{} : license", f.path))?;
            if f.bytes > MAX_FILE {
                return Err(bad(format!("{} : trop gros", f.path)));
            }
            let hash = f.blake3.strip_prefix("b3:");
            let hash = hash.and_then(|h| blake3::Hash::from_hex(h).ok());
            let hash = hash.ok_or_else(|| bad(format!("{} : empreinte illisible", f.path)))?;
            files.insert(f.path, (f.bytes, hash));
        }

        let mut catalog = ContentCatalog {
            dir: dir.into(),
            id: self.id,
            title: self.title,
            author: self.author,
            game,
            files,
            entries: vec![],
            places: BTreeMap::new(),
            version: self.version,
            faults: BTreeMap::new(),
        };
        for c in self.content {
            check_part(&c.id).map_err(bad)?;
            let id = ContentId::resolve(&c.id, &catalog.id).map_err(bad)?;
            let known = KINDS.iter().find(|(kind, _)| *kind == c.kind);
            let kind = known.ok_or_else(|| bad(format!("{id} : genre « {} » inconnu", c.kind)))?;
            check_title(&c.title, &c.id)?;
            check_path(&c.path)?;
            if catalog.inside(&c.path).next().is_none() {
                return Err(bad(format!("{id} : aucun fichier dans {}", c.path)));
            }
            if c.calibrated && kind.0 != DRONE {
                return Err(bad(format!("{id} : « calibrated » est réservé aux drones")));
            }
            if !c.looks.is_empty() && kind.0 != MAP {
                return Err(bad(format!("{id} : « looks » est réservé aux cartes")));
            }
            if c.drone.is_some() && kind.0 != MAP {
                return Err(bad(format!("{id} : « drone » est réservé aux cartes")));
            }
            let drone = c.drone.map(|d| ContentId::resolve(&d, &catalog.id));
            let drone = drone.transpose().map_err(bad)?;
            let looks = check_looks(&c.looks).map_err(|e| bad(format!("{id} : {e}")))?;
            catalog.faults.insert(c.path.clone(), None);
            let place = (kind.0, c.path);
            if catalog.places.insert(id.clone(), place).is_some() {
                return Err(bad(format!("{id} : identifiant répété")));
            }
            catalog.entries.push(Entry {
                id,
                kind: kind.0,
                title: c.title,
                calibrated: c.calibrated,
                looks,
                drone,
            });
        }
        for e in &catalog.entries {
            let Some(d) = &e.drone else { continue };
            // Un drone d'une autre extension ne se vérifie pas ici : le menu l'ignore s'il manque.
            let place = catalog.places.get(d);
            if d.extension() == catalog.id && place.is_none_or(|p| p.0 != DRONE) {
                return Err(bad(format!("{} : drone conseillé « {d} » inconnu", e.id)));
            }
        }
        Ok(catalog)
    }
}

fn filled(value: &str, field: &str) -> Result<(), CatalogError> {
    if value.trim().is_empty() {
        return Err(bad(format!("{field} : valeur vide")));
    }
    Ok(())
}

fn check_title(t: &Title, of: &str) -> Result<(), CatalogError> {
    for text in [&t.fr, &t.en] {
        filled(text, &format!("{of} : title"))?;
        if !content_id::is_line(text, MAX_TITLE) {
            let message = format!("{of} : titre de {MAX_TITLE} caractères affichables au plus");
            return Err(bad(message));
        }
    }
    Ok(())
}

fn check_looks(names: &[String]) -> Result<Vec<&'static str>, String> {
    let mut looks = vec![];
    for name in names {
        let Some(known) = LOOKS.into_iter().find(|l| l == name) else {
            let all = LOOKS.join(", ");
            return Err(format!("ambiance « {name} » inconnue ; possibles : {all}"));
        };
        if looks.contains(&known) {
            return Err(format!("ambiance « {name} » répétée"));
        }
        looks.push(known);
    }
    Ok(looks)
}

/// Chemin ASCII, relatif, sans détour, que Windows accepte aussi.
fn check_path(path: &str) -> Result<(), CatalogError> {
    let allowed = |b: u8| (b.is_ascii_graphic() || b == b' ') && !br#"\<>:"|?*"#.contains(&b);
    // Refuse aussi « . » et « .. ».
    let plain = |part: &str| !part.is_empty() && !part.ends_with(['.', ' ']) && !reserved(part);
    let short = path.len() <= MAX_PATH && path.split('/').count() <= MAX_DEPTH;
    if short && path.bytes().all(allowed) && path.split('/').all(plain) {
        return Ok(());
    }
    Err(bad(format!("chemin « {path} » refusé")))
}

/// Nom d'appareil de Windows, même suivi d'une extension.
fn reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end();
    let stem = stem.to_ascii_lowercase();
    let port = stem.strip_prefix("com").or(stem.strip_prefix("lpt"));
    matches!(&*stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || port.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
}

/// Fichiers et dossiers déjà vus : en minuscules, le vrai nom et « est un dossier ».
#[derive(Default)]
struct Names {
    seen: BTreeMap<String, (String, bool)>,
    folders: usize,
}

impl Names {
    /// Refuse un nom déjà pris, même avec d'autres majuscules.
    fn add(&mut self, path: &str) -> Result<(), CatalogError> {
        let folders = path.match_indices('/').map(|(end, _)| (&path[..end], true));
        for (name, folder) in folders.chain([(path, false)]) {
            let new = (name.to_owned(), folder);
            let old = self.seen.insert(name.to_ascii_lowercase(), new.clone());
            self.folders += usize::from(folder && old.is_none());
            if self.folders > MAX_FOLDERS {
                return Err(bad(format!("plus de {MAX_FOLDERS} dossiers")));
            }
            if old.is_some_and(|old| old != new || !folder) {
                return Err(bad(format!("{path} : nom déjà pris, aux majuscules près")));
            }
        }
        Ok(())
    }
}

/// Extension ouverte. Ne change plus ensuite.
#[derive(Debug)]
pub struct ContentCatalog {
    dir: PathBuf,
    id: String,
    title: Title,
    author: String,
    game: Option<String>,
    /// Taille et empreinte de chaque fichier.
    files: BTreeMap<String, (u64, blake3::Hash)>,
    /// Dans l'ordre du manifeste.
    entries: Vec<Entry>,
    /// Genre et chemin.
    places: BTreeMap<ContentId, (&'static str, String)>,
    version: String,
    /// Premier problème vu à l'ouverture, par chemin de contenu.
    faults: BTreeMap<String, Option<Fault>>,
}

/// Genre du refus et fichier en cause.
type Fault = (fn(String) -> CatalogError, String);

impl ContentCatalog {
    /// Contrôle le manifeste, puis la présence et la taille de chaque fichier. Un contenu
    /// incomplet reste dans la liste : voir [`Self::problem`].
    pub fn open(dir: &Path) -> Result<Self, CatalogError> {
        Self::declared(dir, &read_manifest(dir)?)?.compare()
    }

    /// Contrôle le seul texte d'un manifeste. Rien n'est lu dans `dir` : voir [`Self::compare`].
    pub fn declared(dir: &Path, manifest: &str) -> Result<Self, CatalogError> {
        Manifest::parse(manifest)?.check(dir)
    }

    /// Compare la liste du manifeste au dossier.
    pub fn compare(self) -> Result<Self, CatalogError> {
        let mut catalog = self;
        let (found, closed) = walk(&catalog.dir)?;
        // En premier : ce qui manque dessous n'en est que la suite.
        let closed = closed.into_iter();
        let mut faults: Vec<Fault> = closed
            .map(|path| (CatalogError::Unreadable as fn(_) -> _, path))
            .collect();
        for (path, size) in &found {
            if size.is_none() || !catalog.files.contains_key(path) {
                faults.push((CatalogError::Unlisted, path.clone()));
            }
        }
        for (path, (bytes, _)) in &catalog.files {
            match found.get(path) {
                None => faults.push((CatalogError::Missing, path.clone())),
                Some(Some(size)) if size != bytes => {
                    faults.push((CatalogError::Changed, path.clone()));
                }
                Some(_) => {}
            }
        }
        for (error, path) in faults {
            let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
            let mut inside = false;
            for part in folders.chain([&*path]) {
                if let Some(first) = catalog.faults.get_mut(part) {
                    first.get_or_insert_with(|| (error, path.clone()));
                    inside = true;
                }
            }
            if !inside {
                return Err(error(path));
            }
        }
        Ok(catalog)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn title(&self) -> &Title {
        &self.title
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// Version la plus ancienne du jeu qui convient. `None` : toutes.
    pub fn needs_game(&self) -> Option<&str> {
        self.game.as_deref()
    }

    /// Chemin, taille et empreinte de chaque fichier déclaré, dans l'ordre des chemins.
    pub fn files(&self) -> impl Iterator<Item = (&str, u64, blake3::Hash)> {
        let files = self.files.iter();
        files.map(|(path, &(bytes, hash))| (path.as_str(), bytes, hash))
    }

    /// Problème vu à l'ouverture. `None` ne dit rien des empreintes, contrôlées au chargement.
    pub fn problem(&self, entry: &Entry) -> Option<CatalogError> {
        let (_, path) = self.places.get(&entry.id)?;
        self.fault(path)
    }

    fn fault(&self, path: &str) -> Option<CatalogError> {
        let (error, file) = self.faults.get(path)?.as_ref()?;
        Some(error(file.clone()))
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn drone(&self, id: &ContentId) -> Result<DroneContent, CatalogError> {
        let path = self.find(id, DRONE)?;
        let refused = |reason: String| CatalogError::Content {
            id: id.to_string(),
            reason,
        };
        // Avant toute lecture.
        let mut inside = self.inside(path);
        let small = inside.all(|(_, full)| self.files[full].0 <= MAX_DRONE_FILE);
        if !small || !self.inside(path).map(|(name, _)| name).eq(DRONE_FILES) {
            let [a, b] = DRONE_FILES;
            let message = format!("{a} et {b} attendus, seuls, de 1 Mio au plus");
            return Err(refused(message));
        }
        let text = |name: &str| {
            let bytes = self.read(&format!("{path}/{name}"))?;
            String::from_utf8(bytes).map_err(|e| refused(format!("{name} : {e}")))
        };
        let [settings, sheet] = DRONE_FILES.map(text);
        let (settings, sheet) = (settings?, sheet?);
        let params = DroneParams::from_toml(&sheet).map_err(|e| refused(e.to_string()))?;
        let inside = &params.identity.drone_id;
        if inside != id.as_str() {
            return Err(refused(format!("la fiche décrit {inside}")));
        }
        Ok(DroneContent { params, settings })
    }

    pub fn map(&self, id: &ContentId) -> Result<Package, CatalogError> {
        let path = self.find(id, MAP)?;
        let files = self
            .inside(path)
            .map(|(name, full)| Ok((name.to_owned(), self.read(full)?)));
        let files = files.collect::<Result<Files, CatalogError>>()?;
        let refused = |reason: String| CatalogError::Content {
            id: id.to_string(),
            reason,
        };
        let package = Package::from_files(files).map_err(|e| refused(e.to_string()))?;
        let origin = &package.origin;
        let version = origin.version.as_deref().unwrap_or("non publiée");
        let folder = path.rsplit('/').next().unwrap_or(path);
        if origin.content_id != id.as_str() || folder != format!("{version}.dsmap") {
            let inside = &origin.content_id;
            return Err(refused(format!("{path} contient {inside} {version}")));
        }
        Ok(package)
    }

    /// Tracé de cette carte pour ce drone, à côté du paquet. Absent : la carte n'offre pas de course
    /// contre l'ordinateur avec ce drone.
    pub fn trace(&self, id: &ContentId, drone: &DroneParams) -> Result<Trace, CatalogError> {
        let package = self.map(id)?;
        let path = self.find(id, MAP)?;
        let drone_id = ContentId::new(&drone.identity.drone_id).map_err(|e| refused(id, e))?;
        let version = package.origin.version.as_deref().unwrap_or_default();
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let full = format!("{folder}/{}", Trace::file_name(version, &drone_id));
        match self.files.get(&full) {
            None => return Err(refused(id, format!("aucun tracé pour {drone_id}"))),
            Some((size, _)) if *size > MAX_TRACE => return Err(refused(id, "tracé trop gros")),
            Some(_) => {}
        }
        let map_hash = map_format::tagged(&package.map_hash);
        Trace::from_json(&self.read(&full)?, &map_hash, &drone.physics_hash())
            .map_err(|e| refused(id, e))
    }

    /// Vrai si le manifeste cite un tracé de cette carte pour ce drone. Ne lit aucun fichier :
    /// [`Self::trace`] contrôle le tracé au départ.
    pub fn lists_trace(&self, id: &ContentId, drone: &ContentId) -> bool {
        let Ok(path) = self.find(id, MAP) else {
            return false;
        };
        let Some(stem) = path.strip_suffix(".dsmap") else {
            return false;
        };
        let (folder, version) = stem.rsplit_once('/').unwrap_or(("", stem));
        let name = Trace::file_name(version, drone);
        self.files.contains_key(&format!("{folder}/{name}"))
    }

    pub fn weather(&self, id: &ContentId) -> Result<Scenario, CatalogError> {
        let text = self.small_file(id, WEATHER)?;
        let scenario = Scenario::from_toml(&text).map_err(|e| refused(id, e))?;
        if scenario.id != id.name() {
            return Err(refused(id, format!("le fichier décrit {}", scenario.id)));
        }
        Ok(scenario)
    }

    /// Mode de jeu.
    pub fn mode(&self, id: &ContentId) -> Result<Mode, CatalogError> {
        let text = self.small_file(id, MODE)?;
        let mode = Mode::from_toml(&text, id.extension()).map_err(|e| refused(id, e))?;
        if mode.id != *id {
            return Err(refused(id, format!("le fichier décrit {}", mode.id)));
        }
        Ok(mode)
    }

    /// Mode de genre « duel » ; un autre genre n'est pas trouvé ici.
    pub fn duel(&self, id: &ContentId) -> Result<DuelMode, CatalogError> {
        let text = self.small_file(id, MODE)?;
        let duel = match DuelMode::from_toml(&text, id.extension()) {
            Err(ModeError::OtherKind) => {
                let id = id.to_string();
                return Err(CatalogError::NotFound { id, kind: "duel" });
            }
            read => read.map_err(|e| refused(id, e))?,
        };
        if duel.id != *id {
            return Err(refused(id, format!("le fichier décrit {}", duel.id)));
        }
        Ok(duel)
    }

    /// Leçon. Ni sa carte ni son drone ne sont lus ici.
    pub fn lesson(&self, id: &ContentId) -> Result<Lesson, CatalogError> {
        let text = self.small_file(id, LESSON)?;
        let lesson = Lesson::from_toml(&text, id.extension()).map_err(|e| refused(id, e))?;
        if lesson.id != *id {
            return Err(refused(id, format!("le fichier décrit {}", lesson.id)));
        }
        Ok(lesson)
    }

    /// Gravité et air d'un autre monde. La Terre n'est pas un contenu.
    pub fn world(&self, id: &ContentId) -> Result<Planet, CatalogError> {
        let text = self.small_file(id, WORLD)?;
        let planet = Planet::from_toml(&text).map_err(|e| refused(id, e))?;
        if planet.id != id.name() {
            return Err(refused(id, format!("le fichier décrit {}", planet.id)));
        }
        Ok(planet)
    }

    /// Texte d'un contenu fait d'un seul petit fichier.
    fn small_file(&self, id: &ContentId, kind: &'static str) -> Result<String, CatalogError> {
        let path = self.find(id, kind)?;
        // Un dossier n'a pas de taille ici : il est refusé aussi.
        if self.files.get(path).is_none_or(|f| f.0 > MAX_SMALL_FILE) {
            return Err(refused(id, "un seul fichier de 64 Kio au plus attendu"));
        }
        String::from_utf8(self.read(path)?).map_err(|e| refused(id, e))
    }

    /// Lit et contrôle tout : pour les essais et la commande.
    pub fn check_all(&self) -> Result<(), CatalogError> {
        for path in self.files.keys() {
            self.read(path)?;
        }
        for e in &self.entries {
            let kind = KINDS.iter().find(|(kind, _)| *kind == e.kind);
            kind.expect("genre contrôlé à l'ouverture").1(self, &e.id)?;
        }
        Ok(())
    }

    /// Chemin d'un contenu.
    fn find(&self, id: &ContentId, kind: &'static str) -> Result<&str, CatalogError> {
        match self.places.get(id) {
            Some((k, path)) if *k == kind => self.fault(path).map_or(Ok(path), Err),
            _ => Err(CatalogError::NotFound {
                id: id.to_string(),
                kind,
            }),
        }
    }

    /// Nom dans le contenu et chemin complet, pour un fichier seul ou un dossier.
    fn inside(&self, path: &str) -> impl Iterator<Item = (&str, &str)> {
        let alone = self.files.get_key_value(path).map(|(full, _)| {
            let name = full.rsplit('/').next().unwrap_or(full);
            (name, full.as_str())
        });
        // « 0 » suit « / » : tout ce qui commence par « path/ », sans parcourir le reste.
        let start = path.len() + 1;
        let folder = self.files.range(format!("{path}/")..format!("{path}0"));
        let folder = folder.map(move |(full, _)| (&full[start..], full.as_str()));
        alone.into_iter().chain(folder)
    }

    /// Lit un fichier une seule fois : les octets rendus sont ceux contrôlés.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, CatalogError> {
        let known = self.files.get(path);
        let &(size, hash) = known.ok_or_else(|| CatalogError::Unlisted(path.into()))?;
        let bytes = read_file(&self.dir, path, size)?;
        if bytes.len() as u64 != size || blake3::hash(&bytes) != hash {
            return Err(CatalogError::Changed(path.into()));
        }
        Ok(bytes)
    }
}

fn refused(id: &ContentId, reason: impl ToString) -> CatalogError {
    CatalogError::Content {
        id: id.to_string(),
        reason: reason.to_string(),
    }
}

/// Signature posée à côté du manifeste. Au-delà de `max` octets, un de plus est rendu.
pub fn read_signature(dir: &Path, max: u64) -> Result<Option<Vec<u8>>, CatalogError> {
    match read_file(dir, SIGNATURE, max) {
        Err(CatalogError::Missing(_)) => Ok(None),
        read => read.map(Some),
    }
}

/// Lit `max` octets, et un de plus s'il y en a, dans un fichier ordinaire seulement.
fn read_file(dir: &Path, name: &str, max: u64) -> Result<Vec<u8>, CatalogError> {
    let path = dir.join(name);
    let mut options = OpenOptions::new();
    // Ni suivre un lien, ni attendre l'autre bout d'un tube.
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let file = options.read(true).custom_flags(flags).open(&path);
    let file = file.map_err(|e| match e.raw_os_error() {
        Some(libc::ENOENT) => CatalogError::Missing(name.into()),
        Some(libc::ELOOP) => CatalogError::Unlisted(name.into()),
        _ => CatalogError::Io(path.clone(), e),
    })?;
    // Sur le fichier ouvert : son nom peut désigner autre chose entre-temps.
    if !file.metadata().map_err(io(&path))?.is_file() {
        return Err(CatalogError::Unlisted(name.into()));
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(io(&path))?;
    Ok(bytes)
}

/// Texte du manifeste, borné, sans suivre de lien.
pub fn read_manifest(dir: &Path) -> Result<String, CatalogError> {
    let bytes = read_file(dir, MANIFEST, MAX_MANIFEST)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(bad("plus de 4 Mio"));
    }
    String::from_utf8(bytes).map_err(bad)
}

/// Taille de chaque fichier, manifeste et signature exclus. `None` pour un lien ou un fichier spécial.
type Found = BTreeMap<String, Option<u64>>;

/// Fichiers trouvés, puis noms que le système refuse de lire.
fn walk(dir: &Path) -> Result<(Found, Vec<String>), CatalogError> {
    let mut found = Found::new();
    let mut closed = vec![];
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    let mut seen = 0;
    while let Some((folder, prefix)) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Err(_) if !prefix.is_empty() => {
                closed.push(prefix.trim_end_matches('/').to_owned());
                continue;
            }
            entries => entries.map_err(io(&folder))?,
        };
        for entry in entries {
            let entry = entry.map_err(io(&folder))?;
            seen += 1;
            if seen > 2 * MAX_FILES {
                return Err(bad(format!(
                    "bien plus de {MAX_FILES} fichiers sur le disque"
                )));
            }
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let path = entry.path();
            // Ne suit pas les liens.
            let Ok(about) = entry.metadata() else {
                closed.push(name);
                continue;
            };
            if about.is_dir() {
                folders.push((path, name + "/"));
            } else if name != MANIFEST && !(name == SIGNATURE && about.is_file()) {
                found.insert(name, about.is_file().then_some(about.len()));
            }
        }
    }
    Ok((found, closed))
}

/// Refait les `[[file]]` du manifeste, sans toucher au texte qui les précède. Un fichier connu
/// garde son origine et sa licence ; un fichier nouveau exige `origin` et prend la licence de
/// l'extension.
pub fn seal(dir: &Path, origin: Option<&str>) -> Result<(), CatalogError> {
    #[derive(Serialize)]
    struct Tail {
        file: Vec<Listed>,
    }
    let part = dir.join(PART);
    // Reste possible d'un programme mort.
    match fs::remove_file(&part) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(&part)(e)),
        _ => {}
    }
    let text = read_manifest(dir)?;
    let old = Manifest::parse(&text)?;
    let mut known: BTreeMap<_, _> = old.file.into_iter().map(|f| (f.path.clone(), f)).collect();
    let mut file = Vec::new();
    let (found, closed) = walk(dir)?;
    if let Some(path) = closed.into_iter().next() {
        return Err(CatalogError::Unreadable(path));
    }
    for (path, size) in found {
        let Some(size) = size else {
            return Err(CatalogError::Unlisted(path));
        };
        let (origin, license) = match (known.remove(&path), origin) {
            (Some(f), _) => (f.origin, f.license),
            (None, Some(origin)) => (origin.into(), old.license.clone()),
            (None, None) => return Err(CatalogError::Unlisted(path)),
        };
        let bytes = read_file(dir, &path, size.min(MAX_FILE))?;
        file.push(Listed {
            path,
            bytes: bytes.len() as u64,
            blake3: format!("b3:{}", blake3::hash(&bytes).to_hex()),
            origin,
            license,
        });
    }
    let tail = toml::to_string(&Tail { file }).map_err(bad)?;
    let sealed = match text.find("\n[[file]]") {
        Some(end) => format!("{}{tail}", &text[..=end]),
        None => format!("{}\n\n{tail}", text.trim_end()),
    };
    let new = Manifest::parse(&sealed)?;
    if new.content.len() != old.content.len() {
        return Err(bad("les [[file]] doivent venir après tous les [[content]]"));
    }
    // Avant de remplacer : une carte abîmée ne reçoit jamais de nouvelles empreintes.
    new.check(dir)?.check_all()?;
    // Remplacé d'un coup : jamais un manifeste à moitié écrit.
    let written = File::create_new(&part)
        .and_then(|mut f| f.write_all(sealed.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&part, dir.join(MANIFEST)));
    written.map_err(|e| {
        let _ = fs::remove_file(&part);
        io(&part)(e)
    })
}
