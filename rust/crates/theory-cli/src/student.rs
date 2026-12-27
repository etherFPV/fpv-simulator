//! Progression de l'élève, sur cette machine seulement.
use doc_store::{Store, StoreError};
use drone_theory::Progress;
use std::path::{Path, PathBuf};

const ID: &str = "progression";

pub struct Student {
    store: Store,
    /// Dernière révision lue ou écrite, 0 au premier lancement.
    rev: u32,
    pub progress: Progress,
}

impl Student {
    pub fn open(folder: Option<&Path>) -> Result<Self, String> {
        let folder = folder.map_or_else(default_folder, |f| Ok(f.into()))?;
        let store = Store::open(&folder).map_err(|e| e.to_string())?;
        let rev = match store.head(ID) {
            Ok(rev) => rev,
            Err(StoreError::NotFound(_)) => 0,
            Err(e) => return Err(e.to_string()),
        };
        let progress = if rev == 0 {
            Progress::default()
        } else {
            let bytes = store.read(ID, rev).map_err(|e| e.to_string())?;
            let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            Progress::from_json(&text)?
        };
        Ok(Self {
            store,
            rev,
            progress,
        })
    }

    /// Écrit une révision entière : un arrêt brutal laisse la précédente intacte.
    pub fn save(&mut self) -> Result<(), String> {
        let bytes = self.progress.to_json();
        let saved = match self.rev {
            0 => self.store.create(ID, bytes.as_bytes(), "réponse"),
            base => self.store.commit(ID, base, bytes.as_bytes(), "réponse"),
        };
        self.rev = saved.map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn default_folder() -> Result<PathBuf, String> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = set("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.or_else(|| set("HOME").map(|h| Path::new(&h).join(".local/share")));
    let data = data.ok_or("--dossier : obligatoire, aucun dossier personnel")?;
    Ok(data.join("drone-simul/theory"))
}
