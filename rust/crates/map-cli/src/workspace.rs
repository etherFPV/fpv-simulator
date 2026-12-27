//! Dossier de travail : cartes, paquets publiés, cartes générées.
use doc_store::{Store, StoreError};
use drone_params::DroneParams;
use map_check::{Checked, Drone, check};
use map_core::{
    Build, Code, Conflict, Document, ENGINE, Listed, MapError, Profile, Quality, build,
    confirm_overrides, list_objects,
};
use map_format::{Level, Origin, Package, PackageError, Report, is_version};
use map_render::{default_views, sheet};
use std::path::{Path, PathBuf};
use std::{fmt, fs};

/// Refus, avec un code stable pour les programmes.
#[derive(Debug)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : {}", self.code, self.message)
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
        let code = match e.code {
            Code::InvalidOp => "INVALID_OP",
            Code::EngineMismatch => "ENGINE_MISMATCH",
            Code::IdCollision => "ID_COLLISION",
            Code::TooDense => "TOO_DENSE",
            Code::LimitExceeded => "LIMIT_EXCEEDED",
        };
        Self::new(code, format!("{} {}", e.path, e.message).trim())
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
    pub id: String,
    pub dir: PathBuf,
    /// Retouches non appliquées.
    pub conflicts: Vec<Conflict>,
}

type Result<T> = std::result::Result<T, Refusal>;

pub struct Workspace {
    maps: PathBuf,
    store: Store,
}

impl Workspace {
    pub fn open(root: &Path) -> Result<Self> {
        let maps = root.join("maps");
        let store = Store::open(&maps)?;
        Ok(Self { maps, store })
    }

    /// Carte vide, ou copie de `source` sous ce nouvel identifiant.
    pub fn create(&self, id: &str, source: Option<&str>, why: &str) -> Result<u32> {
        content_id::check_part(id).map_err(|e| Refusal::new("INVALID_OP", e.to_string()))?;
        let mut document = match source {
            Some(text) => Document::from_json(text)?,
            None => empty(id),
        };
        document.id = id.into();
        confirm_overrides(&mut document)?;
        Ok(self.store.create(id, document.to_json()?.as_bytes(), why)?)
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
        let mut document = Document::from_json(text)?;
        same_map(&document, id)?;
        confirm_overrides(&mut document)?;
        self.commit(&document, base, why)
    }

    /// Passe la carte au générateur installé. Le décor peut alors changer.
    pub fn engine_update(&self, id: &str, base: u32, why: &str) -> Result<u32> {
        let (_, mut document) = self.get(id, Some(base))?;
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

    /// Planche PNG : plan, coupe, vue inclinée et vue du pilote.
    pub fn render(&self, id: &str, rev: Option<u32>, drone: &DroneParams) -> Result<Vec<u8>> {
        let (rev, document, build, checked) = self.check(id, rev, drone)?;
        let title = format!("{id}@{rev} {}", build.id);
        let views = default_views(&build, &checked);
        let image = sheet(&document, &build, &checked, &views, &title);
        image.map_err(|e| Refusal::new("INVALID_OP", e.to_string()))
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
        Ok(Generated {
            id: build.id,
            dir,
            conflicts: build.conflicts,
        })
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
        if !is_version(version) {
            let message = format!("version {version:?} : trois nombres attendus, comme 1.0.0");
            return Err(Refusal::new("INVALID_OP", message));
        }
        let (rev, document) = self.get(id, None)?;
        may_leave(id)?;
        let last = build(&document, Quality::Final)?;
        if build_id != last.id {
            if build(&document, Quality::Preview)?.id == build_id {
                let message = "ceci est un aperçu : générer la carte finale d'abord";
                return Err(Refusal::new("NOT_FINAL", message));
            }
            let message = format!("ne vient pas de la révision {rev}, la dernière : la générer");
            return Err(Refusal::new("STALE_BUILD", message));
        }
        if let Some(c) = last.conflicts.first() {
            let message = format!("retouche {} : {} : {}", c.id, c.target, c.reason);
            return Err(Refusal::new("CONFLICT", message));
        }
        let report = drone.map(|p| judged(&document, &last, p)).transpose()?;
        let report = report.map(|c| c.report);
        if let Some(r) = report.as_ref().filter(|r| !r.passed()) {
            return Err(Refusal::new("VALIDATION_FAILED", errors(r)));
        }
        let dir = own_folder(self.maps.join(id).join("published"))?;
        let dir = dir.join(format!("{version}.dsmap"));
        package(&document, &last, Some(version), extension, report)?.write(&dir)?;
        Ok(dir)
    }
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

fn judged(document: &Document, build: &Build, drone: &DroneParams) -> Result<Checked> {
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
fn empty(id: &str) -> Document {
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
