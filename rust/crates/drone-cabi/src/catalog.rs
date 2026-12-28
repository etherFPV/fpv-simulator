//! Extension ouverte, montrée à l'appelant sans copie.
use crate::package::DsPackage;
use crate::session::Failure;
use crate::types::*;
use content_id::ContentId;
use drone_runtime::catalog::{CatalogError, ContentCatalog, DroneContent};
use drone_runtime::{Lesson, Play};
use std::ffi::{CString, c_char};
use std::path::Path;
use std::ptr::null;
use std::sync::Arc;
use weather::Scenario;

/// Extension visée par un identifiant sans « / ».
const BASE: &str = "etherfpv.base";
/// Au-delà, un identifiant est refusé sans être recopié dans le message.
const MAX_ID: usize = 200;

/// Extension ouverte. Ne change plus ensuite.
pub struct DsCatalog {
    catalog: ContentCatalog,
    contents: Vec<DsContent>,
    #[expect(dead_code, reason = "garde en vie les textes de `contents`")]
    texts: Vec<CString>,
    #[expect(dead_code, reason = "garde en vie les listes de `contents`")]
    looks: Vec<Vec<*const c_char>>,
}

impl DsCatalog {
    pub fn open(dir: &Path) -> Result<Self, Failure> {
        let catalog = ContentCatalog::open(dir);
        let catalog = catalog.map_err(|e| failed(format!("{} : {e}", dir.display())))?;
        let mut texts = vec![];
        let mut text = |t: &str| {
            let text = CString::new(t).map_err(failed)?;
            let start = text.as_ptr();
            // Le texte ne bouge pas quand la liste grandit.
            texts.push(text);
            Ok(start)
        };
        let mut looks = vec![];
        let contents = catalog.entries().iter().map(|e| {
            let problem = catalog.problem(e);
            let names = e.looks.iter().map(|l| text(l));
            let names = names.collect::<Result<Vec<_>, Failure>>()?;
            let (first, look_count) = (names.as_ptr(), names.len() as u32);
            // La liste ne bouge pas quand `looks` grandit.
            looks.push(names);
            Ok(DsContent {
                id: text(e.id.as_str())?,
                kind: text(e.kind)?,
                title_fr: text(&e.title.fr)?,
                title_en: text(&e.title.en)?,
                version: text(catalog.version())?,
                state: match problem {
                    None => DS_CONTENT_AVAILABLE,
                    Some(CatalogError::Missing(_)) => DS_CONTENT_MISSING,
                    Some(_) => DS_CONTENT_REFUSED,
                },
                problem: text(&problem.map_or(String::new(), |p| p.to_string()))?,
                calibrated: u32::from(e.calibrated),
                looks: if look_count == 0 { null() } else { first },
                look_count,
                reserved: 0,
            })
        });
        let contents = contents.collect::<Result<Vec<_>, Failure>>()?;
        Ok(Self {
            catalog,
            contents,
            texts,
            looks,
        })
    }

    pub fn view(&self) -> DsCatalogView {
        DsCatalogView {
            contents: self.contents.as_ptr(),
            count: self.contents.len() as u32,
            reserved: 0,
        }
    }

    pub fn drone(&self, id: &[u8]) -> Result<DroneContent, Failure> {
        self.catalog.drone(&resolve(id)?).map_err(failed)
    }

    pub fn weather(&self, id: &[u8]) -> Result<Scenario, Failure> {
        self.catalog.weather(&resolve(id)?).map_err(failed)
    }

    /// Mode de jeu ou leçon.
    pub fn play(&self, id: &[u8]) -> Result<Play, Failure> {
        let id = resolve(id)?;
        match self.catalog.lesson(&id) {
            Ok(l) => Ok(Play::Lesson(Arc::new(l))),
            Err(CatalogError::NotFound { .. }) => {
                let mode = self.catalog.mode(&id).map_err(failed)?;
                Ok(Play::Mode(Arc::new(mode)))
            }
            Err(e) => Err(failed(e)),
        }
    }

    pub fn lesson(&self, id: &[u8]) -> Result<Lesson, Failure> {
        self.catalog.lesson(&resolve(id)?).map_err(failed)
    }

    pub fn mode(&self, id: &[u8]) -> Result<drone_runtime::Mode, Failure> {
        self.catalog.mode(&resolve(id)?).map_err(failed)
    }

    /// Empreinte du décor et du parcours. Relit toute la carte.
    pub fn map_hash(&self, id: &[u8]) -> Result<[u8; 32], Failure> {
        let package = self.catalog.map(&resolve(id)?).map_err(failed)?;
        Ok(package.map_hash)
    }

    pub fn map(&self, id: &[u8]) -> Result<DsPackage, Failure> {
        DsPackage::new(self.catalog.map(&resolve(id)?).map_err(failed)?)
    }
}

fn failed(e: impl ToString) -> Failure {
    Failure::Failed(e.to_string())
}

pub fn resolve(id: &[u8]) -> Result<ContentId, Failure> {
    if id.len() > MAX_ID {
        let start = String::from_utf8_lossy(&id[..32]);
        return Err(failed(format!("Identifiant trop long : « {start}… »")));
    }
    let id = String::from_utf8_lossy(id);
    ContentId::resolve(&id, BASE).map_err(|e| failed(format!("Identifiant « {id} » refusé : {e}")))
}
