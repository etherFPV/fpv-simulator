//! Installation, retrait et retour en arrière. Coupée n'importe où, une installation laisse
//! l'ancienne version ou la nouvelle, jamais un mélange.
//!
//! ```text
//! <racine>/.verrou             un seul programme écrit à la fois
//! <racine>/.en-cours-<n>/      copie pas encore contrôlée
//! <racine>/.retire-<n>/        à effacer
//! <racine>/.vue-<id>           dernière version signée installée, gardée après un retrait
//! <racine>/<id>/etat.toml      version active et version de secours
//! <racine>/<id>/<version>/     jamais modifiée ensuite
//! ```
//! Aucun lien n'est suivi, et un disque monté là-dedans fait tout refuser : effacer ne sort jamais
//! de la racine.
//! Seul le remplacement d'`etat.toml`, d'un coup, change ce que voit le jeu.
use crate::archive::Opened;
use crate::library::{extensions, open_version};
use crate::trust::{Status, judge, numbers};
use crate::{InstallError, Keys, io_at, open_plain};
use content_id::check_extension;
use drone_runtime::catalog::{ContentCatalog, read_manifest};
use map_format::is_version;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const LOCK: &str = ".verrou";
const PENDING: &str = ".en-cours-";
const DOOMED: &str = ".retire-";
const SEEN: &str = ".vue-";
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
/// depuis est refusée. `older` : le joueur a confirmé qu'il veut une version plus ancienne que
/// [`newer`] ; sans cela, [`InstallError::Older`].
pub fn install(
    archive: &Path,
    root: &Path,
    keys: &Keys,
    shown: blake3::Hash,
    older: bool,
) -> Result<Outcome, InstallError> {
    install_at(archive, root, keys, shown, older, &mut |_| {})
}

/// `reached` est appelé après chaque étape : les essais y coupent le programme.
pub(crate) fn install_at(
    archive: &Path,
    root: &Path,
    keys: &Keys,
    shown: blake3::Hash,
    older: bool,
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
    let (id, version) = (opened.catalog.id(), opened.catalog.version());
    if let Some(v) = newer(root, id, version)
        && !older
    {
        return Err(InstallError::Older(v));
    }
    let done = place(opened, status, root, keys, reached);
    // Un reste ne change plus rien : `clean` le dira au lancement.
    sweep(root);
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
    let state = read_state(&dir);

    let target = dir.join(&version);
    let intact = open_version(&target, &id, &version, keys)
        .is_ok_and(|(catalog, _)| catalog.check_all().is_ok());
    if intact {
        // Une version publiée ne change pas : deux contenus différents ont deux numéros.
        if read_manifest(&target)? != opened.manifest {
            let why = format!("{id} {version} est déjà là, avec un autre contenu");
            return Err(InstallError::Refused(why));
        }
        if matches!(&state, Ok(Some(s)) if s.active == version) {
            return Ok(Outcome::Already);
        }
    } else {
        let pending = free(root, PENDING);
        fs::create_dir(&pending).map_err(io_at(&pending))?;
        opened.extract(&pending)?;
        ContentCatalog::open(&pending)?.check_all()?;
        reached("extraite");

        fs::create_dir_all(&dir).map_err(io_at(&dir))?;
        sync(root)?;
        if fs::symlink_metadata(&target).is_ok() {
            // Abîmée : la remplacer ne perd rien.
            rename(&target, &free(root, DOOMED))?;
            reached("ancienne écartée");
        }
        rename(&pending, &target)?;
        sync(&dir)?;
        reached("posée");
    }

    // En secours, la première version entière : l'active d'avant, puis son secours. État illisible :
    // la plus récente présente, sinon le ménage effacerait tout.
    let mut others = match state {
        Ok(Some(s)) => [Some(s.active), s.backup].into_iter().flatten().collect(),
        Ok(None) => vec![],
        Err(_) => versions(&dir)?,
    };
    others.retain(|v| *v != version);
    let backup = others.into_iter().find(|v| {
        let opened = open_version(&dir.join(v), &id, v, keys);
        opened.is_ok_and(|(catalog, _)| catalog.check_all().is_ok())
    });
    let state = State {
        active: version.clone(),
        backup,
    };
    write_state(&dir, &state)?;
    if status == Status::Official {
        // Manqué, l'état garde encore la version active.
        let _ = write_at_once(&seen(root, &id), &version);
    }
    reached("active");
    let _ = prune(&dir, &state);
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
    // D'un coup : jamais une extension à moitié effacée.
    rename(&dir, &free(root, DOOMED))?;
    sync(root)?;
    sweep(root);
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

/// Efface ce qu'une coupure a laissé. À appeler au lancement, avant d'ouvrir les extensions. Rend
/// ce qui ne s'efface pas, à dire au joueur : les extensions s'ouvrent quand même.
pub fn clean(root: &Path) -> Result<Vec<InstallError>, InstallError> {
    if !is_folder(root) {
        return Ok(vec![]);
    }
    let _lock = lock(root)?;
    let mut stuck = sweep(root);
    for (_, dir) in extensions(root)? {
        match read_state(&dir) {
            Ok(Some(state)) => stuck.extend(prune(&dir, &state).err()),
            // Première installation coupée : aucune version n'a jamais servi.
            Ok(None) => {
                let none = State {
                    active: String::new(),
                    backup: None,
                };
                stuck.extend(prune(&dir, &none).err());
                // Échoue si le joueur y a posé autre chose : ce n'est pas à nous.
                let _ = fs::remove_dir(&dir);
            }
            // Ne rien effacer sans savoir ce qui sert.
            Err(_) => {}
        }
    }
    Ok(stuck)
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

/// Dossiers au nom d'une version, la plus récente d'abord.
fn versions(dir: &Path) -> Result<Vec<String>, InstallError> {
    let mut found = vec![];
    for entry in fs::read_dir(dir).map_err(io_at(dir))? {
        let name = entry.map_err(io_at(dir))?.file_name();
        found.extend(name.into_string().ok().filter(|n| is_version(n)));
    }
    found.sort_by_key(|v| std::cmp::Reverse(numbers(v)));
    Ok(found)
}

/// Premier nom libre : un reste impossible à effacer ne gêne jamais la suite. Sous le verrou.
fn free(root: &Path, prefix: &str) -> PathBuf {
    let mut names = (0u32..).map(|n| root.join(format!("{prefix}{n}")));
    let absent = |p: &PathBuf| fs::symlink_metadata(p).is_err();
    names.find(absent).unwrap_or_default()
}

/// Efface les copies en cours et ce qui est retiré ; rend ce qui ne s'efface pas. Sous le verrou.
fn sweep(root: &Path) -> Vec<InstallError> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    let ours = entries.filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        name.starts_with(PENDING) || name.starts_with(DOOMED)
    });
    ours.filter_map(|e| erase(&e.path()).err()).collect()
}

