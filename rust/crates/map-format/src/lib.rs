//! Paquet de carte : un dossier `.dsmap` dont chaque fichier est vérifié par son empreinte.
//!
//! | Fichier | Contenu |
//! |---|---|
//! | `manifest.json` | origine, versions, empreintes |
//! | `decor.dscol`, `course.json` | carte lue par le noyau de vol |
//! | `objects.json` | clé textuelle de chaque objet du décor |
//! | `validation.json` | rapport de contrôle du parcours |
//! | `ATTRIBUTIONS.json` | sources et licences |

mod disk;
mod error;
mod report;
mod trace;

pub use error::PackageError;
pub use report::{Check, CheckedDrone, Level, Problem, Report};
pub use trace::{MAX_TRACE, TRACE_FORMAT, Trace, TracePass, TracePoint, TraceRefused};

use content_id::ContentId;
use drone_course::Course;
use dscol::Scene;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const DSCOL: &str = "decor.dscol";
const COURSE: &str = "course.json";
const OBJECTS: &str = "objects.json";
const VALIDATION: &str = "validation.json";
const ATTRIBUTIONS: &str = "ATTRIBUTIONS.json";
/// Bien plus que les 1 000 m d'une carte. Au-delà, l'affichage perd sa précision.
const MAX_DISTANCE_M: f64 = 10_000.0;
/// Matière d'une lampe, et nombre au plus par carte : ceux du générateur.
const LAMP: u32 = 14;
const MAX_LAMPS: usize = 64;
const FILES: [&str; 5] = [ATTRIBUTIONS, COURSE, DSCOL, OBJECTS, VALIDATION];

/// D'où vient la carte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    /// `<extension>/<nom>`, ou `local/<nom>`.
    pub content_id: String,
    /// Absente d'une carte générée mais pas publiée.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub name: String,
    pub build_id: String,
    pub quality: String,
    pub engine: String,
    pub profile: String,
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    origin: Origin,
    /// Empreinte attendue par le noyau de vol, sur `decor.dscol` et `course.json`.
    map_hash: String,
    files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Le contrôle de jouabilité n'a pas eu lieu.
    NotValidated,
    /// Le parcours a passé tout le contrôle, pour le drone du rapport.
    Validated,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Validation {
    status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    report: Option<Report>,
}

/// Paquet complet et cohérent : les deux façons d'en obtenir un le vérifient.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub origin: Origin,
    pub scene: Scene,
    pub course: Course,
    /// Clé de chaque objet, par identifiant entier.
    pub objects: BTreeMap<u64, String>,
    pub status: Status,
    /// Présent si le parcours est contrôlé.
    pub report: Option<Report>,
    pub map_hash: [u8; 32],
    files: BTreeMap<String, Vec<u8>>,
}

impl Package {
    /// Paquet au parcours non contrôlé.
    pub fn new(
        origin: Origin,
        scene: &Scene,
        course: &Course,
        objects: &BTreeMap<u64, String>,
    ) -> Result<Self, PackageError> {
        Self::assemble(origin, scene, course, objects, None)
    }

    /// Paquet au parcours contrôlé. Un rapport qui contient une erreur est refusé.
    pub fn validated(
        origin: Origin,
        scene: &Scene,
        course: &Course,
        objects: &BTreeMap<u64, String>,
        report: Report,
    ) -> Result<Self, PackageError> {
        Self::assemble(origin, scene, course, objects, Some(report))
    }

    fn assemble(
        origin: Origin,
        scene: &Scene,
        course: &Course,
        objects: &BTreeMap<u64, String>,
        report: Option<Report>,
    ) -> Result<Self, PackageError> {
        // À l'écriture seulement : un paquet publié avant cette règle reste lisible.
        ContentId::new(&origin.content_id).map_err(|e| PackageError::bad(MANIFEST, e))?;
        let hex: BTreeMap<_, _> = objects
            .iter()
            .map(|(id, key)| (format!("{id:016x}"), key))
            .collect();
        let course = course.to_json().map_err(|e| PackageError::bad(COURSE, e))?;
        let validation = Validation {
            status: match report {
                Some(_) => Status::Validated,
                None => Status::NotValidated,
            },
            report,
        };
        let mut files = BTreeMap::from([
            (DSCOL.to_owned(), scene.to_bytes()),
            (COURSE.to_owned(), course.into_bytes()),
            (OBJECTS.to_owned(), json(&hex)?),
            (VALIDATION.to_owned(), json(&validation)?),
            // La première version ne contient aucun fichier tiers.
            (ATTRIBUTIONS.to_owned(), json(&[(); 0])?),
        ]);
        let manifest = Manifest {
            format: FORMAT,
            origin,
            map_hash: tagged(&drone_course::map_hash(&files[DSCOL], &files[COURSE])),
            files: hashes(&files),
        };
        files.insert(MANIFEST.into(), json(&manifest)?);
        Self::from_files(files)
    }

