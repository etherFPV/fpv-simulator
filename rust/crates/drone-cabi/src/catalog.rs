//! Extension ouverte, montrée à l'appelant sans copie.
use crate::package::DsPackage;
use crate::session::Failure;
use crate::types::*;
use content_id::ContentId;
use drone_runtime::catalog::{ContentCatalog, DroneContent};
use std::ffi::{CString, NulError};
use std::path::Path;

/// Extension visée par un identifiant sans « / ».
const BASE: &str = "etherfpv.base";
/// Au-delà, un identifiant est refusé sans être recopié dans le message.
const MAX_ID: usize = 200;

/// Extension ouverte. Ne change plus ensuite.
pub struct DsCatalog {
    catalog: ContentCatalog,
    contents: Vec<DsContent>,
    /// Quatre par contenu, dans l'ordre de `DsContent`.
    #[expect(dead_code, reason = "garde en vie les textes de `contents`")]
    texts: Vec<CString>,
}

impl DsCatalog {
    pub fn open(dir: &Path) -> Result<Self, Failure> {
        let catalog = ContentCatalog::open(dir);
        let catalog = catalog.map_err(|e| failed(format!("{} : {e}", dir.display())))?;
        let texts = catalog.entries().iter().flat_map(|e| {
            let texts = [e.id.as_str(), e.kind, &*e.title.fr, &*e.title.en];
            texts.map(CString::new)
        });
        let texts = texts
            .collect::<Result<Vec<_>, NulError>>()
            .map_err(failed)?;
        let contents = texts.as_chunks::<4>().0.iter().map(|t| {
            let [id, kind, title_fr, title_en] = t.each_ref().map(|t| t.as_ptr());
            DsContent {
                id,
                kind,
                title_fr,
                title_en,
            }
        });
        Ok(Self {
            contents: contents.collect(),
            catalog,
            texts,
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

    pub fn map(&self, id: &[u8]) -> Result<DsPackage, Failure> {
        DsPackage::new(self.catalog.map(&resolve(id)?).map_err(failed)?)
    }
}

fn failed(e: impl ToString) -> Failure {
    Failure::Failed(e.to_string())
}

fn resolve(id: &[u8]) -> Result<ContentId, Failure> {
    if id.len() > MAX_ID {
        let start = String::from_utf8_lossy(&id[..32]);
        return Err(failed(format!("Identifiant trop long : « {start}… »")));
    }
    let id = String::from_utf8_lossy(id);
    ContentId::resolve(&id, BASE).map_err(|e| failed(format!("Identifiant « {id} » refusé : {e}")))
}
