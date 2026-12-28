//! Installation, retrait et retour en arrière. Coupée n'importe où, une installation laisse
//! l'ancienne version ou la nouvelle, jamais un mélange.
//!
//! ```text
//! <racine>/.verrou             un seul programme écrit à la fois
//! <racine>/.en-cours/          copie pas encore contrôlée
//! <racine>/.retire/            à effacer
//! <racine>/.vues/<id>          plus haute version signée déjà installée
//! <racine>/<id>/etat.toml      version active et version de secours
//! <racine>/<id>/<version>/     jamais modifiée ensuite
//! ```
//! Seul le remplacement d'`etat.toml`, d'un coup, change ce que voit le jeu.
use crate::archive::Opened;
use crate::library::{extensions, open_version};
use crate::trust::{Status, judge, numbers};
use crate::{InstallError, Keys, io_at, open_plain};
use content_id::check_extension;
use drone_runtime::catalog::{ContentCatalog, read_manifest};
use map_format::is_version;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

const LOCK: &str = ".verrou";
const PENDING: &str = ".en-cours";
const DOOMED: &str = ".retire";
const SEEN: &str = ".vues";
const STATE: &str = "etat.toml";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub active: String,
    pub backup: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Identifiant et version, maintenant actifs.
    Installed(String, String),
    /// Même contenu, intact et déjà actif.
    Already,
}

/// `shown` : empreinte du manifeste montré au joueur par [`crate::inspect`]. Une archive échangée
/// depuis est refusée.
pub fn install(
    archive: &Path,
    root: &Path,
    keys: &Keys,
    shown: blake3::Hash,
) -> Result<Outcome, InstallError> {
    install_at(archive, root, keys, shown, &mut |_| {})
}

/// `reached` est appelé après chaque étape : les essais y coupent le programme.
pub(crate) fn install_at(
    archive: &Path,
    root: &Path,
    keys: &Keys,
    shown: blake3::Hash,
    reached: &mut dyn FnMut(&str),
) -> Result<Outcome, InstallError> {
    let opened = Opened::open(archive, keys)?;
    let status = judge(&opened.catalog, opened.signed)?;
    if opened.hash() != shown {
        let why = "elle a changé depuis qu'elle a été montrée";
        return Err(InstallError::Archive(why.into()));
    }
    // Avant de toucher au disque : une archive piégée n'écrit rien.
    let opened = opened.checked(keys)?;
    fs::create_dir_all(root).map_err(io_at(root))?;
    let _lock = lock(root)?;
    sweep(root)?;
    let done = place(opened, status, root, keys, reached);
    if done.is_err() {
        // La raison du refus compte plus qu'un reste, effacé au prochain passage.
        let _ = sweep(root);
    }
    done
}

