//! Révisions d'un document sur disque.
//!
//! `<racine>/<id>/rev/000001.json` : jamais modifié une fois écrit. Deux programmes peuvent
//! travailler en même temps : un verrou par document, et un refus si la base a changé.

mod error;

pub use error::StoreError;

use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Journal de toutes les écritures, à côté des documents.
pub const JOURNAL: &str = "journal.jsonl";

/// Écriture d'une révision, telle que notée dans le journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub unix_s: u64,
    pub id: String,
    pub rev: u32,
    pub why: String,
}

#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    patience: Duration,
}

impl Store {
    /// Ouvre le dossier, créé au besoin. Refusé dans un dépôt git relié à un serveur.
    pub fn open(root: &Path) -> Result<Self, StoreError> {
        // Contrôlé avant de créer quoi que ce soit, puis sur le chemin réel.
        let absolute = std::path::absolute(root).map_err(io(root))?;
        if let Some(there) = absolute.ancestors().find_map(|d| d.canonicalize().ok()) {
            unpublished(&there)?;
        }
        fs::create_dir_all(root).map_err(io(root))?;
        let root = root.canonicalize().map_err(io(root))?;
        unpublished(&root)?;
        Self::open_even_published(&root)
    }

    /// Comme [`Self::open`], même dans un dépôt git relié à un serveur : seulement pour un contenu
    /// qui peut être publié sans gêne.
    pub fn open_even_published(root: &Path) -> Result<Self, StoreError> {
        fs::create_dir_all(root).map_err(io(root))?;
        Ok(Self {
            root: root.canonicalize().map_err(io(root))?,
            patience: Duration::from_secs(5),
        })
    }

