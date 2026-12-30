//! Pièces et modèles : ceux du programme, puis les pièces de cette machine.
use crate::Refusal;
use drone_spec::{Part, PartId, Sheet};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

macro_rules! public {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../catalog/", $name)))),*]
    };
}

const PARTS: [(&str, &str); 17] = public![
    "generic-battery-1100.toml",
    "generic-battery-1480.toml",
    "generic-battery-2200.toml",
    "generic-battery.toml",
    "generic-camera.toml",
    "generic-esc.toml",
    "generic-fc.toml",
    "generic-frame-arms.toml",
    "generic-frame.toml",
    "generic-motor-1700.toml",
    "generic-motor-2000.toml",
    "generic-motor.toml",
    "generic-payload.toml",
    "generic-prop-94.toml",
    "generic-prop-122.toml",
    "generic-prop.toml",
    "generic-receiver.toml",
];
const MODELS: [(&str, &str); 1] = [("generic-5in", include_str!("../catalog/generic-5in.json"))];
/// Taille d'une fiche de pièce.
const MAX_FILE: u64 = 1 << 20;

pub struct Entry {
    pub part: Part,
    /// Fichier de cette machine, ou `None` pour une pièce du programme.
    pub file: Option<PathBuf>,
}

#[derive(Default)]
pub struct Catalog {
    parts: BTreeMap<PartId, Entry>,
    /// Fiches locales ignorées : ce que dit leur `id`, et pourquoi.
    broken: Vec<(String, String)>,
}

impl Catalog {
    /// `local` : dossier des pièces de cette machine, absent ou non.
    pub fn load(local: &Path) -> Result<Self, Refusal> {
        let mut all = Self::default();
        for (name, text) in PARTS {
            let bad = |e: String| Refusal::Refused(format!("{name} : {e}"));
            let part = Part::from_toml(text).map_err(|e| bad(e.to_string()))?;
            all.add(part, None).map_err(bad)?;
        }
        let bad = |path: &Path, e: &dyn std::fmt::Display| {
            Refusal::Refused(format!("{} : {e}", path.display()))
        };
        let mut files = vec![];
        match std::fs::read_dir(local) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(bad(local, &e)),
            Ok(entries) => {
                for entry in entries {
                    files.push(entry.map_err(|e| bad(local, &e))?.path());
                }
            }
        }
        files.retain(|f| f.extension().is_some_and(|e| e == "toml"));
        files.sort_unstable();
        for file in files {
            // Une fiche abîmée n'empêche pas d'utiliser les autres.
            let why = |e: &dyn std::fmt::Display| format!("{} : {e}", file.display());
            let part = match read(&file) {
                Err(e) => Err((String::new(), why(&e))),
                Ok(text) => Part::from_toml(&text).map_err(|e| (e.what.clone(), why(&e))),
            };
            match part {
                Ok(part) => all.add_local(part, &file),
                Err((id, why)) => {
                    // Sans nom, la fiche ignorée ne bloque pas celle du programme.
                    let own = |e: &Entry| e.file.is_none() && e.part.id.as_str() == id;
                    let public = all.entries().any(own);
                    all.broken
                        .push((if public { String::new() } else { id }, why));
                }
            }
        }
        Ok(all)
    }

    /// Même identifiant qu'une autre : celle du programme reste ; entre deux pièces de cette
    /// machine, aucune ne sert. Dit dans [`Self::warnings`], sans toucher au reste.
    fn add_local(&mut self, part: Part, file: &Path) {
        let id = part.id.clone();
        if self.broken(&id).is_some() {
            return;
        }
        let Err(e) = self.add(part, Some(file)) else {
            return;
        };
        let why = format!("{} : {e}", file.display());
        let public = self.parts[&id].file.is_none();
        // Sans nom, la fiche ignorée ne bloque pas celle du programme.
        let blocked = if public { "" } else { id.as_str() };
        self.broken.push((blocked.into(), why));
        if !public {
            self.parts.remove(&id);
        }
    }

    /// Aucune pièce n'en cache une autre.
    fn add(&mut self, part: Part, file: Option<&Path>) -> Result<(), String> {
        if let Some(known) = self.parts.get(&part.id) {
            let place = known.file.as_ref().map(|f| f.display().to_string());
            let place = place.unwrap_or_else(|| "le catalogue du programme".into());
            return Err(format!("« {} » existe déjà dans {place}", part.id));
        }
        let file = file.map(Path::to_owned);
        self.parts.insert(part.id.clone(), Entry { part, file });
        Ok(())
    }

    pub fn find(&self, id: &PartId) -> Option<Part> {
        self.parts.get(id).map(|e| e.part.clone())
    }

    /// Raison pour laquelle la fiche de cette pièce est ignorée.
    pub fn broken(&self, id: &PartId) -> Option<&str> {
        let found = self.broken.iter().find(|b| b.0 == id.as_str());
        found.map(|b| b.1.as_str())
    }

    /// Une phrase par fiche ignorée.
    pub fn warnings(&self) -> impl Iterator<Item = &str> {
        self.broken.iter().map(|b| b.1.as_str())
    }

    /// Toutes les pièces, avec leurs bancs.
    pub fn parts(&self) -> Vec<Part> {
        self.entries().map(|e| e.part.clone()).collect()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.parts.values()
    }
}

fn read(file: &Path) -> std::io::Result<String> {
    // Avant d'ouvrir : un tube attendrait son autre bout.
    if !std::fs::metadata(file)?.is_file() {
        return Err(std::io::Error::other("fichier ordinaire attendu"));
    }
    let mut text = String::new();
    let read = std::fs::File::open(file)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)?;
    if read as u64 > MAX_FILE {
        return Err(std::io::Error::other("plus de 1 Mio"));
    }
    Ok(text)
}

pub fn models() -> impl Iterator<Item = &'static str> {
    MODELS.iter().map(|m| m.0)
}

pub fn model(name: &str) -> Result<Sheet, Refusal> {
    let known = MODELS.iter().find(|m| m.0 == name).ok_or_else(|| {
        let names = MODELS.map(|m| m.0).join(", ");
        Refusal::Refused(format!("modèle « {name} » inconnu. Modèles : {names}"))
    })?;
    let mut sheet = Sheet::from_json(known.1.as_bytes())?;
    sheet.from = Some(name.into());
    Ok(sheet)
}
