//! Catalogue de contenus : un identifiant donne des données contrôlées, jamais d'autres à la place.
//!
//! Une extension est un dossier : `extension.toml` y liste chaque contenu et chaque fichier, avec
//! sa taille, son empreinte, son origine et sa licence. L'ouverture contrôle la liste, les noms et
//! les tailles ; l'empreinte se vérifie au chargement, sur les octets mêmes qui servent ensuite.
//! À résoudre avant le vol : rien n'est lu pendant.
use content_id::{ContentId, check_extension, check_part};
use drone_params::DroneParams;
use map_format::{Package, is_version};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "extension.toml";
const SCHEMA: u32 = 1;
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_TITLE: usize = 64;

type Check = fn(&ContentCatalog, &ContentId) -> Result<(), CatalogError>;

/// Tous les genres connus, avec leur contrôle complet.
const KINDS: [(&str, Check); 2] = [
    (DRONE, |c, id| c.drone(id).map(drop)),
    (MAP, |c, id| c.map(id).map(drop)),
];
const DRONE: &str = "drone";
const MAP: &str = "map";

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
            Self::Io(p, e) => write!(f, "{} : {e}", p.display()),
            Self::Manifest(reason) => write!(f, "extension refusée : {MANIFEST} : {reason}"),
            Self::UnknownSchema(v) => write!(f, "extension au format {v}, inconnu de ce jeu"),
            Self::Unlisted(p) => write!(f, "extension refusée : {p} n'est pas dans {MANIFEST}"),
            Self::Missing(p) => write!(f, "extension incomplète : {p} manque"),
            Self::Changed(p) => write!(f, "extension abîmée : {p} ne correspond plus à {MANIFEST}"),
            Self::NotFound { id, kind } => write!(f, "contenu manquant : {id} ({kind})"),
            Self::Content { id, reason } => write!(f, "contenu {id} refusé : {reason}"),
        }
    }
}

impl std::error::Error for CatalogError {}

fn bad(reason: impl ToString) -> CatalogError {
    CatalogError::Manifest(reason.to_string())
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
    content: Vec<Declared>,
    #[serde(default)]
    file: Vec<Listed>,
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
        filled(&self.author, "author")?;
        filled(&self.license, "license")?;

        let mut files = BTreeMap::new();
        let mut names = BTreeSet::from([MANIFEST.to_owned()]);
        for f in self.file {
            check_path(&f.path)?;
            if !names.insert(f.path.to_ascii_lowercase()) {
                return Err(bad(format!("{} : fichier listé deux fois", f.path)));
            }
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
            files,
            entries: vec![],
            paths: BTreeMap::new(),
        };
        for c in self.content {
            check_part(&c.id).map_err(bad)?;
            let id = ContentId::resolve(&c.id, &self.id).map_err(bad)?;
            let known = KINDS.iter().find(|(kind, _)| *kind == c.kind);
            let kind = known.ok_or_else(|| bad(format!("{id} : genre « {} » inconnu", c.kind)))?;
            check_title(&c.title, &c.id)?;
            check_path(&c.path)?;
            if catalog.inside(&c.path).next().is_none() {
                return Err(bad(format!("{id} : aucun fichier dans {}", c.path)));
            }
            if catalog.paths.insert(id.clone(), c.path).is_some() {
                return Err(bad(format!("{id} : identifiant répété")));
            }
            catalog.entries.push(Entry {
                id,
                kind: kind.0,
                title: c.title,
            });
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
        if text.chars().count() > MAX_TITLE || text.chars().any(char::is_control) {
            let message = format!("{of} : titre de {MAX_TITLE} caractères affichables au plus");
            return Err(bad(message));
        }
    }
    Ok(())
}

/// Chemin ASCII, relatif, sans détour.
fn check_path(path: &str) -> Result<(), CatalogError> {
    let allowed = |b: u8| (b.is_ascii_graphic() || b == b' ') && b != b'\\';
    let plain = |part: &str| !matches!(part, "" | "." | "..");
    if path.bytes().all(allowed) && path.split('/').all(plain) {
        return Ok(());
    }
    Err(bad(format!("chemin « {path} » refusé")))
}

/// Extension ouverte. Ne change plus ensuite.
#[derive(Debug)]
pub struct ContentCatalog {
    dir: PathBuf,
    /// Taille et empreinte de chaque fichier.
    files: BTreeMap<String, (u64, blake3::Hash)>,
    /// Dans l'ordre du manifeste.
    entries: Vec<Entry>,
    paths: BTreeMap<ContentId, String>,
}

