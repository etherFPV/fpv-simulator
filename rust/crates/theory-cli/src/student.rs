//! Progression de l'élève, sur cette machine seulement.
use doc_store::{Store, StoreError};
use drone_theory::{Course, Exam, Progress};
use std::path::{Path, PathBuf};

/// Un document par examen : l'A2 ne touche jamais à la progression A1/A3.
fn id(exam: Exam) -> &'static str {
    match exam {
        Exam::A1A3 => "progression",
        Exam::A2 => "progression-a2",
    }
}

pub struct Student {
    store: Store,
    /// Dernière révision lue ou écrite, 0 au premier lancement.
    rev: u32,
    exam: Exam,
    /// En A1/A3, seules les révisions servent.
    pub course: Course,
}

impl Student {
    pub fn open(folder: Option<&Path>, exam: Exam) -> Result<Self, String> {
        let folder = folder.map_or_else(default_folder, |f| Ok(f.into()))?;
        let store = Store::open(&folder).map_err(|e| e.to_string())?;
        let rev = match store.head(id(exam)) {
            Ok(rev) => rev,
            Err(StoreError::NotFound(_)) => 0,
            Err(e) => return Err(e.to_string()),
        };
        let mut course = Course::default();
        if rev > 0 {
            let bytes = store.read(id(exam), rev).map_err(|e| e.to_string())?;
            let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            match exam {
                Exam::A1A3 => course.progress = Progress::from_json(&text)?,
                Exam::A2 => course = Course::from_json(&text)?,
            }
        }
        Ok(Self {
            store,
            rev,
            exam,
            course,
        })
    }

    /// Écrit une révision entière : un arrêt brutal laisse la précédente intacte.
    pub fn save(&mut self) -> Result<(), String> {
        let bytes = match self.exam {
            Exam::A1A3 => self.course.progress.to_json(),
            Exam::A2 => self.course.to_json(),
        };
        let saved = match self.rev {
            0 => self
                .store
                .create(id(self.exam), bytes.as_bytes(), "réponse"),
            base => self
                .store
                .commit(id(self.exam), base, bytes.as_bytes(), "réponse"),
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
