//! Profil du joueur sur le disque : records et fantômes. Aucun record n'est effacé, rien n'est
//! envoyé. Chaque appel de [`Profile`] attend le disque : jamais depuis la boucle de vol.
//!
//! `<racine>/profiles/<id>/records/` : un document `doc-store` par [`Conditions`].
//! `<racine>/profiles/<id>/ghosts/<empreinte>.dsghost` : un fichier par fantôme. Seuls restent
//! celui de chaque record et celui du record d'avant.
//! `<racine>/profiles/<id>/progress/` : un document par leçon, règles et appareil, à part des records.
//! `<racine>/profiles/<id>/.ghosts.lock` : partagé pendant un enregistrement, seul pour le ménage.
mod error;
mod ghost;
mod progress;
mod record;

pub use error::{Notice, ProfileError};
pub use ghost::Ghost;
pub use progress::Tries;
pub use record::{
    Best, Conditions, DAMAGE_OFF, GAMEPAD, Labels, RADIO, Reason, Record, WeatherKey,
};

use blake3::Hash;
use doc_store::{JOURNAL, Store, StoreError};
use record::{Damage, Sheet};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Profile {
    store: Store,
    /// Progression des leçons.
    progress: PathBuf,
    ghosts: PathBuf,
    /// Fichier du verrou des fantômes.
    lock: PathBuf,
    /// Dernier état lu ou écrit. Un autre jeu a pu faire mieux depuis : `submit` relit.
    sheets: HashMap<String, Sheet>,
}

/// Réponse de [`Profile::submit`].
#[derive(Debug)]
pub struct Saved {
    /// Record battu et écrit.
    pub beaten: bool,
    /// Ce qui n'a pas pu être lu ou écrit, à montrer au joueur.
    pub notices: Vec<Notice>,
}

/// Une fiche telle qu'elle est sur le disque.
struct Loaded<T> {
    /// Dernière révision, même abîmée ; 0 : aucune.
    head: u32,
    sheet: Option<T>,
    damaged: Vec<u32>,
}

impl<T> Loaded<T> {
    fn notices(&self, key: &str) -> Vec<Notice> {
        let note = |&rev| Notice::Damaged {
            key: key.into(),
            rev,
        };
        self.damaged.iter().map(note).collect()
    }

    /// Lue, et rien d'inconnu à côté de ses révisions : une révision renommée se voit.
    fn is_whole(&self, dir: &Path) -> bool {
        let part =
            |e: &std::io::Result<fs::DirEntry>| e.as_ref().is_ok_and(|e| e.file_name() == ".part");
        let count = fs::read_dir(dir.join("rev")).map(|d| d.filter(|e| !part(e)).count());
        self.sheet.is_some()
            && self.damaged.is_empty()
            && count.is_ok_and(|n| n == self.head as usize)
    }
}