    /// Contrôle tout : liste des fichiers, empreintes, contenus et liens entre eux.
    pub fn from_files(files: BTreeMap<String, Vec<u8>>) -> Result<Self, PackageError> {
        #[derive(Deserialize)]
        struct Probe {
            format: u32,
        }
        let expected: BTreeSet<_> = FILES.into_iter().chain([MANIFEST]).collect();
        let present: BTreeSet<_> = files.keys().map(String::as_str).collect();
        if let Some(name) = expected.difference(&present).next() {
            return Err(PackageError::Missing((*name).into()));
        }
        if let Some(name) = present.difference(&expected).next() {
            return Err(PackageError::Unexpected((*name).into()));
        }
        // La version d'abord : un format futur aura d'autres champs.
        let probe: Probe = parse(&files, MANIFEST)?;
        if probe.format != FORMAT {
            return Err(PackageError::UnknownFormat(probe.format));
        }
        let manifest: Manifest = parse(&files, MANIFEST)?;
        plausible(&manifest.origin)?;
        let mut actual = hashes(&files);
        actual.remove(MANIFEST);
        if let Some((name, _)) = actual
            .iter()
            .find(|(n, h)| manifest.files.get(*n) != Some(h))
        {
            return Err(PackageError::Changed(name.clone()));
        }
        if manifest.files.len() != actual.len() {
            return Err(PackageError::bad(MANIFEST, "liste de fichiers inattendue"));
        }
        let map_hash = drone_course::map_hash(&files[DSCOL], &files[COURSE]);
        if manifest.map_hash != tagged(&map_hash) {
            return Err(PackageError::bad(MANIFEST, "empreinte de carte fausse"));
        }

        let scene = Scene::from_bytes(&files[DSCOL]).map_err(|e| PackageError::bad(DSCOL, e))?;
        near(&scene)?;
        let text = str::from_utf8(&files[COURSE]).map_err(|e| PackageError::bad(COURSE, e))?;
        let course = Course::from_json(text).map_err(|e| PackageError::bad(COURSE, e))?;
        let hex: BTreeMap<String, String> = parse(&files, OBJECTS)?;
        let named = hex.into_iter().map(|(id, key)| {
            let id = u64::from_str_radix(&id, 16).map_err(|e| PackageError::bad(OBJECTS, e))?;
            Ok((id, key))
        });
        let objects = named.collect::<Result<BTreeMap<_, _>, PackageError>>()?;
        let ids = scene.instances.iter().map(|i| i.object_id);
        let placed: BTreeSet<_> = ids
            .chain(scene.capsules.iter().map(|c| c.object_id))
            .collect();
        if !placed.iter().eq(objects.keys()) {
            return Err(PackageError::bad(OBJECTS, "ne correspond pas au décor"));
        }
        few_lamps(&scene, &objects)?;
        let validation: Validation = parse(&files, VALIDATION)?;
        let honest = match (&validation.status, &validation.report) {
            (Status::NotValidated, None) => true,
            (Status::Validated, Some(r)) => {
                r.passed()
                    && r.profile == manifest.origin.profile
                    && r.map_hash == manifest.map_hash
                    && r.free_flight == course.is_free_flight()
            }
            _ => false,
        };
        if !honest {
            let reason = "le rapport ne correspond pas au verdict";
            return Err(PackageError::bad(VALIDATION, reason));
        }
        Ok(Self {
            origin: manifest.origin,
            scene,
            course,
            objects,
            status: validation.status,
            report: validation.report,
            map_hash,
            files,
        })
    }

    pub fn dscol(&self) -> &[u8] {
        &self.files[DSCOL]
    }

    pub fn course_json(&self) -> &[u8] {
        &self.files[COURSE]
    }
}