/// Version plus récente déjà installée, active ou vue ; `None` si `version` est celle qui sert.
/// Vue : une vieille version signée, à la faille connue, ne revient pas sans bruit après un
/// retrait ou un état abîmé.
pub fn newer(root: &Path, id: &str, version: &str) -> Option<String> {
    let active = read_state(&root.join(id)).unwrap_or(None).map(|s| s.active);
    if active.as_deref() == Some(version) {
        return None;
    }
    let known = active.into_iter().chain(read_seen(&seen(root, id)));
    let highest = known.max_by_key(|v| numbers(v))?;
    (numbers(version) < numbers(&highest)).then_some(highest)
}

fn seen(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{SEEN}{id}"))
}

/// Efface un dossier, un fichier, un lien sans le suivre, un tube. Absent : rien à faire.
fn erase(path: &Path) -> Result<(), InstallError> {
    let done = if is_folder(path) {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match done {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(InstallError::Stuck(path.into())),
        _ => Ok(()),
    }
}

/// Tenu jusqu'à la fermeture du fichier, même si le programme meurt. Refuse une racine où effacer
/// sortirait de chez nous.
fn lock(root: &Path) -> Result<File, InstallError> {
    let path = root.join(LOCK);
    // Sans suivre de lien, ni attendre l'autre bout d'un tube.
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let mut options = File::options();
    let file = options.create(true).append(true).custom_flags(flags);
    let file = file.open(&path);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        let why = format!(
            "{} n'est pas un fichier, à retirer à la main",
            path.display()
        );
        return Err(InstallError::Refused(why));
    }
    let file = file.map_err(io_at(&path))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(InstallError::Busy),
        Err(TryLockError::Error(e)) => return Err(io_at(&path)(e)),
    }
    let mounts = Path::new("/proc/self/mountinfo");
    let table = fs::read(mounts).map_err(io_at(mounts))?;
    let real = root.canonicalize().map_err(io_at(root))?;
    match mounted_below(&table, &real) {
        Some(place) => {
            let why = format!("un autre disque est monté dans {}", place.display());
            Err(InstallError::Refused(why))
        }
        None => Ok(file),
    }
}

/// Premier montage sous `root`, racine non comprise. Compare les chemins et non les disques : un
/// dossier du même disque peut être monté là aussi.
pub(crate) fn mounted_below(table: &[u8], root: &Path) -> Option<PathBuf> {
    let lines = table.split(|&b| b == b'\n');
    let places = lines.filter_map(|l| l.split(|&b| b == b' ').nth(4));
    let places = places.map(|raw| {
        // Espace, tabulation, fin de ligne et barre inverse y sont écrits en octal.
        let mut path = vec![];
        let mut rest = raw;
        while let Some((&b, after)) = rest.split_first() {
            let code = after.first_chunk::<3>().filter(|_| b == b'\\');
            let code = code.and_then(|c| u8::from_str_radix(str::from_utf8(c).ok()?, 8).ok());
            path.push(code.unwrap_or(b));
            rest = if code.is_some() { &after[3..] } else { after };
        }
        PathBuf::from(OsString::from_vec(path))
    });
    let mut below = places.filter(|p| p != root && p.starts_with(root));
    below.next()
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
