//! Extension ouverte, montrée à l'appelant sans copie.
use crate::package::DsPackage;
use crate::session::Failure;
use crate::types::*;
use content_id::ContentId;
use drone_core::Environment;
use drone_runtime::catalog::{CatalogError, ContentCatalog, DroneContent};
use drone_runtime::environment;
use std::ffi::{CString, c_char};
use std::path::Path;
use std::ptr::null;
use weather::{Planet, Scenario};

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

/// Un monde et ce qu'il impose.
pub struct World {
    pub planet: Planet,
    pub drone_id: ContentId,
    /// Réglages : ceux du drone, puis ceux du monde.
    pub drone: DroneContent,
    pub env: Environment,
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

    pub fn mode(&self, id: &[u8]) -> Result<drone_runtime::Mode, Failure> {
        self.catalog.mode(&resolve(id)?).map_err(failed)
    }

    pub fn world(&self, id: &[u8]) -> Result<World, Failure> {
        let id = resolve(id)?;
        let planet = self.catalog.world(&id).map_err(failed)?;
        let drone_id = ContentId::resolve(&planet.drone, id.extension()).map_err(failed)?;
        let mut drone = self.catalog.drone(&drone_id).map_err(failed)?;
        let env = environment(Some(&planet), &drone.params).map_err(failed)?;
        if let Some(preset) = &planet.preset {
            // Après les réglages du drone : la dernière ligne l'emporte.
            drone.settings += "\n";
            drone.settings += &preset.lines();
        }
        Ok(World {
            planet,
            drone_id,
            drone,
            env,
        })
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