fn place(
    opened: Opened,
    status: Status,
    root: &Path,
    keys: &Keys,
    reached: &mut dyn FnMut(&str),
) -> Result<Outcome, InstallError> {
    let (id, version) = (opened.catalog.id(), opened.catalog.version());
    let (id, version) = (id.to_owned(), version.to_owned());
    let dir = root.join(&id);
    if fs::symlink_metadata(&dir).is_ok() && !is_folder(&dir) {
        let why = format!("{} n'est pas un dossier", dir.display());
        return Err(InstallError::Refused(why));
    }
    // Un état illisible n'empêche pas de réparer.
    let state = read_state(&dir).unwrap_or(None);
    // Signée : la plus haute version survit au retrait et à un état abîmé, pour qu'une vieille
    // version, à la faille connue, ne revienne pas sans bruit.
    let official = status == Status::Official;
    let seen = root.join(SEEN).join(&id);
    let seen_version = if official { read_seen(&seen) } else { None };
    let highest = state.iter().map(|s| &s.active).chain(&seen_version);
    if let Some(v) = highest.max_by_key(|v| numbers(v))
        && numbers(&version) < numbers(v)
    {
        return Err(InstallError::Older(v.clone()));
    }

    let target = dir.join(&version);
    let intact = open_version(&target, &id, &version, keys)
        .is_ok_and(|(catalog, _)| catalog.check_all().is_ok());
    if intact {
        // Une version publiée ne change pas : deux contenus différents ont deux numéros.
        if read_manifest(&target)? != opened.manifest {
            let why = format!("{id} {version} est déjà là, avec un autre contenu");
            return Err(InstallError::Refused(why));
        }
        if state.as_ref().is_some_and(|s| s.active == version) {
            return Ok(Outcome::Already);
        }
    } else {
        let pending = root.join(PENDING);
        fs::create_dir(&pending).map_err(io_at(&pending))?;
        opened.extract(&pending)?;
        ContentCatalog::open(&pending)?.check_all()?;
        reached("extraite");

        fs::create_dir_all(&dir).map_err(io_at(&dir))?;
        sync(root)?;
        if fs::symlink_metadata(&target).is_ok() {
            // Abîmée : la remplacer ne perd rien.
            rename(&target, &root.join(DOOMED))?;
            reached("ancienne écartée");
        }
        rename(&pending, &target)?;
        sync(&dir)?;
        reached("posée");
    }

    // Ne garder en secours qu'une version qui s'ouvre.
    let backup = state.and_then(|s| {
        let opens = open_version(&dir.join(&s.active), &id, &s.active, keys).is_ok();
        if opens && s.active != version {
            Some(s.active)
        } else {
            s.backup.filter(|b| *b != version)
        }
    });
    let state = State {
        active: version.clone(),
        backup,
    };
    write_state(&dir, &state)?;
    if official {
        // Manqué, l'état garde encore la version active.
        let _ = fs::create_dir_all(root.join(SEEN));
        let _ = write_at_once(&seen, &version);
    }
    reached("active");
    // L'extension est installée : un reste ne change plus rien, et s'efface au lancement.
    let _ = prune(&dir, &state);
    let _ = sweep(root);
    Ok(Outcome::Installed(id, version))
}

/// Retire toutes les versions. Records et profils sont ailleurs : rien n'y touche.
pub fn remove(root: &Path, id: &str) -> Result<(), InstallError> {
    let absent = || InstallError::NotInstalled(id.into());
    // L'identifiant devient un nom de dossier.
    check_extension(id).map_err(|_| absent())?;
    let dir = root.join(id);
    if !is_folder(&dir) {
        return Err(absent());
    }
    let _lock = lock(root)?;
    sweep(root)?;
    // D'un coup : jamais une extension à moitié effacée.
    rename(&dir, &root.join(DOOMED))?;
    sync(root)?;
    let _ = sweep(root);
    Ok(())
}

/// Revient à la version de secours. L'autre prend sa place : on peut changer d'avis.
pub fn restore(root: &Path, id: &str, keys: &Keys) -> Result<String, InstallError> {
    let absent = || InstallError::NotInstalled(id.into());
    check_extension(id).map_err(|_| absent())?;
    let dir = root.join(id);
    if !is_folder(&dir) {
        return Err(absent());
    }
    let _lock = lock(root)?;
    let state = read_state(&dir)?.ok_or_else(absent)?;
    let Some(backup) = state.backup else {
        let why = format!("{id} n'a pas de version de secours");
        return Err(InstallError::Refused(why));
    };
    let (catalog, _) = open_version(&dir.join(&backup), id, &backup, keys)?;
    catalog.check_all()?;
    let new = State {
        active: backup.clone(),
        backup: Some(state.active),
    };
    write_state(&dir, &new)?;
    Ok(backup)
}

/// Efface ce qu'une coupure a laissé. À appeler au lancement, avant d'ouvrir les extensions.
pub fn clean(root: &Path) -> Result<(), InstallError> {
    if !is_folder(root) {
        return Ok(());
    }
    let _lock = lock(root)?;
    sweep(root)?;
    for (_, dir) in extensions(root)? {
        match read_state(&dir) {
            Ok(Some(state)) => prune(&dir, &state)?,
            // Première installation coupée : aucune version n'a jamais servi.
            Ok(None) => {
                let none = State {
                    active: String::new(),
                    backup: None,
                };
                prune(&dir, &none)?;
                // Échoue si le joueur y a posé autre chose : ce n'est pas à nous.
                let _ = fs::remove_dir(&dir);
            }
            // Ne rien effacer sans savoir ce qui sert.
            Err(_) => {}
        }
    }
    Ok(())
}