impl Profile {
    /// Faux seulement si rien n'est là : un dossier illisible existe.
    pub fn exists(root: &Path, id: &str) -> Result<bool, ProfileError> {
        content_id::check_part(id).map_err(ProfileError::Id)?;
        let dir = root.join("profiles").join(id);
        let found = fs::symlink_metadata(dir);
        Ok(!found.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
    }

    /// Ouvre `<root>/profiles/<id>/`, créé au besoin. Une fiche illisible n'empêche pas de lire
    /// les autres : les notes disent lesquelles, et leurs fichiers restent en place.
    pub fn open(root: &Path, id: &str) -> Result<(Self, Vec<Notice>), ProfileError> {
        content_id::check_part(id).map_err(ProfileError::Id)?;
        let dir = root.join("profiles").join(id);
        let records = dir.join("records");
        // Rien de personnel ici : un dossier personnel suivi par git garde ses records.
        let store = Store::open_even_published(&records)?;
        let mut profile = Self {
            store,
            progress: dir.join("progress"),
            ghosts: dir.join("ghosts"),
            lock: dir.join(".ghosts.lock"),
            sheets: HashMap::new(),
        };
        // Avant de lire les fiches : aucune ne change ensuite pendant le ménage. Occupé : il se
        // fera une autre fois.
        let alone = profile.lock().ok().filter(|f| f.try_lock().is_ok());
        let mut notices = vec![];
        notices.extend(profile.check_ghosts().err().map(Notice::NoGhost));
        // Limite acceptée : une seule fiche retirée parmi d'autres ne se voit pas.
        let mut whole = true;
        // Pas `Store::list` : elle tait les liens symboliques.
        let io = |e| ProfileError::Io(records.clone(), e);
        for entry in fs::read_dir(&records).map_err(io)? {
            let name = entry.map_err(io)?.file_name().into_string();
            if name.as_ref().is_ok_and(|n| n == JOURNAL) {
                continue;
            }
            let Some(key) = name.ok().filter(|n| Hash::from_hex(n).is_ok()) else {
                whole = false;
                continue;
            };
            match load(&profile.store, &key, Sheet::from_bytes) {
                Ok(found) => {
                    whole &= found.is_whole(&records.join(&key));
                    notices.extend(found.notices(&key));
                    profile.sheets.extend(found.sheet.map(|s| (key, s)));
                }
                Err(why) => {
                    whole = false;
                    notices.push(Notice::Unreadable { key, why });
                }
            }
        }
        if alone.is_some() && profile.check_ghosts().is_ok() {
            // Une fiche illisible, déplacée ou absente peut citer n'importe quel fantôme.
            profile.clean(whole && !profile.sheets.is_empty());
        }
        Ok((profile, notices))
    }

    /// Record connu à l'ouverture ou au dernier `submit` pour ces conditions. `ranked` : le
    /// classé ou le non classé, qui ne se comparent jamais.
    pub fn best(&self, c: &Conditions, what: Best, ranked: bool) -> Option<&Record> {
        self.sheets.get(&c.key())?.best(what, ranked)
    }

    /// Un temps des mêmes choix existe, mais sur une autre version de la carte nommée `map`. Un
    /// record sans nom de carte ne compte pas : il peut venir d'une autre carte.
    pub fn has_other_map(&self, c: &Conditions, map: &str) -> bool {
        self.sheets.values().any(|s| s.is_other_map(c, map))
    }

    /// Propose un temps. Un temps égal garde le premier. `Record::ghost` est rempli ici ; un
    /// fantôme impossible à écrire donne un record sans fantôme et une note. Deux jeux ouverts
    /// ensemble : le meilleur des deux temps reste.
    pub fn submit(
        &mut self,
        c: &Conditions,
        what: Best,
        mut r: Record,
        ghost: Option<&Ghost>,
    ) -> Result<Saved, ProfileError> {
        record::keepable(c, &r).map_err(ProfileError::Refused)?;
        r.ghost = None;
        let key = c.key();
        let mut ghost = ghost;
        let mut ghost_notice = None;
        // Jusqu'à la fin : un fantôme écrit mais pas encore cité ne doit pas être effacé.
        let _sharing = match ghost.map(|_| self.lock().and_then(|f| f.lock_shared().map(|()| f))) {
            Some(Err(e)) => {
                ghost = None;
                ghost_notice = Some(Notice::NoGhost(ProfileError::Io(self.lock.clone(), e)));
                None
            }
            sharing => sharing,
        };
        loop {
            let found = load(&self.store, &key, Sheet::from_bytes)?;
            let mut notices = found.notices(&key);
            let damaged = !notices.is_empty();
            let mut sheet = found.sheet.unwrap_or_else(|| Sheet::new(c));
            // Fiche abîmée pendant le jeu : la mémoire peut savoir mieux que le disque.
            if let Some(known) = self.sheets.get(&key).filter(|_| damaged) {
                sheet.keep_best(known);
            }
            let old = sheet.best(what, r.ranked());
            let beaten = old.is_none_or(|old| r.ns < old.ns);
            let mut unused = r.ghost.clone();
            if beaten {
                // Le fantôme d'abord : un record ne nomme jamais un fichier absent.
                if let Some(ghost) = ghost.take() {
                    match self.write_ghost(ghost, c) {
                        Ok(name) => r.ghost = Some(name),
                        Err(why) => ghost_notice = Some(Notice::NoGhost(why)),
                    }
                }
                unused = sheet.replace(what, r.clone());
            }
            // Une fiche abîmée est réécrite saine, à la suite.
            if beaten || damaged {
                let bytes = sheet.to_bytes();
                let written = match found.head {
                    0 => self.store.create(&key, &bytes, "record"),
                    head => self.store.commit(&key, head, &bytes, "record"),
                };
                match written {
                    Ok(_) => {}
                    // Un autre jeu vient d'écrire : comparer à son temps.
                    Err(StoreError::Conflict { .. } | StoreError::Exists(_)) => continue,
                    Err(e) => return Err(e.into()),
                }
            }
            self.sheets.insert(key, sheet);
            self.drop_ghost(unused);
            notices.extend(ghost_notice);
            return Ok(Saved { beaten, notices });
        }
    }

    /// Refusé si le fichier est abîmé, ou s'il ne vient pas de ces conditions.
    pub fn ghost(&self, c: &Conditions, r: &Record) -> Result<Ghost, ProfileError> {
        let name = r.ghost.as_deref().ok_or(ProfileError::NoGhost)?;
        // Une empreinte, jamais un chemin.
        let hash =
            Hash::from_hex(name).map_err(|_| ProfileError::Ghost("nom de fichier impossible"))?;
        self.check_ghosts()?;
        let path = self.ghost_path(&hash);
        let io = |e| ProfileError::Io(path.clone(), e);
        // Ni lien suivi, ni attente : ouvrir un tube bloquerait pour toujours.
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
            .map_err(io)?;
        if !file.metadata().map_err(io)?.is_file() {
            return Err(ProfileError::Ghost("ce n'est pas un fichier"));
        }
        // Un octet de plus que permis : le fichier peut grossir pendant la lecture.
        let mut bytes = vec![];
        let limit = ghost::MAX_BYTES as u64 + 1;
        file.take(limit).read_to_end(&mut bytes).map_err(io)?;
        if bytes.len() > ghost::MAX_BYTES {
            return Err(ProfileError::Ghost("fichier trop gros"));
        }
        if blake3::hash(&bytes) != hash {
            return Err(ProfileError::Ghost("fichier abîmé"));
        }
        Ghost::from_bytes(&bytes, c).map_err(ProfileError::Ghost)
    }

    fn ghost_path(&self, hash: &Hash) -> PathBuf {
        self.ghosts.join(format!("{}.dsghost", hash.to_hex()))
    }

    /// Refuse un lien symbolique ou un fichier à la place du dossier.
    fn check_ghosts(&self) -> Result<(), ProfileError> {
        match fs::symlink_metadata(&self.ghosts) {
            Ok(m) if !m.is_dir() => Err(StoreError::Unsafe(self.ghosts.clone()).into()),
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(ProfileError::Io(self.ghosts.clone(), e))
            }
            _ => Ok(()),
        }
    }

