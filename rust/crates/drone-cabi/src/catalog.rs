//! Base et extensions ouvertes, montrées à l'appelant sans copie.
use crate::package::DsPackage;
use crate::session::Failure;
use crate::types::*;
use content_id::{ContentId, LOCAL};
use drone_core::Environment;
use drone_install::{InstallError, Installed, Keys, Library, Offer, Status, newer, offers};
use drone_params::DroneParams;
use drone_rules::DuelMode;
use drone_runtime::catalog::{CatalogError, ContentCatalog, DroneContent, Entry};
use drone_runtime::{Lesson, Play, SMALL_M, body, environment};
use hangar_core::workspace::{Check, Workspace};
use map_format::Package;
use std::ffi::{CString, c_char};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null;
use std::sync::Arc;
use weather::{Planet, Scenario};

/// Extension visée par un identifiant sans « / ».
const BASE: &str = "etherfpv.base";
/// Au-delà, un identifiant est refusé sans être recopié dans le message.
const MAX_ID: usize = 200;

/// Textes et listes montrés à l'appelant. Aucun ne bouge quand les listes d'ici grandissent.
#[derive(Default)]
pub struct Shown {
    texts: Vec<CString>,
    looks: Vec<Vec<*const c_char>>,
    contents: Vec<Vec<DsContent>>,
}

impl Shown {
    pub fn text(&mut self, t: &str) -> Result<*const c_char, Failure> {
        self.bytes(t.as_bytes())
    }

    pub fn bytes(&mut self, t: &[u8]) -> Result<*const c_char, Failure> {
        let text = CString::new(t).map_err(failed)?;
        let start = text.as_ptr();
        self.texts.push(text);
        Ok(start)
    }

    fn content(
        &mut self,
        e: &Entry,
        version: &str,
        status: Status,
        problem: Option<CatalogError>,
    ) -> Result<DsContent, Failure> {
        let names = e.looks.iter().map(|l| self.text(l));
        let names = names.collect::<Result<Vec<_>, Failure>>()?;
        let (looks, look_count) = (first(&names), names.len() as u32);
        self.looks.push(names);
        Ok(DsContent {
            id: self.text(e.id.as_str())?,
            kind: self.text(e.kind)?,
            title_fr: self.text(&e.title.fr)?,
            title_en: self.text(&e.title.en)?,
            version: self.text(version)?,
            state: problem.as_ref().map_or(DS_CONTENT_AVAILABLE, state),
            problem: self.text(&problem.map_or(String::new(), |p| p.to_string()))?,
            calibrated: u32::from(e.calibrated),
            looks,
            look_count,
            drone: self.text(e.drone.as_ref().map_or("", |d| d.as_str()))?,
            community: u32::from(status == Status::Community),
            check: DS_CHECK_NEVER,
            reserved: 0,
        })
    }

    /// Drone de l'atelier. Jamais gardé ou changé depuis : dans la liste, mais refusé.
    fn local(&mut self, w: &Workspace, id: &str, name: &str) -> Result<DsContent, Failure> {
        let (state, check, problem) = match w.playable(id) {
            Ok(p) => (DS_CONTENT_AVAILABLE, check_code(p.check), String::new()),
            Err(e) => (DS_CONTENT_REFUSED, DS_CHECK_NEVER, e.to_string()),
        };
        let title = self.text(name)?;
        Ok(DsContent {
            id: self.text(&format!("{LOCAL}/{id}"))?,
            kind: self.text("drone")?,
            title_fr: title,
            title_en: title,
            version: self.text("")?,
            problem: self.text(&problem)?,
            state,
            calibrated: 0,
            looks: null(),
            look_count: 0,
            drone: self.text("")?,
            community: 0,
            check,
            reserved: 0,
        })
    }

    fn contents(&mut self, c: &ContentCatalog, status: Status) -> Result<Vec<DsContent>, Failure> {
        let entries = c.entries().iter();
        let contents = entries.map(|e| self.content(e, c.version(), status, c.problem(e)));
        contents.collect()
    }

    /// Extension sans rien d'autre que la raison de son refus.
    fn refused(
        &mut self,
        id: &str,
        version: &str,
        e: &InstallError,
    ) -> Result<DsExtension, Failure> {
        let empty = self.text("")?;
        Ok(DsExtension {
            id: self.text(id)?,
            title_fr: empty,
            title_en: empty,
            author: empty,
            version: self.text(version)?,
            backup: empty,
            newer: empty,
            problem: self.text(&e.to_string())?,
            archive: empty,
            bytes: 0,
            contents: null(),
            content_count: 0,
            state: match e {
                InstallError::Content(e) => state(e),
                InstallError::Io(..) => DS_CONTENT_DAMAGED,
                _ => DS_CONTENT_REFUSED,
            },
            status: DS_EXTENSION_UNKNOWN,
            reserved: 0,
            shown: [0; 32],
        })
    }

