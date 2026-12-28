//! Dossier de travail : cartes, paquets publiés, cartes générées.
use doc_store::{Note, Store, StoreError};
use drone_params::DroneParams;
use map_check::{Checked, Drone, check};
use map_core::{
    Build, Document, ENGINE, EditOp, Listed, MapError, Profile, Quality, build, check_locks,
    confirm_overrides, list_objects, named_path,
};
use map_format::{
    Level, Origin, Package, PackageError, Report, TRACE_FORMAT, Trace, TracePass, TracePoint,
    is_version, tagged,
};
use map_render::{default_views, sheet};
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Refus, avec un code stable pour les programmes.
#[derive(Debug, Default)]
pub struct Refusal {
    pub code: &'static str,
    /// Partie en cause, par exemple `elements/g03.width_m`.
    pub path: String,
    pub message: String,
    pub allowed: Option<String>,
    /// Autres problèmes trouvés en même temps.
    pub others: Vec<Refusal>,
}

impl Refusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            ..Self::default()
        }
    }

    pub fn at(self, path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            ..self
        }
    }

    /// Le premier problème, suivi des autres, nommés d'après `document`.
    fn all(document: &Document, problems: Vec<MapError>) -> Result<()> {
        let named = |mut e: MapError| {
            e.path = named_path(document, &e.path);
            Self::from(e)
        };
        let mut list = problems.into_iter().map(named);
        match list.next() {
            None => Ok(()),
            Some(first) => Err(Self {
                others: list.collect(),
                ..first
            }),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : ", self.code)?;
        if !self.path.is_empty() {
            write!(f, "{} ", self.path)?;
        }
        f.write_str(&self.message)?;
        self.others.iter().try_for_each(|e| write!(f, "\n{e}"))
    }
}

impl From<StoreError> for Refusal {
    fn from(e: StoreError) -> Self {
        let code = match e {
            StoreError::BadId(_) | StoreError::Exists(_) => "INVALID_OP",
            StoreError::NotFound(_) => "NOT_FOUND",
            StoreError::Conflict { .. } => "REV_CONFLICT",
            StoreError::Busy => "BUSY",
            StoreError::Unsafe(_) | StoreError::Published(_) => "UNSAFE_FOLDER",
            StoreError::Io(..) => "IO",
        };
        Self::new(code, e.to_string())
    }
}

impl From<MapError> for Refusal {
    fn from(e: MapError) -> Self {
        Self {
            allowed: e.allowed,
            ..Self::new(e.code.name(), e.message).at(e.path)
        }
    }
}

impl From<PackageError> for Refusal {
    fn from(e: PackageError) -> Self {
        let code = match e {
            PackageError::VersionExists(_) => "VERSION_EXISTS",
            PackageError::Io(..) => "IO",
            _ => "BAD_PACKAGE",
        };
        Self::new(code, e.to_string())
    }
}

/// Carte générée, dans le cache.
pub struct Generated {
    pub build: Build,
    pub dir: PathBuf,
}

pub type Result<T> = std::result::Result<T, Refusal>;

/// Longueur du motif d'une modification.
pub const MAX_WHY: usize = 200;

/// Lot d'opérations, appliqué ou essayé.
pub struct Edited {
    /// Révision écrite ; celle de départ pour un simple essai.
    pub rev: u32,
    pub before: Document,
    pub after: Document,
    /// Décor et ses objets, ou ce qui l'empêche ; calculé seulement s'il a des retouches.
    pub decor: Option<std::result::Result<(Vec<Listed>, Build), MapError>>,
}

/// Dernière révision, construite et sans retouche en conflit.
pub struct Ready {
    pub rev: u32,
    pub document: Document,
    pub build: Build,
}

/// Cartes générées gardées, en octets : les plus anciennes partent d'abord.
const MAX_CACHE: u64 = 20 * 1024 * 1024 * 1024;
/// Calculs lourds en même temps, tous programmes confondus.
const HEAVY: usize = 2;
/// Taille du journal des appels avant d'en ouvrir un autre ; un seul ancien est gardé.
const MAX_CALLS: u64 = 10 * 1024 * 1024;
const HEAVY_WAIT: Duration = Duration::from_secs(60);

pub struct Workspace {
    root: PathBuf,
    maps: PathBuf,
    store: Store,
}

impl Workspace {
    pub fn open(root: &Path) -> Result<Self> {
        let maps = own_folder(root.join("maps"))?;
        let store = Store::open(&maps)?;
        let root = root
            .canonicalize()
            .map_err(|e| StoreError::Io(root.into(), e))?;
        Ok(Self { root, maps, store })
    }