/// Le jeu crée une lumière par lampe : une carte livrée ne doit pas en apporter des milliers.
/// Les plafonniers d'une maison sont à part, comme dans le générateur.
fn few_lamps(scene: &Scene, objects: &BTreeMap<u64, String>) -> Result<(), PackageError> {
    let lamp = |rank: &u32| {
        let found = scene.materials.get(*rank as usize);
        found.is_some_and(|m| m.id == LAMP)
    };
    let shining: Vec<_> = scene
        .meshes
        .iter()
        .map(|m| m.triangle_materials.iter().any(lamp))
        .collect();
    let ceiling = |key: &String| {
        let last = key.rsplit('/').next().unwrap_or_default();
        last.starts_with("plafonnier")
    };
    let added = scene
        .instances
        .iter()
        .filter(|i| shining[i.mesh as usize] && !objects.get(&i.object_id).is_some_and(ceiling));
    let count = added.count();
    if count > MAX_LAMPS {
        let reason = format!("compte {count} lampes, {MAX_LAMPS} au plus");
        return Err(PackageError::bad(DSCOL, reason));
    }
    Ok(())
}

/// Numéro de version publiée : trois nombres, comme `1.0.0`.
pub fn is_version(text: &str) -> bool {
    let number = |p: &str| p == "0" || (p.parse::<u16>().is_ok() && !p.starts_with(['0', '+']));
    text.split('.').count() == 3 && text.split('.').all(number)
}

/// Aucune empreinte ne protège l'origine : au moins, ses valeurs doivent exister.
fn plausible(o: &Origin) -> Result<(), PackageError> {
    let published = o.version.is_some();
    for (ok, reason) in [
        (
            o.version.as_deref().is_none_or(is_version),
            "version mal écrite",
        ),
        (
            ["standard", "expert"].contains(&o.profile.as_str()),
            "profil inconnu",
        ),
        (
            o.quality == "final" || o.quality == "preview" && !published,
            "qualité inconnue, ou aperçu publié",
        ),
    ] {
        if !ok {
            return Err(PackageError::bad(MANIFEST, reason));
        }
    }
    Ok(())
}

/// Refuse un décor qui dépasse [`MAX_DISTANCE_M`], quelle que soit l'orientation des objets.
fn near(scene: &Scene) -> Result<(), PackageError> {
    let norm = |p: [f64; 3]| p.iter().map(|x| x * x).sum::<f64>().sqrt();
    let reach = |m: &dscol::Mesh| {
        let points = m.vertices.iter().map(|v| norm(v.map(f64::from)));
        points.fold(0.0, f64::max)
    };
    let reaches: Vec<_> = scene.meshes.iter().map(reach).collect();
    let instances = scene
        .instances
        .iter()
        .map(|i| norm(i.position) + i.scale * reaches[i.mesh as usize]);
    let ends = |c: &dscol::Capsule| norm(c.ends[0]).max(norm(c.ends[1])) + c.radius;
    let farthest = instances
        .chain(scene.capsules.iter().map(ends))
        .fold(0.0, f64::max);
    if farthest <= MAX_DISTANCE_M {
        return Ok(());
    }
    let reason = format!("un objet dépasse {MAX_DISTANCE_M} m de l'origine");
    Err(PackageError::bad(DSCOL, reason))
}

/// Écriture d'une empreinte, dans un paquet ou un rapport.
pub fn tagged(hash: &[u8; 32]) -> String {
    format!("b3:{}", blake3::Hash::from_bytes(*hash).to_hex())
}

fn hashes(files: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, String> {
    let hash = |bytes: &Vec<u8>| tagged(blake3::hash(bytes).as_bytes());
    files.iter().map(|(n, b)| (n.clone(), hash(b))).collect()
}

fn json(value: &impl Serialize) -> Result<Vec<u8>, PackageError> {
    let text = serde_json::to_vec_pretty(value);
    let mut text = text.map_err(|e| PackageError::bad(MANIFEST, e))?;
    text.push(b'\n');
    Ok(text)
}

fn parse<T: for<'a> Deserialize<'a>>(
    files: &BTreeMap<String, Vec<u8>>,
    name: &str,
) -> Result<T, PackageError> {
    serde_json::from_slice(&files[name]).map_err(|e| PackageError::bad(name, e))
}
