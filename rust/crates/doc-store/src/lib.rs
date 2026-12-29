//! Révisions d'un document sur disque.
//!
//! `<racine>/<id>/rev/000001.json` : jamais modifié une fois écrit. Deux programmes peuvent
//! travailler en même temps : un verrou par document, et un refus si la base a changé.

mod error;

pub use error::StoreError;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trash: Option<Trash>,
}

/// Passage par la corbeille, et numéro de la place qu'un document y a.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trash {
    In(u32),
    Out(u32),
}

/// Document à la corbeille. Deux du même nom ont deux numéros, le plus récent a le plus grand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discarded {
    pub id: String,
    pub number: u32,
    /// Dernière révision.
    pub rev: u32,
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
        let number = self.next_number(id)?;
        fs::rename(&dir, self.place(id, number)).map_err(io(&dir))?;
        self.moved(id, head, Trash::In(number));
        Ok(())
    }

    /// Reprend un document jeté : celui de ce numéro, ou le dernier de ce nom. `base` est sa
    /// dernière révision, et le nom doit être libre.
    pub fn restore(&self, id: &str, number: Option<u32>, base: u32) -> Result<(), StoreError> {
        let dir = self.dir(id)?;
        let all = self.discarded()?.into_iter();
        let mut same = all.filter(|d| d.id == id && number.is_none_or(|n| n == d.number));
        let missing = || StoreError::NotFound(format!("{id}, dans la corbeille"));
        let number = same.next_back().ok_or_else(missing)?.number;
        let from = self.place(id, number);
        let _lock = self.lock(&from)?;
        let head = last(&from)?;
        if head != base {
            return Err(StoreError::Conflict { head });
        }
        if fs::symlink_metadata(&dir).is_ok() {
            // Reste d'une création coupée, sans révision : il cède sa place, sans être effacé.
            // Avant le verrou : il s'écrirait au bout d'un lien.
            if last(&dir)? != 0 {
                return Err(StoreError::Exists(id.into()));
            }
            let _lock = self.lock(&dir)?;
            if last(&dir)? != 0 {
                return Err(StoreError::Exists(id.into()));
            }
            fs::rename(&dir, self.place(id, self.next_number(id)?)).map_err(io(&dir))?;
        }
        fs::rename(&from, &dir).map_err(io(&from))?;
        self.moved(id, head, Trash::Out(number));
        Ok(())
    }

    /// Ce que [`Self::restore`] peut reprendre, par nom puis du plus ancien au plus récent.
    pub fn discarded(&self) -> Result<Vec<Discarded>, StoreError> {
        let mut all = vec![];
        for (id, number) in self.thrown()? {
            // Un reste sans révision n'a rien à rendre ; un dossier illisible n'en cache pas d'autres.
            let rev = last(&self.place(&id, number)).unwrap_or(0);
            if rev != 0 {
                all.push(Discarded { id, number, rev });
            }
        }
        all.sort_unstable_by(|a, b| (&a.id, a.number).cmp(&(&b.id, b.number)));
        Ok(all)
    }

    fn trash(&self) -> PathBuf {
        self.root.join(".trash")
    }

    fn place(&self, id: &str, number: u32) -> PathBuf {
        self.trash().join(format!("{id}@{number}"))
    }

    fn next_number(&self, id: &str) -> Result<u32, StoreError> {
        let all = self.thrown()?.into_iter();
        let last = all.filter(|(name, _)| name == id).map(|(_, n)| n).max();
        Ok(last.unwrap_or(0).saturating_add(1))
    }

    /// Nom et numéro de chaque dossier de la corbeille.
    fn thrown(&self) -> Result<Vec<(String, u32)>, StoreError> {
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

    /// Le dossier a déjà changé de place : rien ici ne doit faire croire à un échec.
    fn moved(&self, id: &str, rev: u32, way: Trash) {
        for d in [&self.root, &self.trash()] {
            let _ = File::open(d).and_then(|f| f.sync_all());
        }
        let why = match way {
            Trash::In(_) => "mis à la corbeille",
            Trash::Out(_) => "repris de la corbeille",
        };
        self.note(id, rev, why, Some(way));
    }

    /// Écritures notées pour ce document, de la plus ancienne à la plus récente, sans celles d'un
    /// autre du même nom passé par la corbeille. Une ligne abîmée est ignorée.
    pub fn history(&self, id: &str) -> Result<Vec<Note>, StoreError> {
        self.head(id)?;
        let path = self.root.join(JOURNAL);
        let file = match options().read(true).open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            file => file.map_err(io(&path))?,
        };
        let (mut notes, mut away) = (vec![], HashMap::new());
        for line in BufReader::new(file).split(b'\n') {
            let line = line.map_err(io(&path))?;
            let note = serde_json::from_slice::<Note>(&line).ok();
            let Some(note) = note.filter(|n| n.id == id) else {
                continue;
            };
            if let Some(Trash::Out(k)) = note.trash {
                // Inconnu : jeté quand son numéro ne s'écrivait pas, son histoire est encore là.
                notes = away.remove(&k).unwrap_or(notes);
            }
            let gone = note.trash;
            notes.push(note);
            if let Some(Trash::In(k)) = gone {
                away.insert(k, std::mem::take(&mut notes));
            }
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
        self.note(id, rev, why, None);
        Ok(rev)
    }

    /// La révision est déjà écrite : un journal illisible ne doit pas faire croire à un échec.
    fn note(&self, id: &str, rev: u32, why: &str, trash: Option<Trash>) {
        let date = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let line = serde_json::json!(Note {
            unix_s: date,
            id: id.into(),
            rev,
            why: why.into(),
            trash,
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