    fn installed(&mut self, i: &Installed) -> Result<DsExtension, Failure> {
        let (catalog, status) = match &i.state {
            Ok((catalog, status)) => (catalog, *status),
            Err(e) => {
                let backup = self.text(i.backup.as_deref().unwrap_or_default())?;
                let refused = self.refused(&i.id, &i.version, e)?;
                return Ok(DsExtension { backup, ..refused });
            }
        };
        let contents = self.contents(catalog, status)?;
        // La première panne vaut pour toute l'extension : c'est elle qu'on réinstalle.
        let faulty = contents.iter().find(|c| c.state != DS_CONTENT_AVAILABLE);
        let (state, problem) = match faulty {
            Some(c) => (c.state, c.problem),
            None => (DS_CONTENT_AVAILABLE, self.text("")?),
        };
        let shown = DsExtension {
            id: self.text(&i.id)?,
            title_fr: self.text(&catalog.title().fr)?,
            title_en: self.text(&catalog.title().en)?,
            author: self.text(catalog.author())?,
            version: self.text(&i.version)?,
            backup: self.text(i.backup.as_deref().unwrap_or_default())?,
            problem,
            newer: self.text("")?,
            archive: self.text("")?,
            bytes: catalog.files().map(|(_, bytes, _)| bytes).sum(),
            contents: first(&contents),
            content_count: contents.len() as u32,
            state,
            status: shown_status(status),
            reserved: 0,
            shown: [0; 32],
        };
        self.contents.push(contents);
        Ok(shown)
    }

    fn offer(
        &mut self,
        root: &Path,
        path: &Path,
        offer: &Result<Offer, InstallError>,
    ) -> Result<DsExtension, Failure> {
        let archive = self.bytes(path.as_os_str().as_bytes())?;
        let o = match offer {
            Ok(o) => o,
            Err(e) => {
                let refused = self.refused("", "", e)?;
                return Ok(DsExtension { archive, ..refused });
            }
        };
        let contents = o.contents.iter();
        let contents = contents.map(|e| self.content(e, &o.version, o.status, None));
        let contents = contents.collect::<Result<Vec<_>, Failure>>()?;
        let empty = self.text("")?;
        let shown = DsExtension {
            id: self.text(&o.id)?,
            title_fr: self.text(&o.title.fr)?,
            title_en: self.text(&o.title.en)?,
            author: self.text(&o.author)?,
            version: self.text(&o.version)?,
            backup: empty,
            problem: empty,
            newer: self.text(&newer(root, &o.id, &o.version).unwrap_or_default())?,
            archive,
            bytes: o.bytes,
            contents: first(&contents),
            content_count: contents.len() as u32,
            state: DS_CONTENT_AVAILABLE,
            status: shown_status(o.status),
            reserved: 0,
            shown: *o.manifest.as_bytes(),
        };
        self.contents.push(contents);
        Ok(shown)
    }
}

/// Nul plutôt qu'une adresse qui ne désigne rien.
fn first<T>(list: &[T]) -> *const T {
    if list.is_empty() {
        null()
    } else {
        list.as_ptr()
    }
}

fn state(e: &CatalogError) -> u32 {
    match e {
        CatalogError::Missing(_) => DS_CONTENT_MISSING,
        CatalogError::Changed(_) | CatalogError::Unlisted(_) | CatalogError::Unreadable(_) => {
            DS_CONTENT_DAMAGED
        }
        CatalogError::Io(..) => DS_CONTENT_DAMAGED,
        _ => DS_CONTENT_REFUSED,
    }
}

pub fn check_code(check: Check) -> u32 {
    match check {
        Check::Never => DS_CHECK_NEVER,
        Check::Flown => DS_CHECK_FLOWN,
        Check::Failed(_) => DS_CHECK_FAILED,
    }
}

/// Drones de l'atelier, sans rien créer. Un atelier illisible n'empêche pas de jouer.
fn workshop(player: &Path) -> Option<Workspace> {
    let there = player.join("drones").is_dir();
    there.then(|| Workspace::open(player).ok()).flatten()
}

fn shown_status(status: Status) -> u32 {
    match status {
        Status::Official => DS_EXTENSION_OFFICIAL,
        Status::Community => DS_EXTENSION_COMMUNITY,
    }
}

fn extensions_view(list: &[DsExtension]) -> DsExtensionsView {
    DsExtensionsView {
        extensions: first(list),
        count: list.len() as u32,
        reserved: 0,
    }
}

