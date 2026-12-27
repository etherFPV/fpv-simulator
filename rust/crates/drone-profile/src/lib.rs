//! Profil du joueur sur le disque : records et fantômes. Rien n'est jamais effacé, rien n'est
//! envoyé. Chaque appel de [`Profile`] attend le disque : jamais depuis la boucle de vol.
//!
//! `<racine>/profiles/<id>/records/` : un document `doc-store` par [`Conditions`].
//! `<racine>/profiles/<id>/ghosts/<empreinte>.dsghost` : un fichier par fantôme.
mod error;
mod ghost;
mod record;

pub use error::{Notice, ProfileError};
pub use ghost::Ghost;
pub use record::{
    Best, Conditions, DAMAGE_OFF, GAMEPAD, Labels, RADIO, Reason, Record, WeatherKey,
};

use doc_store::{Store, StoreError};
use record::{Damage, Sheet};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Profile {
    store: Store,
    ghosts: PathBuf,
    /// Dernier état lu ou écrit. Un autre jeu a pu faire mieux depuis : `submit` relit.
    sheets: HashMap<String, Sheet>,
}

/// Une fiche telle qu'elle est sur le disque.
struct Loaded {
    /// Dernière révision, même abîmée ; 0 : aucune.
    head: u32,
    sheet: Option<Sheet>,
    damaged: Vec<u32>,
}

impl Profile {
    /// Ouvre `<root>/profiles/<id>/`, créé au besoin. Une fiche illisible n'empêche pas de lire
    /// les autres : les notes disent lesquelles, et leurs fichiers restent en place.
    pub fn open(root: &Path, id: &str) -> Result<(Self, Vec<Notice>), ProfileError> {
        content_id::check_part(id).map_err(ProfileError::Id)?;
        let dir = root.join("profiles").join(id);
        let store = Store::open(&dir.join("records"))?;
        let mut sheets = HashMap::new();
        let mut notices = vec![];
        for key in store.list()? {
            match load(&store, &key) {
                Ok(found) => {
                    let revs = found.damaged.into_iter();
                    notices.extend(revs.map(|rev| Notice::Damaged {
                        key: key.clone(),
                        rev,
                    }));
                    sheets.extend(found.sheet.map(|s| (key, s)));
                }
                Err(why) => notices.push(Notice::Unreadable { key, why }),
            }
        }
        let profile = Self {
            store,
            ghosts: dir.join("ghosts"),
            sheets,
        };
        Ok((profile, notices))
    }

    /// Record connu à l'ouverture ou au dernier `submit` pour ces conditions.
    pub fn best(&self, c: &Conditions, what: Best) -> Option<&Record> {
        self.sheets.get(&c.key())?.best(what)
    }

    /// `true` : record battu et écrit. Un temps égal garde le premier. `Record::ghost` est rempli
    /// ici. Deux jeux ouverts ensemble : le meilleur des deux temps reste.
    pub fn submit(
        &mut self,
        c: &Conditions,
        what: Best,
        mut r: Record,
        ghost: Option<&Ghost>,
    ) -> Result<bool, ProfileError> {
        record::keepable(c, &r).map_err(ProfileError::Refused)?;
        let key = c.key();
        loop {
            let found = load(&self.store, &key)?;
            let mut sheet = found.sheet.unwrap_or_else(|| Sheet::new(c));
            if sheet.best(what).is_some_and(|old| old.ns <= r.ns) {
                self.sheets.insert(key, sheet);
                return Ok(false);
            }
            // Le fantôme d'abord : un record écrit a toujours le sien.
            r.ghost = ghost.map(|g| self.write_ghost(g)).transpose()?;
            *sheet.slot(what) = Some(r.clone());
            let bytes = sheet.to_bytes();
            let written = match found.head {
                0 => self.store.create(&key, &bytes, "record"),
                head => self.store.commit(&key, head, &bytes, "record"),
            };
            match written {
                Ok(_) => {
                    self.sheets.insert(key, sheet);
                    return Ok(true);
                }
                // Un autre jeu vient d'écrire : comparer à son temps.
                Err(StoreError::Conflict { .. } | StoreError::Exists(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub fn ghost(&self, r: &Record) -> Result<Ghost, ProfileError> {
        let name = r.ghost.as_deref().ok_or(ProfileError::NoGhost)?;
        // Une empreinte, jamais un chemin.
        let hash = blake3::Hash::from_hex(name)
            .map_err(|_| ProfileError::Ghost("nom de fichier impossible"))?;
        let path = self.ghost_path(&hash);
        let bytes = fs::read(&path).map_err(|e| ProfileError::Io(path, e))?;
        if blake3::hash(&bytes) != hash {
            return Err(ProfileError::Ghost("fichier abîmé"));
        }
        Ghost::from_bytes(&bytes).map_err(ProfileError::Ghost)
    }

    fn ghost_path(&self, hash: &blake3::Hash) -> PathBuf {
        self.ghosts.join(format!("{}.dsghost", hash.to_hex()))
    }

    /// Le fichier est sur le disque, entier, quand cette fonction réussit. Rend son empreinte.
    fn write_ghost(&self, ghost: &Ghost) -> Result<String, ProfileError> {
        // Un nom par écriture : deux jeux ouverts ensemble ne partagent pas le fichier temporaire.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let part = self
            .ghosts
            .join(format!(".{}-{next}.part", std::process::id()));
        let bytes = ghost.to_bytes();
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
fn load(store: &Store, key: &str) -> Result<Loaded, ProfileError> {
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
        match Sheet::from_bytes(&bytes, key) {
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