    /// Carte vide, ou copie de `source` sous ce nouvel identifiant.
    pub fn create(&self, id: &str, source: Option<&str>, why: &str) -> Result<u32> {
        let mut document = match source {
            Some(text) => Document::parse(text)?,
            None => empty(id),
        };
        document.id = id.into();
        self.create_from(document, why)
    }

    /// `document.id` nomme la nouvelle carte.
    pub fn create_from(&self, mut document: Document, why: &str) -> Result<u32> {
        content_id::check_part(&document.id)
            .map_err(|e| Refusal::new("INVALID_OP", e.to_string()).at("id"))?;
        accept(&mut document, why)?;
        let text = document.to_json()?;
        Ok(self.store.create(&document.id, text.as_bytes(), why)?)
    }

    pub fn history(&self, id: &str) -> Result<Vec<Note>> {
        Ok(self.store.history(id)?)
    }

    /// Refuse une base dépassée avant tout calcul. L'écriture revérifie, sous verrou.
    fn is_head(&self, id: &str, base: u32) -> Result<()> {
        match self.store.head(id)? {
            head if head == base => Ok(()),
            head => Err(StoreError::Conflict { head }.into()),
        }
    }

    /// Applique toutes les opérations, ou aucune. `dry_run` n'écrit rien.
    pub fn edit(
        &self,
        id: &str,
        base: u32,
        ops: Vec<EditOp>,
        why: &str,
        dry_run: bool,
    ) -> Result<Edited> {
        self.is_head(id, base)?;
        let (_, before) = self.get(id, Some(base))?;
        let mut after = before.clone();
        if let [EditOp::RevertTo { rev }] = ops[..] {
            after = self.get(id, Some(rev))?.1;
            Refusal::all(&before, check_locks(&before, &after, false))?;
        } else if let Err(problems) = map_core::apply(&mut after, ops) {
            Refusal::all(&after, problems)?;
        }
        // Avant d'écrire : un appel arrêté par une limite n'a alors rien écrit.
        let heavy = !after.overrides.is_empty();
        let _place = heavy.then(|| self.heavy_place()).transpose()?;
        accept(&mut after, why)?;
        let decor = || Ok((list_objects(&after)?, build(&after, Quality::Final)?));
        let decor = heavy.then(decor);
        let rev = if dry_run {
            base
        } else {
            self.commit(&after, base, why)?
        };
        Ok(Edited {
            rev,
            before,
            after,
            decor,
        })
    }