    /// Ouvre le fichier du verrou. Le verrou se rend quand le fichier se ferme, même tué.
    fn lock(&self) -> std::io::Result<File> {
        File::options()
            .create(true)
            .append(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.lock)
    }

    /// Efface les restes d'un arrêt brutal : fichiers aux noms donnés par [`Self::write_ghost`],
    /// que rien ne cite. `ghosts` : toutes les fiches sont lues, sinon seuls les `.part` partent.
    /// Verrou pris. Un échec laisse un fichier de trop.
    fn clean(&self, ghosts: bool) {
        let Ok(entries) = fs::read_dir(&self.ghosts) else {
            return;
        };
        for e in entries.flatten() {
            let is_file = e.file_type().is_ok_and(|t| t.is_file());
            let name = e.file_name();
            if is_file && name.to_str().is_some_and(|n| self.is_leftover(n, ghosts)) {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    fn is_leftover(&self, name: &str, ghosts: bool) -> bool {
        if let Some(ghost) = name.strip_suffix(".dsghost") {
            // La même écriture, en minuscules.
            let ours = Hash::from_hex(ghost).is_ok_and(|h| *h.to_hex() == *ghost);
            return ghosts && ours && !self.sheets.values().any(|s| s.uses(ghost));
        }
        let part = name.strip_prefix('.').and_then(|n| n.strip_suffix(".part"));
        let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
        part.and_then(|n| n.split_once('-'))
            .is_some_and(|(process, next)| number(process) && number(next))
    }

    /// Efface un fantôme que plus aucune fiche ne nomme. Un échec laisse un fichier de trop.
    fn drop_ghost(&self, name: Option<String>) {
        let Some(name) = name.filter(|n| !self.sheets.values().any(|s| s.uses(n))) else {
            return;
        };
        if let Ok(hash) = Hash::from_hex(&name)
            && self.check_ghosts().is_ok()
        {
            let _ = fs::remove_file(self.ghost_path(&hash));
        }
    }

    /// Le fichier est sur le disque, entier, quand cette fonction réussit. Rend son empreinte.
    fn write_ghost(&self, ghost: &Ghost, c: &Conditions) -> Result<String, ProfileError> {
        self.check_ghosts()?;
        // Un nom par écriture : deux jeux ouverts ensemble ne partagent pas le fichier temporaire.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let part = self
            .ghosts
            .join(format!(".{}-{next}.part", std::process::id()));
        let bytes = ghost.to_bytes(c);
        let hash = blake3::hash(&bytes);
        let write = || {
            fs::create_dir_all(&self.ghosts)?;
            let mut file = File::create(&part)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&part, self.ghost_path(&hash))?;
            for dir in [Some(self.ghosts.as_path()), self.ghosts.parent()] {
                File::open(dir.expect("ghosts a un parent"))?.sync_all()?;
            }
            Ok(())
        };
        write().map_err(|e| {
            let _ = fs::remove_file(&part);
            ProfileError::Io(self.ghosts.clone(), e)
        })?;
        Ok(hash.to_hex().to_string())
    }
}

/// Dernière révision lisible. Une révision plus récente que ce programme arrête tout : écrire
/// par-dessus cacherait ce qu'elle contient.
fn load<T>(
    store: &Store,
    key: &str,
    read: fn(&[u8], &str) -> Result<T, Damage>,
) -> Result<Loaded<T>, ProfileError> {
    let head = match store.head(key) {
        Err(StoreError::NotFound(_)) => 0,
        head => head?,
    };
    let mut damaged = vec![];
    let mut sheet = None;
    for rev in (1..=head).rev() {
        let bytes = match store.read(key, rev) {
            Err(StoreError::Io(_, e)) if e.kind() == ErrorKind::NotFound => continue,
            bytes => bytes?,
        };
        match read(&bytes, key) {
            Ok(good) => {
                sheet = Some(good);
                break;
            }
            Err(Damage::Newer(schema)) => return Err(ProfileError::Newer(schema)),
            Err(Damage::Damaged) => damaged.push(rev),
        }
    }
    Ok(Loaded {
        head,
        sheet,
        damaged,
    })
}