/// Archives trouvées dans un dossier. Ne change plus ensuite.
pub struct DsOffers {
    offers: Vec<DsExtension>,
    #[expect(dead_code, reason = "garde en vie ce que montre `offers`")]
    shown: Shown,
}

impl DsOffers {
    pub fn open(folder: &Path, root: &Path) -> Result<Self, Failure> {
        let found = offers(folder, &keys()?).map_err(failed)?;
        let mut shown = Shown::default();
        let offers = found
            .iter()
            .map(|(path, offer)| shown.offer(root, path, offer));
        let offers = offers.collect::<Result<_, _>>()?;
        Ok(Self { offers, shown })
    }

    pub fn view(&self) -> DsExtensionsView {
        extensions_view(&self.offers)
    }
}

/// Clés du jeu, fixées à la compilation.
pub fn keys() -> Result<Keys, Failure> {
    Keys::built_in().map_err(failed)
}

/// Base et extensions ouvertes. Ne change plus ensuite.
pub struct DsCatalog {
    library: Library,
    /// Drones de l'atelier.
    local: Option<Workspace>,
    contents: Vec<DsContent>,
    extensions: Vec<DsExtension>,
    #[expect(dead_code, reason = "garde en vie ce que montrent les deux listes")]
    shown: Shown,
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
    /// `root` : dossier des extensions du joueur ; sans lui, la base seule. `player` : dossier de
    /// l'atelier ; sans lui, aucun drone « local/ ».
    pub fn open(base: &Path, root: Option<&Path>, player: Option<&Path>) -> Result<Self, Failure> {
        let library = match root {
            Some(root) => Library::open(base, root, &keys()?),
            None => Library::base_only(base),
        };
        let library = library.map_err(|e| failed(format!("{} : {e}", base.display())))?;
        let mut shown = Shown::default();
        let mut contents = shown.contents(library.base(), Status::Official)?;
        for i in library.installed() {
            if let Ok((catalog, status)) = &i.state {
                contents.extend(shown.contents(catalog, *status)?);
            }
        }
        let local = player.and_then(workshop);
        if let Some(w) = &local {
            for d in w.list().unwrap_or_default() {
                contents.push(shown.local(w, &d.id, d.name.as_deref().unwrap_or(&d.id))?);
            }
        }
        let extensions = library.installed().iter().map(|i| shown.installed(i));
        let extensions = extensions.collect::<Result<_, _>>()?;
        Ok(Self {
            library,
            local,
            contents,
            extensions,
            shown,
        })
    }

    pub fn extensions(&self) -> DsExtensionsView {
        extensions_view(&self.extensions)
    }

    /// L'extension visée et l'identifiant complet.
    fn find(&self, id: &[u8]) -> Result<(&ContentCatalog, ContentId), Failure> {
        let id = resolve(id)?;
        let catalog = self.library.of(&id);
        Ok((catalog.map_err(|e| failed(format!("{id} : {e}")))?, id))
    }

    pub fn view(&self) -> DsCatalogView {
        DsCatalogView {
            contents: self.contents.as_ptr(),
            count: self.contents.len() as u32,
            reserved: 0,
        }
    }

    pub fn drone(&self, id: &[u8]) -> Result<DroneContent, Failure> {
        let id = resolve(id)?;
        if id.extension() == LOCAL {
            return self.local(&id);
        }
        let catalog = self.library.of(&id);
        let catalog = catalog.map_err(|e| failed(format!("{id} : {e}")))?;
        catalog.drone(&id).map_err(failed)
    }

    /// Relu à chaque fois : jamais un ancien montage à la place du dernier gardé.
    fn local(&self, id: &ContentId) -> Result<DroneContent, Failure> {
        let refused = |e: String| failed(format!("Drone {id} refusé : {e}"));
        let w = self.local.as_ref();
        let w = w.ok_or_else(|| refused("absent de l'atelier".into()))?;
        let p = w.playable(id.name()).map_err(|e| refused(e.to_string()))?;
        let params = DroneParams::from_toml(&p.physics).map_err(|e| refused(e.to_string()))?;
        Ok(DroneContent {
            params,
            settings: p.settings,
        })
    }

    pub fn weather(&self, id: &[u8]) -> Result<Scenario, Failure> {
        let (catalog, id) = self.find(id)?;
        catalog.weather(&id).map_err(failed)
    }

    /// Mode de jeu ou leçon.
    pub fn play(&self, id: &[u8]) -> Result<Play, Failure> {
        let (catalog, id) = self.find(id)?;
        match catalog.lesson(&id) {
            Ok(l) => Ok(Play::Lesson(Arc::new(l))),
            Err(CatalogError::NotFound { .. }) => {
                let mode = catalog.mode(&id).map_err(failed)?;
                Ok(Play::Mode(Arc::new(mode)))
            }
            Err(e) => Err(failed(e)),
        }
    }