    /// Attente maximale d'un verrou, 5 s au départ.
    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// Écrit la révision 1 d'un nouveau document.
    pub fn create(&self, id: &str, bytes: &[u8], why: &str) -> Result<u32, StoreError> {
        let dir = self.dir(id)?;
        for d in [&dir, &dir.join("rev")] {
            match fs::create_dir(d) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io(d)(e)),
                _ => real_dir(d)?,
            }
        }
        let _lock = self.lock(&dir)?;
        if last(&dir)? != 0 {
            return Err(StoreError::Exists(id.into()));
        }
        self.add(id, &dir, 1, bytes, why)
    }

    /// Ajoute une révision, si `base` est toujours la dernière.
    pub fn commit(&self, id: &str, base: u32, bytes: &[u8], why: &str) -> Result<u32, StoreError> {
        self.head(id)?;
        let dir = self.dir(id)?;
        let _lock = self.lock(&dir)?;
        let head = last(&dir)?;
        if head != base {
            return Err(StoreError::Conflict { head });
        }
        let next = head.checked_add(1);
        let next = next.ok_or_else(|| StoreError::Unsafe(rev_path(&dir, head)))?;
        self.add(id, &dir, next, bytes, why)
    }

    /// Numéro de la dernière révision.
    pub fn head(&self, id: &str) -> Result<u32, StoreError> {
        let dir = self.dir(id)?;
        match last(&dir)? {
            0 => Err(StoreError::NotFound(id.into())),
            head => Ok(head),
        }
    }

    pub fn read(&self, id: &str, rev: u32) -> Result<Vec<u8>, StoreError> {
        if !(1..=self.head(id)?).contains(&rev) {
            return Err(StoreError::NotFound(format!("{id}, révision {rev}")));
        }
        let path = rev_path(&self.dir(id)?, rev);
        let mut bytes = Vec::new();
        options()
            .read(true)
            .open(&path)
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .map_err(io(&path))?;
        Ok(bytes)
    }

    /// Documents ayant au moins une révision, par ordre alphabétique. Un dossier illisible y
    /// est aussi, et [`Self::head`] dit pourquoi : son document ne doit pas sembler perdu.
    pub fn list(&self) -> Result<Vec<String>, StoreError> {
        let mut ids = vec![];
        for id in names(&self.root)? {
            match self.head(&id) {
                Ok(_) | Err(StoreError::Io(..)) => ids.push(id),
                Err(_) => {}
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    /// Met un document à la corbeille, entier, si `base` est toujours sa dernière révision. Rien
    /// n'est effacé : seule une personne vide ce dossier.
    pub fn discard(&self, id: &str, base: u32) -> Result<(), StoreError> {
        self.head(id)?;
        let dir = self.dir(id)?;
        let _lock = self.lock(&dir)?;
        let head = last(&dir)?;
        if head != base {
            return Err(StoreError::Conflict { head });
        }
        let trash = self.trash();
        match fs::create_dir(&trash) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io(&trash)(e)),
            _ => {}
        }
        // Refuse aussi une corbeille remplacée par un lien.
        let number = self.thrown(id)?.map_or(1, |(n, _)| n + 1);
        self.shift(&dir, &trash.join(format!("{id}@{number}")))?;
        self.note(id, head, "mis à la corbeille");
        Ok(())
    }

    /// Reprend le dernier document jeté sous ce nom, si `base` est sa dernière révision et si le nom est libre.
    pub fn restore(&self, id: &str, base: u32) -> Result<(), StoreError> {
        let dir = self.dir(id)?;
        let (_, from) = self
            .thrown(id)?
            .ok_or_else(|| StoreError::NotFound(format!("{id}, dans la corbeille")))?;
        let _lock = self.lock(&from)?;
        let head = last(&from)?;
        if head != base {
            return Err(StoreError::Conflict { head });
        }
        if fs::symlink_metadata(&dir).is_ok() {
            return Err(StoreError::Exists(id.into()));
        }
        self.shift(&from, &dir)?;
        self.note(id, head, "repris de la corbeille");
        Ok(())
    }

    /// Ce que [`Self::restore`] peut reprendre : nom et dernière révision, par ordre alphabétique.
    pub fn discarded(&self) -> Result<Vec<(String, u32)>, StoreError> {
        let mut ids: Vec<_> = self.thrown_names()?.into_iter().map(|(id, _)| id).collect();
        ids.sort_unstable();
        ids.dedup();
        let one = |id: String| {
            let (_, dir) = self.thrown(&id).ok()??;
            Some((id, last(&dir).ok()?))
        };
        Ok(ids.into_iter().filter_map(one).collect())
    }

    fn trash(&self) -> PathBuf {
        self.root.join(".trash")
    }

    /// Nom et numéro de chaque dossier de la corbeille.
    fn thrown_names(&self) -> Result<Vec<(String, u32)>, StoreError> {
        let trash = self.trash();
        match real_dir(&trash) {
            Err(StoreError::Io(_, e)) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            other => other?,
        }
        let split = |name: String| {
            let (id, number) = name.split_once('@')?;
            Some((id.to_owned(), number.parse().ok()?))
        };
        Ok(names(&trash)?.into_iter().filter_map(split).collect())
    }

    /// Dernier dossier jeté sous ce nom, et son numéro.
    fn thrown(&self, id: &str) -> Result<Option<(u32, PathBuf)>, StoreError> {
        let all = self.thrown_names()?.into_iter();
        let last = all.filter(|(name, _)| name == id).map(|(_, n)| n).max();
        Ok(last.map(|n| (n, self.trash().join(format!("{id}@{n}")))))
    }

    /// Déplace un dossier d'un seul geste, et attend que le disque l'ait noté.
    fn shift(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        fs::rename(from, to).map_err(io(to))?;
        for d in [&self.root, &self.trash()] {
            File::open(d).and_then(|f| f.sync_all()).map_err(io(d))?;
        }
        Ok(())
    }

    /// Écritures notées pour ce document, de la plus ancienne à la plus récente. Une ligne abîmée
    /// est ignorée.
    pub fn history(&self, id: &str) -> Result<Vec<Note>, StoreError> {
        self.head(id)?;
        let path = self.root.join(JOURNAL);
        let file = match options().read(true).open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            file => file.map_err(io(&path))?,
        };
        let mut notes = vec![];
        for line in BufReader::new(file).split(b'\n') {
            let line = line.map_err(io(&path))?;
            let note = serde_json::from_slice::<Note>(&line).ok();
            notes.extend(note.filter(|n| n.id == id));
        }
        Ok(notes)
    }

    fn dir(&self, id: &str) -> Result<PathBuf, StoreError> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_-.".contains(&b);
        // Un nom caché ou celui du journal gênerait le dossier lui-même.
        let reserved = id.starts_with('.') || id == JOURNAL;
        if !(1..=64).contains(&id.len()) || !id.bytes().all(allowed) || reserved {
            return Err(StoreError::BadId(id.into()));
        }
        Ok(self.root.join(id))
    }

    /// Verrou du document, rendu quand le fichier est fermé.
    fn lock(&self, dir: &Path) -> Result<File, StoreError> {
        let path = dir.join(".lock");
        let file = options()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(io(&path))?;
        if !file.metadata().map_err(io(&path))?.is_file() {
            return Err(StoreError::Unsafe(path));
        }
        let limit = Instant::now() + self.patience;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::Error(e)) => return Err(io(&path)(e)),
                Err(TryLockError::WouldBlock) if Instant::now() >= limit => {
                    return Err(StoreError::Busy);
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// Verrou pris. La révision est sur le disque, entière, quand cette fonction réussit.
    fn add(
        &self,
        id: &str,
        dir: &Path,
        rev: u32,
        bytes: &[u8],
        why: &str,
    ) -> Result<u32, StoreError> {
        let folder = dir.join("rev");
        let part = folder.join(".part");
        let path = rev_path(dir, rev);
        options()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part)
            .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
            .map_err(io(&part))?;
        fs::rename(&part, &path).map_err(io(&path))?;
        for d in [&folder, dir, &self.root] {
            File::open(d).and_then(|f| f.sync_all()).map_err(io(d))?;
        }
        self.note(id, rev, why);
        Ok(rev)
    }

    /// La révision est déjà écrite : un journal illisible ne doit pas faire croire à un échec.
    fn note(&self, id: &str, rev: u32, why: &str) {
        let date = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let line = serde_json::json!(Note {
            unix_s: date,
            id: id.into(),
            rev,
            why: why.into(),
        });
        // Une seule écriture en fin de fichier : deux programmes ne mélangent pas leurs lignes.
        let _ = options()
            .create(true)
            .append(true)
            .open(self.root.join(JOURNAL))
            .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> StoreError {
    let path = path.to_path_buf();
    // `O_NOFOLLOW` répond ELOOP devant un lien ; `O_NONBLOCK`, ENXIO devant un tube sans lecteur.
    move |e| match e.raw_os_error() {
        Some(libc::ELOOP | libc::ENXIO) => StoreError::Unsafe(path),
        _ => StoreError::Io(path, e),
    }
}

/// Ouvre sans suivre un lien symbolique, ni attendre au bout d'un tube.
fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    options
}