impl ContentCatalog {
    /// Contrôle le manifeste, puis la présence et la taille de chaque fichier.
    pub fn open(dir: &Path) -> Result<Self, CatalogError> {
        let catalog = Manifest::parse(&read_manifest(dir)?)?.check(dir)?;
        let found = walk(dir)?;
        if let Some(path) = found.keys().find(|p| !catalog.files.contains_key(*p)) {
            return Err(CatalogError::Unlisted(path.clone()));
        }
        for (path, (bytes, _)) in &catalog.files {
            match found.get(path) {
                None => return Err(CatalogError::Missing(path.clone())),
                Some(size) if size != bytes => return Err(CatalogError::Changed(path.clone())),
                Some(_) => {}
            }
        }
        Ok(catalog)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn drone(&self, id: &ContentId) -> Result<DroneContent, CatalogError> {
        let (_, mut files) = self.load(id, DRONE)?;
        let refused = |reason: String| CatalogError::Content {
            id: id.to_string(),
            reason,
        };
        let mut text = |name: &str| {
            let bytes = files.remove(name);
            let bytes = bytes.ok_or_else(|| refused(format!("{name} manque")))?;
            String::from_utf8(bytes).map_err(|e| refused(format!("{name} : {e}")))
        };
        let (sheet, settings) = (text("physics.toml")?, text("betaflight.txt")?);
        if let Some(name) = files.keys().next() {
            return Err(refused(format!("{name} n'a rien à y faire")));
        }
        let params = DroneParams::from_toml(&sheet).map_err(|e| refused(e.to_string()))?;
        let inside = &params.identity.drone_id;
        if inside != id.as_str() {
            return Err(refused(format!("la fiche décrit {inside}")));
        }
        Ok(DroneContent { params, settings })
    }

    pub fn map(&self, id: &ContentId) -> Result<Package, CatalogError> {
        let (path, files) = self.load(id, MAP)?;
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

    /// Chemin et fichiers d'un contenu.
    fn load(&self, id: &ContentId, kind: &'static str) -> Result<(&str, Files), CatalogError> {
        let entry = self.entries.iter().find(|e| e.id == *id && e.kind == kind);
        let entry = entry.ok_or_else(|| CatalogError::NotFound {
            id: id.to_string(),
            kind,
        })?;
        let path = &self.paths[&entry.id];
        let files = self
            .inside(path)
            .map(|(name, full)| Ok((name.to_owned(), self.read(full)?)));
        Ok((path, files.collect::<Result<_, _>>()?))
    }

    /// Nom dans le contenu et chemin complet, pour un fichier seul ou un dossier.
    fn inside<'a>(&'a self, path: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.files.keys().filter_map(move |full| {
            let rest = full.strip_prefix(path)?;
            let alone = || path.rsplit('/').next().unwrap_or(path);
            let name = if rest.is_empty() {
                alone()
            } else {
                rest.strip_prefix('/')?
            };
            Some((name, full.as_str()))
        })
    }

    /// Lit un fichier une seule fois : les octets rendus sont ceux contrôlés.
    fn read(&self, path: &str) -> Result<Vec<u8>, CatalogError> {
        let (size, hash) = self.files[path];
        let bytes = read_file(&self.dir.join(path), size).map_err(|e| match e {
            CatalogError::Io(_, e) if e.kind() == ErrorKind::NotFound => {
                CatalogError::Missing(path.into())
            }
            e => e,
        })?;
        if bytes.len() as u64 != size || blake3::hash(&bytes) != hash {
            return Err(CatalogError::Changed(path.into()));
        }
        Ok(bytes)
    }
}

/// Lit `max` octets, et un de plus s'il y en a. Ne suit pas de lien.
fn read_file(path: &Path, max: u64) -> Result<Vec<u8>, CatalogError> {
    let mut options = OpenOptions::new();
    options.read(true).custom_flags(libc::O_NOFOLLOW);
    let file = options.open(path).map_err(io(path))?;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(io(path))?;
    Ok(bytes)
}

fn read_manifest(dir: &Path) -> Result<String, CatalogError> {
    let bytes = read_file(&dir.join(MANIFEST), MAX_FILE)?;
    String::from_utf8(bytes).map_err(bad)
}

/// Taille de chaque fichier, manifeste exclu. Un lien ou un fichier spécial est refusé.
fn walk(dir: &Path) -> Result<BTreeMap<String, u64>, CatalogError> {
    let mut found = BTreeMap::new();
    // Le premier par ordre alphabétique : l'ordre du disque varie.
    let mut refused: Option<String> = None;
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(io(&folder))? {
            let entry = entry.map_err(io(&folder))?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let path = entry.path();
            // Ne suit pas les liens.
            let about = entry.metadata().map_err(io(&path))?;
            if about.is_dir() {
                folders.push((path, name + "/"));
            } else if !about.is_file() {
                refused = Some(refused.map_or(name.clone(), |r| r.min(name)));
            } else if name != MANIFEST {
                found.insert(name, about.len());
            }
        }
    }
    refused.map_or(Ok(found), |name| Err(CatalogError::Unlisted(name)))
}

/// Refait les `[[file]]` du manifeste, sans toucher au texte qui les précède. Un fichier connu
/// garde son origine et sa licence ; un fichier nouveau exige `origin` et prend la licence de
/// l'extension.
pub fn seal(dir: &Path, origin: Option<&str>) -> Result<(), CatalogError> {
    #[derive(Serialize)]
    struct Tail {
        file: Vec<Listed>,
    }
    let text = read_manifest(dir)?;
    let old = Manifest::parse(&text)?;
    let mut known: BTreeMap<_, _> = old.file.into_iter().map(|f| (f.path.clone(), f)).collect();
    let mut file = Vec::new();
    for (path, size) in walk(dir)? {
        let (origin, license) = match (known.remove(&path), origin) {
            (Some(f), _) => (f.origin, f.license),
            (None, Some(origin)) => (origin.into(), old.license.clone()),
            (None, None) => return Err(CatalogError::Unlisted(path)),
        };
        let bytes = read_file(&dir.join(&path), size.min(MAX_FILE))?;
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
    new.check(dir)?;
    let path = dir.join(MANIFEST);
    fs::write(&path, sealed).map_err(io(&path))
}