    /// `None` : ce mode n'est pas un duel.
    pub fn duel(&self, id: &[u8]) -> Result<Option<DuelMode>, Failure> {
        let (catalog, id) = self.find(id)?;
        match catalog.duel(&id) {
            Err(CatalogError::NotFound { .. }) => Ok(None),
            found => found.map(Some).map_err(failed),
        }
    }

    pub fn lesson(&self, id: &[u8]) -> Result<Lesson, Failure> {
        let (catalog, id) = self.find(id)?;
        catalog.lesson(&id).map_err(failed)
    }

    pub fn mode(&self, id: &[u8]) -> Result<drone_runtime::Mode, Failure> {
        let (catalog, id) = self.find(id)?;
        catalog.mode(&id).map_err(failed)
    }

    pub fn world(&self, id: &[u8]) -> Result<World, Failure> {
        let (catalog, id) = self.find(id)?;
        let planet = catalog.world(&id).map_err(failed)?;
        let drone_id = ContentId::resolve(&planet.drone, id.extension()).map_err(failed)?;
        let mut drone = self.drone(drone_id.as_str().as_bytes())?;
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
        Ok(self.package(id)?.map_hash)
    }

    /// Relit toute la carte.
    pub fn package(&self, id: &[u8]) -> Result<Package, Failure> {
        let (catalog, id) = self.find(id)?;
        catalog.map(&id).map_err(failed)
    }

    /// Plus grand rayon permis en course, sur une carte faite pour un drone : le sien, ou celui
    /// d'un petit drone. `None` : aucune limite, ou ce drone n'est pas installé.
    pub fn race_limit_m(&self, map: &ContentId) -> Option<f64> {
        let catalog = self.library.of(map).ok()?;
        let entry = catalog.entries().iter().find(|e| e.id == *map)?;
        let drone = self.drone(entry.drone.as_ref()?.as_str().as_bytes()).ok()?;
        Some(body(&drone.params).radius_m.max(SMALL_M))
    }

    /// La même limite, pour un décor déjà chargé. Relit les cartes faites pour un drone.
    pub fn race_limit_of(&self, hash: &[u8; 32]) -> Option<f64> {
        let catalogs = self.library.installed().iter();
        let catalogs = catalogs.filter_map(|i| i.state.as_ref().ok().map(|(c, _)| c));
        std::iter::once(self.library.base())
            .chain(catalogs)
            .flat_map(|c| c.entries().iter().map(move |e| (c, e)))
            .filter(|(_, e)| e.drone.is_some())
            .find(|(c, e)| c.map(&e.id).is_ok_and(|p| p.map_hash == *hash))
            .and_then(|(_, e)| self.race_limit_m(&e.id))
    }

    /// L'ordinateur sait voler cette carte avec ce drone. Relit toute la carte.
    pub fn has_trace(&self, id: &[u8], drone: &DroneParams) -> Result<(), Failure> {
        let (catalog, id) = self.find(id)?;
        catalog.trace(&id, drone).map(drop).map_err(no_trace)
    }

    /// Les adversaires ont-ils un tracé pour ces choix ? Sans rien lire sur le disque.
    pub fn rivals_fly(&self, map: &[u8], drone: &[u8]) -> Result<bool, Failure> {
        if known_to_rivals(map).is_err() || known_to_rivals(drone).is_err() {
            return Ok(false);
        }
        let (catalog, map) = self.find(map)?;
        Ok(catalog.lists_trace(&map, &resolve(drone)?))
    }

    pub fn map(&self, id: &[u8]) -> Result<DsPackage, Failure> {
        DsPackage::new(self.package(id)?)
    }
}

pub fn failed(e: impl ToString) -> Failure {
    Failure::Failed(e.to_string())
}

fn no_trace(e: impl ToString) -> Failure {
    Failure::Race(DS_ERROR_RACE_CONTENT, e.to_string())
}

/// Un adversaire ouvre seulement l'extension de base : le reste, il ne le trouverait pas.
pub fn known_to_rivals(id: &[u8]) -> Result<(), Failure> {
    let id = resolve(id)?;
    if id.extension() == BASE {
        return Ok(());
    }
    Err(no_trace(format!(
        "Partie impossible : les adversaires ne connaissent que les contenus du jeu, pas {id}"
    )))
}

pub fn resolve(id: &[u8]) -> Result<ContentId, Failure> {
    if id.len() > MAX_ID {
        let start = String::from_utf8_lossy(&id[..32]);
        return Err(failed(format!("Identifiant trop long : « {start}… »")));
    }
    let id = String::from_utf8_lossy(id);
    ContentId::resolve(&id, BASE).map_err(|e| failed(format!("Identifiant « {id} » refusé : {e}")))
}