/// Efface les versions que l'état ne cite pas. Laisse tout ce qui n'a pas un nom de version.
fn prune(dir: &Path, state: &State) -> Result<(), InstallError> {
    for entry in fs::read_dir(dir).map_err(io_at(dir))? {
        let path = entry.map_err(io_at(dir))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let used = name == state.active.as_str() || state.backup.as_deref() == Some(&*name);
        if is_version(&name) && !used {
            erase(&path)?;
        }
    }
    Ok(())
}

/// Efface la copie en cours et ce qui est retiré. Sous le verrou seulement.
fn sweep(root: &Path) -> Result<(), InstallError> {
    for name in [PENDING, DOOMED] {
        erase(&root.join(name))?;
    }
    Ok(())
}

/// Efface un dossier, un fichier, un lien sans le suivre, un tube. Absent : rien à faire.
fn erase(path: &Path) -> Result<(), InstallError> {
    let done = if is_folder(path) {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match done {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(io_at(path)(e)),
        _ => Ok(()),
    }
}

/// Tenu jusqu'à la fermeture du fichier, même si le programme meurt.
fn lock(root: &Path) -> Result<File, InstallError> {
    let path = root.join(LOCK);
    let mut options = File::options();
    let file = options.create(true).append(true).open(&path);
    let file = file.map_err(io_at(&path))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(InstallError::Busy),
        Err(TryLockError::Error(e)) => Err(io_at(&path)(e)),
    }
}

/// Un vrai dossier, pas un lien.
pub fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn rename(from: &Path, to: &Path) -> Result<(), InstallError> {
    fs::rename(from, to).map_err(io_at(from))
}

fn sync(dir: &Path) -> Result<(), InstallError> {
    let synced = File::open(dir).and_then(|f| f.sync_all());
    synced.map_err(io_at(dir))
}

/// Illisible : comme absente, l'état garde encore la version active.
fn read_seen(path: &Path) -> Option<String> {
    let mut text = String::new();
    let file = open_plain(path).ok()?;
    file.take(64).read_to_string(&mut text).ok()?;
    is_version(&text).then_some(text)
}

/// `None` : aucune version n'a fini de s'installer.
pub fn read_state(dir: &Path) -> Result<Option<State>, InstallError> {
    let path = dir.join(STATE);
    let mut text = String::new();
    match open_plain(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        file => file
            .and_then(|f| f.take(4096).read_to_string(&mut text))
            .map_err(io_at(&path))?,
    };
    let bad = || InstallError::Refused(format!("{} est abîmé", path.display()));
    let state: State = toml::from_str(&text).map_err(|_| bad())?;
    // Ces noms deviennent des dossiers.
    if !is_version(&state.active) || !state.backup.as_deref().is_none_or(is_version) {
        return Err(bad());
    }
    Ok(Some(state))
}

fn write_state(dir: &Path, state: &State) -> Result<(), InstallError> {
    let text = toml::to_string(state).map_err(|e| InstallError::Refused(e.to_string()))?;
    write_at_once(&dir.join(STATE), &text)
}

/// L'ancien texte ou le nouveau, jamais un mélange.
fn write_at_once(path: &Path, text: &str) -> Result<(), InstallError> {
    let dir = path.parent().unwrap_or(path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = dir.join(format!(".{name}.part"));
    // Reste d'une coupure, ou lien : jamais suivi.
    erase(&part)?;
    let written = File::create_new(&part)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
    written.map_err(io_at(&part))?;
    if is_folder(path) {
        erase(path)?;
    }
    rename(&part, path)?;
    sync(dir)
}
