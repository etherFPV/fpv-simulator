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

const PARTS: [(&str, &str); 9] = public![
    "generic-battery.toml",
    "generic-camera.toml",
    "generic-esc.toml",
    "generic-fc.toml",
    "generic-frame.toml",
    "generic-motor.toml",
    "generic-payload.toml",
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

pub struct Catalog(BTreeMap<PartId, Entry>);

impl Catalog {
    /// `local` : dossier des pièces de cette machine, absent ou non.
    pub fn load(local: &Path) -> Result<Self, Refusal> {
        let mut all = Self(BTreeMap::new());
        for (name, text) in PARTS {
            all.add(text, None)
                .map_err(|e| Refusal::Refused(format!("{name} : {e}")))?;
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
            let text = read(&file).map_err(|e| bad(&file, &e))?;
            all.add(&text, Some(&file)).map_err(|e| bad(&file, &e))?;
        }
        Ok(all)
    }

    /// Aucune pièce n'en cache une autre.
    fn add(&mut self, text: &str, file: Option<&Path>) -> Result<(), String> {
        let part = Part::from_toml(text).map_err(|e| e.to_string())?;
        if let Some(known) = self.0.get(&part.id) {
            let place = known.file.as_ref().map(|f| f.display().to_string());
            let place = place.unwrap_or_else(|| "le catalogue du programme".into());
            return Err(format!("« {} » existe déjà dans {place}", part.id));
        }
        let file = file.map(Path::to_owned);
        self.0.insert(part.id.clone(), Entry { part, file });
        Ok(())
    }

    pub fn find(&self, id: &PartId) -> Option<Part> {
        self.0.get(id).map(|e| e.part.clone())
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.0.values()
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

pub fn model(name: &str) -> Result<Sheet, Refusal> {
    let known = MODELS.iter().find(|m| m.0 == name).ok_or_else(|| {
        let names = MODELS.map(|m| m.0).join(", ");
        Refusal::Refused(format!("modèle « {name} » inconnu. Modèles : {names}"))
    })?;
    let mut sheet = Sheet::from_json(known.1.as_bytes())?;
    sheet.from = Some(name.into());
    Ok(sheet)
}