fn real_dir(path: &Path) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(StoreError::Unsafe(path.into())),
        Err(e) => Err(io(path)(e)),
    }
}

fn rev_path(dir: &Path, rev: u32) -> PathBuf {
    dir.join(format!("rev/{rev:06}.json"))
}

/// Dernière révision, ou 0. Un nom que [`rev_path`] n'écrirait pas est ignoré.
fn last(dir: &Path) -> Result<u32, StoreError> {
    let folder = dir.join("rev");
    for d in [dir, &folder] {
        match real_dir(d) {
            Err(StoreError::Io(_, e)) if e.kind() == ErrorKind::NotFound => return Ok(0),
            other => other?,
        }
    }
    let number = |name: String| {
        let rev = name.strip_suffix(".json")?.parse().ok()?;
        rev_path(dir, rev).ends_with(&name).then_some(rev)
    };
    let numbers = names(&folder)?.into_iter().filter_map(number);
    Ok(numbers.max().unwrap_or(0))
}

/// Noms lisibles d'un dossier.
fn names(dir: &Path) -> Result<Vec<String>, StoreError> {
    let entries = fs::read_dir(dir).map_err(io(dir))?;
    entries
        .map(|e| e.map(|e| e.file_name().into_string().ok()))
        .filter_map(Result::transpose)
        .collect::<Result<_, _>>()
        .map_err(io(dir))
}

fn unpublished(dir: &Path) -> Result<(), StoreError> {
    match dir.ancestors().find(|d| published(d)) {
        Some(repository) => Err(StoreError::Published(repository.into())),
        None => Ok(()),
    }
}

/// Dans le doute (copie de travail secondaire, réglages illisibles ou pris dans un autre fichier), la réponse est oui.
fn published(dir: &Path) -> bool {
    let git = dir.join(".git");
    match fs::metadata(&git) {
        Err(_) => false,
        Ok(m) if m.is_dir() => fs::read_to_string(git.join("config")).map_or(true, |c| {
            // Git ne distingue pas les majuscules dans un nom de section.
            c.lines()
                .map(|l| l.trim_start().to_ascii_lowercase())
                .any(|l| l.starts_with("[remote") || l.starts_with("[include"))
        }),
        Ok(_) => true,
    }
}
