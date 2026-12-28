//! Extensions présentes, vues par le jeu : la base, puis celles du joueur. Une extension en panne
//! ne touche qu'elle-même.
use crate::archive::Opened;
use crate::install::{is_folder, read_state};
use crate::keys::SIGNATURE_LEN;
use crate::trust::{judge, read, vouch};
use crate::{EXTENSION, InstallError, Keys, Status, io_at};
use content_id::{ContentId, check_extension};
use drone_runtime::catalog::{
    CatalogError, ContentCatalog, Entry, Title, read_manifest, read_signature,
};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub struct Library {
    base: ContentCatalog,
    installed: Vec<Installed>,
}

pub struct Installed {
    pub id: String,
    /// Vide si l'état lui-même est illisible.
    pub version: String,
    /// Version où l'on peut revenir.
    pub backup: Option<String>,
    /// L'extension et qui l'a faite, ou la raison du refus.
    pub state: Result<(ContentCatalog, Status), InstallError>,
}

impl Library {
    pub fn base_only(base: &Path) -> Result<Self, InstallError> {
        Ok(Self {
            base: ContentCatalog::open(base)?,
            installed: vec![],
        })
    }

    /// Seule la base peut faire échouer l'ouverture. Dossier `root` absent : aucune extension.
    pub fn open(base: &Path, root: &Path, keys: &Keys) -> Result<Self, InstallError> {
        let base = Self::base_only(base)?;
        let mut installed = vec![];
        for (id, dir) in extensions(root).unwrap_or_default() {
            let (version, backup, state) = match read_state(&dir) {
                // Installation coupée avant la fin : rien n'est installé.
                Ok(None) => continue,
                Ok(Some(s)) => {
                    let opened = open_version(&dir.join(&s.active), &id, &s.active, keys);
                    (s.active, s.backup, opened)
                }
                Err(e) => (String::new(), None, Err(e)),
            };
            installed.push(Installed {
                id,
                version,
                backup,
                state,
            });
        }
        Ok(Self { installed, ..base })
    }

    pub fn base(&self) -> &ContentCatalog {
        &self.base
    }

    /// Dans l'ordre des noms.
    pub fn installed(&self) -> &[Installed] {
        &self.installed
    }

    /// Extension qui contient cet identifiant. Absente ou refusée : jamais une autre à la place.
    pub fn of(&self, id: &ContentId) -> Result<&ContentCatalog, InstallError> {
        let name = id.extension();
        if name == self.base.id() {
            return Ok(&self.base);
        }
        match self.installed.iter().find(|i| i.id == name) {
            None => Err(InstallError::NotInstalled(name.into())),
            Some(i) => match &i.state {
                Ok((catalog, _)) => Ok(catalog),
                Err(e) => Err(InstallError::Refused(format!("{name} : {e}"))),
            },
        }
    }
}

/// Dossiers qui portent un nom d'extension, dans l'ordre. Aucun lien.
pub fn extensions(root: &Path) -> Result<Vec<(String, PathBuf)>, InstallError> {
    let mut found = vec![];
    for entry in fs::read_dir(root).map_err(io_at(root))? {
        let entry = entry.map_err(io_at(root))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if check_extension(&name).is_ok() && is_folder(&entry.path()) {
            found.push((name, entry.path()));
        }
    }
    found.sort();
    Ok(found)
}

/// Ouvre une version installée. Le manifeste est lu une fois : le texte jugé est celui qui sert.
/// Les empreintes des fichiers se vérifient à leur lecture, voir [`ContentCatalog::read`].
pub fn open_version(
    dir: &Path,
    id: &str,
    version: &str,
    keys: &Keys,
) -> Result<(ContentCatalog, Status), InstallError> {
    // Un lien mènerait à des fichiers qui ne sont pas les nôtres.
    if !is_folder(dir) {
        return Err(CatalogError::Missing(format!("{version}/")).into());
    }
    let manifest = read_manifest(dir)?;
    let signature = read_signature(dir, SIGNATURE_LEN as u64)?;
    let signed = vouch(manifest.as_bytes(), signature.as_deref(), keys)?;
    let catalog = read(dir, &manifest)?;
    if catalog.id() != id || catalog.version() != version {
        let found = format!("{} {}", catalog.id(), catalog.version());
        let why = format!("le dossier de {id} {version} contient {found}");
        return Err(InstallError::Refused(why));
    }
    let status = judge(&catalog, signed)?;
    Ok((catalog.compare()?, status))
}

/// Ce qu'une archive propose, à montrer avant d'installer.
#[derive(Clone, Debug)]
pub struct Offer {
    pub id: String,
    pub version: String,
    pub title: Title,
    pub author: String,
    /// Place prise une fois installée, sans le manifeste.
    pub bytes: u64,
    /// Ce qu'elle ajoute, dans son ordre.
    pub contents: Vec<Entry>,
    pub status: Status,
    /// Empreinte du manifeste montré, à redonner à [`crate::install()`].
    pub manifest: blake3::Hash,
}

/// Lit et juge une archive. N'écrit rien, et ne dit rien des fichiers, contrôlés à l'installation.
pub fn inspect(archive: &Path, keys: &Keys) -> Result<Offer, InstallError> {
    let a = Opened::open(archive, keys)?;
    Ok(Offer {
        status: judge(&a.catalog, a.signed)?,
        manifest: a.hash(),
        id: a.catalog.id().into(),
        version: a.catalog.version().into(),
        title: a.catalog.title().clone(),
        author: a.catalog.author().into(),
        contents: a.catalog.entries().to_vec(),
        bytes: a.catalog.files().map(|(_, bytes, _)| bytes).sum(),
    })
}

/// Une archive trouvée, et ce qu'elle propose ou pourquoi elle est refusée.
pub type Found = (PathBuf, Result<Offer, InstallError>);

/// Archives posées par le joueur dans `folder`, bonnes ou non, dans l'ordre des noms. Dossier
/// absent : aucune.
pub fn offers(folder: &Path, keys: &Keys) -> Result<Vec<Found>, InstallError> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        entries => entries.map_err(io_at(folder))?,
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
    paths.retain(|p| p.extension().is_some_and(|e| e == EXTENSION));
    paths.sort();
    let offers = paths.into_iter().map(|p| {
        let offer = inspect(&p, keys);
        (p, offer)
    });
    Ok(offers.collect())
}
