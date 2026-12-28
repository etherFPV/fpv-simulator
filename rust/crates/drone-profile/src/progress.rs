//! Progression d'un élève : ses derniers essais d'une leçon. Rien ici ne touche aux records.
use crate::record::{Damage, seal, unseal};
use crate::{GAMEPAD, Loaded, Notice, Profile, ProfileError, RADIO, load};
use doc_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::time::SystemTime;

/// Essais d'une leçon avec un appareil.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Tries {
    /// Réussi ou non, le plus ancien d'abord. Seulement ceux que la leçon regarde.
    pub last: Vec<bool>,
    pub total: u32,
    /// Leçon terminée ce jour-là, en secondes depuis 1970 : le reste malgré des échecs ensuite.
    pub done_unix_s: Option<u64>,
}

/// Un document : autres règles ou autre appareil, autre document.
#[derive(Deserialize, Serialize)]
struct Page {
    lesson: String,
    rules_blake3: String,
    device: String,
    tries: Tries,
}

impl Page {
    fn new(lesson: &str, rules_blake3: &str, device: &str) -> Self {
        Self {
            lesson: lesson.into(),
            rules_blake3: rules_blake3.into(),
            device: device.into(),
            tries: Tries::default(),
        }
    }

    fn key(&self) -> String {
        let named = serde_json::to_vec(&[&self.lesson, &self.rules_blake3, &self.device]);
        blake3::hash(&named.expect("textes")).to_hex().to_string()
    }

    fn from_bytes(bytes: &[u8], key: &str) -> Result<Self, Damage> {
        let page: Self = unseal(bytes)?;
        if page.key() != key {
            return Err(Damage::Damaged);
        }
        Ok(page)
    }
}

/// À dire à l'élève quand la dernière page n'est pas bonne.
fn notice(found: &Loaded<Page>, lesson: &str) -> Option<Notice> {
    let lost = found.sheet.is_none();
    let bad = !found.damaged.is_empty() || (lost && found.head > 0);
    bad.then(|| Notice::Progress {
        lesson: lesson.into(),
        lost,
    })
}

impl Profile {
    /// Essais gardés ; aucun si les règles de la leçon ont changé depuis. `device` : [`RADIO`] ou
    /// [`GAMEPAD`]. La note dit qu'une page est abîmée. Ne crée rien.
    pub fn progress(
        &self,
        lesson: &str,
        rules_blake3: &str,
        device: &str,
    ) -> Result<(Tries, Option<Notice>), ProfileError> {
        if let Err(e) = fs::symlink_metadata(&self.progress) {
            return match e.kind() {
                ErrorKind::NotFound => Ok((Tries::default(), None)),
                _ => Err(ProfileError::Io(self.progress.clone(), e)),
            };
        }
        let store = Store::open_even_published(&self.progress)?;
        let page = Page::new(lesson, rules_blake3, device);
        let found = load(&store, &page.key(), Page::from_bytes)?;
        let notice = notice(&found, lesson);
        Ok((found.sheet.unwrap_or(page).tries, notice))
    }

    /// Ajoute un essai. Leçon terminée : `needed` réussites sur les `last` derniers. Une page abîmée
    /// reste sur le disque, une saine la suit, et la note le dit.
    pub fn add_try(
        &mut self,
        lesson: &str,
        rules_blake3: &str,
        device: &str,
        ok: bool,
        needed: u8,
        last: u8,
    ) -> Result<(Tries, Option<Notice>), ProfileError> {
        if device != RADIO && device != GAMEPAD {
            return Err(ProfileError::Refused("ni radio, ni manette"));
        }
        let store = Store::open_even_published(&self.progress)?;
        loop {
            let page = Page::new(lesson, rules_blake3, device);
            let key = page.key();
            let found = load(&store, &key, Page::from_bytes)?;
            let notice = notice(&found, lesson);
            let mut page = found.sheet.unwrap_or(page);
            let t = &mut page.tries;
            t.last.push(ok);
            t.last.drain(..t.last.len().saturating_sub(last.into()));
            t.total = t.total.saturating_add(1);
            if t.last.iter().filter(|ok| **ok).count() >= needed.into() && t.done_unix_s.is_none() {
                let now = SystemTime::UNIX_EPOCH.elapsed();
                t.done_unix_s = Some(now.map_or(0, |since| since.as_secs()));
            }
            let bytes = seal(&page);
            let written = match found.head {
                0 => store.create(&key, &bytes, "essai"),
                head => store.commit(&key, head, &bytes, "essai"),
            };
            match written {
                Ok(_) => return Ok((page.tries, notice)),
                // Un autre jeu vient d'écrire : ajouter après lui.
                Err(StoreError::Conflict { .. } | StoreError::Exists(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
}