    /// Dossier des modèles 3D, créé au premier ajout.
    pub fn modules(&self) -> Result<PathBuf> {
        own_folder(self.root.join("modules"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Dossier des cartes générées.
    fn cache(&self) -> Result<PathBuf> {
        own_folder(self.maps.join(".cache"))
    }

    /// Attend l'une des places de calcul, rendue quand le fichier est fermé.
    pub fn heavy_place(&self) -> Result<File> {
        let cache = self.cache()?;
        let io = |e| StoreError::Io(cache.clone(), e);
        fs::create_dir_all(&cache).map_err(io)?;
        let limit = Instant::now() + HEAVY_WAIT;
        loop {
            for k in 0..HEAVY {
                let file = appending(&cache.join(format!(".place-{k}"))).map_err(io)?;
                match file.try_lock() {
                    Ok(()) => return Ok(file),
                    Err(TryLockError::WouldBlock) => {}
                    Err(TryLockError::Error(e)) => return Err(io(e).into()),
                }
            }
            if Instant::now() >= limit {
                return Err(Refusal::new(
                    "BUSY",
                    "deux calculs lourds sont déjà en cours",
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Note un appel d'agent. Un journal impossible à écrire ne bloque pas l'appel.
    pub fn note_call(&self, call: &serde_json::Value) {
        // Le dossier a pu être remplacé par un lien depuis l'ouverture.
        let Ok(maps) = own_folder(self.maps.clone()) else {
            return;
        };
        let path = maps.join(".appels.jsonl");
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let line = serde_json::json!({ "unix_s": now.map_or(0, |d| d.as_secs()), "call": call });
        let _ = appending(&path).and_then(|mut f| {
            f.write_all(format!("{line}\n").as_bytes())?;
            if f.metadata()?.len() > MAX_CALLS {
                fs::rename(&path, maps.join(".appels-avant.jsonl"))?;
            }
            Ok(())
        });
    }

    /// Dernière révision de chaque carte, ou ce qui empêche de la lire.
    pub fn list(&self) -> Result<Vec<(String, Result<u32>)>> {
        let ids = self.store.list()?.into_iter();
        let head = |id: String| {
            let head = self.store.head(&id).map_err(Refusal::from);
            (id, head)
        };
        Ok(ids.map(head).collect())
    }

    /// Révision demandée, ou la dernière.
    pub fn get(&self, id: &str, rev: Option<u32>) -> Result<(u32, Document)> {
        let rev = rev.map_or_else(|| self.store.head(id), Ok)?;
        let bytes = self.store.read(id, rev)?;
        let text = String::from_utf8(bytes).map_err(|e| Refusal::new("IO", e.to_string()))?;
        let document = Document::from_json(&text)?;
        same_map(&document, id)?;
        Ok((rev, document))
    }

    pub fn put(&self, id: &str, base: u32, text: &str, why: &str) -> Result<u32> {
        let mut document = Document::parse(text)?;
        same_map(&document, id)?;
        self.is_head(id, base)?;
        accept(&mut document, why)?;
        // Une base devenue illisible doit pouvoir être remplacée.
        if let Ok((_, old)) = self.get(id, Some(base)) {
            Refusal::all(&old, check_locks(&old, &document, true))?;
        }
        self.commit(&document, base, why)
    }

    /// Passe la carte au générateur installé. Le décor peut alors changer.
    pub fn engine_update(&self, id: &str, base: u32, why: &str) -> Result<u32> {
        let (_, mut document) = self.get(id, Some(base))?;
        check_why(why)?;
        document.engine = ENGINE.into();
        self.commit(&document, base, why)
    }

    fn commit(&self, document: &Document, base: u32, why: &str) -> Result<u32> {
        let text = document.to_json()?;
        Ok(self
            .store
            .commit(&document.id, base, text.as_bytes(), why)?)
    }

    /// Objets que l'on peut retoucher.
    pub fn objects(&self, id: &str, rev: Option<u32>) -> Result<Vec<Listed>> {
        Ok(list_objects(&self.get(id, rev)?.1)?)
    }

    /// Contrôle le parcours d'une révision pour ce drone.
    pub fn check(
        &self,
        id: &str,
        rev: Option<u32>,
        drone: &DroneParams,
    ) -> Result<(u32, Document, Build, Checked)> {
        let (rev, document) = self.get(id, rev)?;
        let build = build(&document, Quality::Final)?;
        let checked = judged(&document, &build, drone)?;
        Ok((rev, document, build, checked))
    }

    /// Planche PNG : plan, coupe, vue inclinée et vue du pilote. Avec la révision et le contrôle.
    pub fn render(
        &self,
        id: &str,
        rev: Option<u32>,
        drone: &DroneParams,
    ) -> Result<(u32, Build, Report, Vec<u8>)> {
        let (rev, document, build, checked) = self.check(id, rev, drone)?;
        let title = format!("{id}@{rev} {}", build.id);
        let views = default_views(&build, &checked);
        let image = sheet(&document, &build, &checked, &views, &title);
        let image = image.map_err(|e| Refusal::new("INTERNAL", e.to_string()))?;
        Ok((rev, build, checked.report, image))
    }

    /// Génère une révision.
    pub fn generate(&self, id: &str, rev: Option<u32>, quality: Quality) -> Result<Generated> {
        let (_, document) = self.get(id, rev)?;
        may_leave(id)?;
        let build = build(&document, quality)?;
        let cache = own_folder(self.maps.join(".cache"))?;
        let dir = cache.join(format!("{}.dsmap", build.id));
        let package = package(&document, &build, None, None, None)?;
        match package.write(&dir) {
            // Même identifiant, donc même contenu attendu : celui-ci est abîmé, on le refait.
            Err(PackageError::VersionExists(_)) => {
                fs::remove_dir_all(&dir).map_err(|e| PackageError::Io(dir.clone(), e))?;
                package.write(&dir)?;
            }
            written => written?,
        }
        trim(&cache, MAX_CACHE, &dir)?;
        Ok(Generated { build, dir })
    }

    /// Ce que [`Self::publish`] publierait.
    pub fn ready(&self, id: &str, base: Option<u32>) -> Result<Ready> {
        if let Some(base) = base {
            self.is_head(id, base)?;
        }
        let (rev, document) = self.get(id, None)?;
        may_leave(id)?;
        let build = build(&document, Quality::Final)?;
        all_applied(&build)?;
        Ok(Ready {
            rev,
            document,
            build,
        })
    }

    /// Paquet déjà publié sous ce numéro : `Some(None)` s'il est abîmé, le numéro reste pris.
    pub fn published(&self, id: &str, version: &str) -> Result<Option<Option<Package>>> {
        if !is_version(version) {
            let message = format!("version {version:?} : trois nombres attendus, comme 1.0.0");
            return Err(Refusal::new("INVALID_OP", message).at("version"));
        }
        self.store.head(id)?;
        let dir = own_folder(self.maps.join(id).join("published"))?;
        let dir = dir.join(format!("{version}.dsmap"));
        if fs::symlink_metadata(&dir).is_err() {
            return Ok(None);
        }
        Ok(Some(Package::read(&dir).ok()))
    }

    /// Publie la dernière révision, si `build_id` est bien sa génération finale. Avec une
    /// extension, le paquet porte son nom, au lieu de `local`. Avec un drone, le parcours est
    /// contrôlé et une erreur arrête tout ; sans, le paquet se dit « non contrôlé ».
    pub fn publish(
        &self,
        id: &str,
        build_id: &str,
        version: &str,
        extension: Option<&str>,
        drone: Option<&DroneParams>,
    ) -> Result<PathBuf> {
        if let Some(name) = extension {
            content_id::check_extension(name)
                .map_err(|e| Refusal::new("INVALID_OP", e.to_string()))?;
        }
        self.published(id, version)?;
        let ready = self.ready(id, None)?;
        let Ready {
            rev,
            document,
            build: last,
        } = ready;
        if build_id != last.id {
            if build(&document, Quality::Preview)?.id == build_id {
                let message = "ceci est un aperçu : générer la carte finale d'abord";
                return Err(Refusal::new("NOT_FINAL", message));
            }
            let message = format!("ne vient pas de la révision {rev}, la dernière : la générer");
            return Err(Refusal::new("STALE_BUILD", message));
        }
        let report = drone.map(|p| judged(&document, &last, p)).transpose()?;
        let report = report.map(|c| c.report);
        report.as_ref().map_or(Ok(()), must_pass)?;
        let dir = own_folder(self.maps.join(id).join("published"))?;
        let dir = dir.join(format!("{version}.dsmap"));
        package(&document, &last, Some(version), extension, report)?.write(&dir)?;
        Ok(dir)
    }

    /// Écrit le tracé que suivra un drone piloté par l'ordinateur, à côté du paquet `dir`. Le
    /// document doit encore donner exactement la carte de ce paquet.
    pub fn trace(
        &self,
        id: &str,
        rev: Option<u32>,
        dir: &Path,
        drone: &DroneParams,
    ) -> Result<PathBuf> {
        // `components` ôte la barre finale, qui ferait suivre le lien.
        let named: PathBuf = dir.components().collect();
        if fs::symlink_metadata(&named).is_ok_and(|m| m.is_symlink()) {
            let message =
                "le paquet est un lien : donner son vrai dossier, le tracé s'écrit à côté";
            return Err(Refusal::new("INVALID_OP", message));
        }
        let package = Package::read(dir)?;
        let Some(version) = package.origin.version.clone() else {
            let message = "paquet non publié : le tracé se range à côté d'une version publiée";
            return Err(Refusal::new("INVALID_OP", message));
        };
        let (_, _, _, Checked { report, line }) = self.check(id, rev, drone)?;
        if report.map_hash != tagged(&package.map_hash) {
            let message = format!(
                "la révision de {id} ne donne pas la carte de {} {version} : choisir la bonne avec --rev",
                package.origin.content_id
            );
            return Err(Refusal::new("STALE_BUILD", message));
        }
        must_pass(&report)?;
        if report.free_flight {
            let message = "vol libre : aucun parcours, donc aucun tracé";
            return Err(Refusal::new("INVALID_OP", message));
        }
        let drone = content_id::ContentId::new(&report.drone.id);
        let drone = drone.map_err(|e| Refusal::new("INVALID_OP", e.to_string()))?;
        let trace = Trace {
            format: TRACE_FORMAT,
            rules: report.rules,
            content_id: package.origin.content_id,
            version: version.clone(),
            map_hash: report.map_hash,
            drone_id: report.drone.id,
            params_blake3: report.drone.params_blake3,
            approach: line.approach.iter().map(traced).collect(),
            points: line.points.iter().map(traced).collect(),
            passes: line
                .passes
                .into_iter()
                .map(|p| TracePass {
                    point: p.point,
                    element: p.element,
                    counted: p.counted,
                })
                .collect(),
        };
        let text = trace.to_json();
        let text = text.map_err(|e| Refusal::new("INTERNAL", e.to_string()))?;
        // Chemin réel : `.` n'a pas de dossier parent.
        let real = fs::canonicalize(dir).map_err(|e| PackageError::Io(dir.into(), e))?;
        let path = real.with_file_name(Trace::file_name(&version, &drone));
        put_once(&path, text.as_bytes())?;
        Ok(path)
    }
}

/// Au millionième : bien plus fin que ce qu'un drone suit, et un fichier deux fois plus petit.
fn traced(p: &map_check::Point) -> TracePoint {
    let short = |n: f64| (n * 1e6).round() / 1e6 + 0.0;
    TracePoint {
        position_m: p.position_m.to_array().map(short),
        direction: p.direction.to_array().map(short),
        curvature: p.curvature.to_array().map(short),
        along_m: short(p.along_m),
        speed_mps: short(p.speed_mps),
        time_s: short(p.time_s),
    }
}

/// Écrit le fichier entier, ou rien. Réussit aussi s'il est déjà là, identique.
fn put_once(path: &Path, bytes: &[u8]) -> Result<()> {
    let io = |e| Refusal::from(PackageError::Io(path.into(), e));
    let part = path.with_extension(format!("part-{}", std::process::id()));
    let written = File::create_new(&part)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        // Un lien dur n'écrase jamais, à la différence d'un changement de nom.
        .and_then(|()| fs::hard_link(&part, path));
    let _ = fs::remove_file(&part);
    match written {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let there = fs::symlink_metadata(path).map_err(io)?;
            let same = there.is_file()
                && there.len() == bytes.len() as u64
                && fs::read(path).map_err(io)? == bytes;
            if same {
                return Ok(());
            }
            Err(PackageError::VersionExists(path.into()).into())
        }
        written => written.map_err(io),
    }
}

/// Ce que l'on exige d'un document à l'écriture, en plus de sa lecture.
fn accept(document: &mut Document, why: &str) -> Result<()> {
    check_why(why)?;
    Refusal::all(document, document.problems())?;
    if !content_id::is_line(&document.name, 64) {
        let message = "contient un caractère invisible ou qui change le sens de lecture";
        return Err(Refusal::new("INVALID_OP", message).at("name"));
    }
    let confirmed = confirm_overrides(document);
    Refusal::all(document, confirmed.err().into_iter().collect())
}

fn check_why(why: &str) -> Result<()> {
    if content_id::is_line(why, MAX_WHY) {
        return Ok(());
    }
    let message = format!("une ligne de {MAX_WHY} caractères affichables au plus");
    Err(Refusal::new("INVALID_OP", message).at("reason"))
}

fn same_map(document: &Document, id: &str) -> Result<()> {
    if document.id == id {
        return Ok(());
    }
    let message = format!("le document décrit la carte {}, pas {id}", document.id);
    Err(Refusal::new("INVALID_OP", message))
}

/// Un nom ancien, avec une majuscule, se lit encore mais ne va dans aucun nouveau paquet.
fn may_leave(id: &str) -> Result<()> {
    content_id::check_part(id).map_err(|e| {
        let message = format!("{e}. Copier la carte : get {id}, puis create NOUVEAU_NOM FICHIER");
        Refusal::new("INVALID_OP", message)
    })
}

/// Refuse un lien : les cartes sortiraient du dossier de travail.
fn own_folder(dir: PathBuf) -> Result<PathBuf> {
    match fs::symlink_metadata(&dir) {
        Ok(m) if !m.is_dir() => Err(StoreError::Unsafe(dir).into()),
        _ => Ok(dir),
    }
}

/// Ouvre pour ajouter à la fin, sans suivre un lien.
fn appending(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    options.custom_flags(libc::O_NOFOLLOW).open(path)
}

/// Retire les cartes générées les plus anciennes au-delà de `max` octets, sauf `keep`.
/// Un voisin peut faire de même : un dossier absent est normal.
fn trim(cache: &Path, max: u64, keep: &Path) -> Result<()> {
    let io = |e| StoreError::Io(cache.into(), e);
    let mut builds = vec![];
    for entry in fs::read_dir(cache).map_err(io)?.flatten() {
        let path = entry.path();
        // Ne suit pas un lien.
        let Ok(meta) = entry.metadata() else { continue };
        let writing = entry.file_name().to_string_lossy().starts_with(".part-");
        if !meta.is_dir() || path == keep || writing {
            continue;
        }
        let date = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        builds.push((date, folder_size(&path), path));
    }
    let mut total = folder_size(keep) + builds.iter().map(|b| b.1).sum::<u64>();
    builds.sort();
    for (_, size, path) in builds {
        if total <= max {
            break;
        }
        let _ = fs::remove_dir_all(&path);
        total -= size;
    }
    Ok(())
}

fn folder_size(dir: &Path) -> u64 {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    files
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum()
}

fn package(
    d: &Document,
    b: &Build,
    version: Option<&str>,
    extension: Option<&str>,
    report: Option<Report>,
) -> Result<Package> {
    let extension = extension.unwrap_or(content_id::LOCAL);
    let origin = Origin {
        content_id: format!("{extension}/{}", d.id),
        version: version.map(Into::into),
        name: d.name.clone(),
        build_id: b.id.clone(),
        quality: b.quality.name().into(),
        engine: d.engine.clone(),
        profile: match d.profile {
            Profile::Standard => "standard",
            Profile::Expert => "expert",
        }
        .into(),
        seed: d.seed,
    };
    Ok(match report {
        Some(r) => Package::validated(origin, &b.scene, &b.course, &b.objects, r)?,
        None => Package::new(origin, &b.scene, &b.course, &b.objects)?,
    })
}

/// Une retouche non appliquée : le décor n'est pas celui que l'auteur a voulu.
fn all_applied(build: &Build) -> Result<()> {
    build.conflicts.first().map_or(Ok(()), |c| {
        let e = Refusal::new("OVERRIDE_CONFLICT", format!("{} : {}", c.target, c.reason));
        Err(e.at(format!("overrides/{}", c.id)))
    })
}

pub fn must_pass(report: &Report) -> Result<()> {
    if report.passed() {
        return Ok(());
    }
    Err(Refusal::new("VALIDATION_FAILED", errors(report)))
}

pub fn judged(document: &Document, build: &Build, drone: &DroneParams) -> Result<Checked> {
    let drone = Drone::new(drone).map_err(|e| Refusal::new("INVALID_OP", e.to_string()))?;
    Ok(check(document, build, &drone))
}

/// Une erreur par ligne : objet, endroit, valeur mesurée et permise.
fn errors(report: &Report) -> String {
    let errors = report.problems.iter().filter(|p| p.level == Level::Error);
    let line = |p: &map_format::Problem| {
        let ([x, y, z], unit) = (p.position_m, &p.unit);
        let (measured, allowed) = (p.measured, p.allowed);
        let (object, message) = (&p.object, &p.message);
        format!("\n  {object} en {x} {y} {z} : {measured} {unit} pour {allowed} : {message}")
    };
    format!(
        "{}{}",
        report.verdict(),
        errors.map(line).collect::<String>()
    )
}

/// Terrain plat, sans portique.
pub fn empty(id: &str) -> Document {
    use map_core::{FlatParams, Layer, LayerContent, StartDoc, Track};
    Document {
        schema_version: 1,
        id: id.into(),
        name: id.into(),
        seed: 1,
        engine: ENGINE.into(),
        size_m: [80.0, 60.0],
        profile: Profile::Standard,
        layers: vec![Layer {
            id: "sol".into(),
            content: LayerContent::Flat(FlatParams::default()),
        }],
        course: Track {
            laps: 3,
            target_lap_s: 30.0,
            v_max_mps: 18.0,
            start: StartDoc {
                xy_m: [10.0, 10.0],
                yaw_deg: 0.0,
            },
            elements: vec![],
            passes: vec![],
            finish: 0,
        },
        overrides: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_builds_leave_first_and_the_new_one_stays() {
        let cache = std::env::temp_dir().join(format!("drone-map-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache);
        let day = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(n * 86_400);
        // Le plus récent porte le premier nom : ce n'est pas l'ordre des noms.
        for (name, date) in [
            ("a", 3),
            ("b", 1),
            ("c", 2),
            ("neuf", 0),
            (".part-1-0-x", 1),
        ] {
            let dir = cache.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("f"), [0; 100]).unwrap();
            File::open(&dir).unwrap().set_modified(day(date)).unwrap();
        }
        trim(&cache, 250, &cache.join("neuf")).unwrap();
        let mut left: Vec<_> = fs::read_dir(&cache)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, [".part-1-0-x", "a", "neuf"]);
        fs::remove_dir_all(cache).unwrap();
    }
}
