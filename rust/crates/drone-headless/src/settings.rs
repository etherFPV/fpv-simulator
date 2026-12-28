//! Betaflight ne lit `--reglages` qu'à la création du dossier de travail. Ensuite, son propre
//! fichier l'emporte : des réglages différents y seraient ignorés sans un mot.
use std::fs;
use std::path::Path;

/// Copie du texte qui a servi à créer le dossier.
const APPLIED: &str = "reglages-appliques.txt";

/// Refuse un dossier créé avec d'autres réglages. `asked` : le texte vient de `--reglages` ; un
/// dossier d'avant cette copie, dont l'origine est inconnue, est alors refusé aussi.
pub fn check(workdir: &Path, text: &str, asked: bool) -> Result<(), String> {
    let copy = workdir.join(APPLIED);
    let failed = |e| format!("{} : {e}", copy.display());
    if !workdir.join("eeprom.bin").exists() {
        fs::create_dir_all(workdir).map_err(failed)?;
        return fs::write(&copy, text).map_err(failed);
    }
    let same = match fs::read_to_string(&copy) {
        Ok(applied) => applied == text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => !asked,
        Err(e) => return Err(failed(e)),
    };
    if same {
        return Ok(());
    }
    Err(format!(
        "{} contient déjà d'autres réglages, qui l'emporteraient : choisir un dossier neuf avec \
         --dossier",
        workdir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_used_folder_refuses_other_settings() {
        let dir = std::env::temp_dir().join(format!("reglages-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Dossier neuf, puis premier vol arrêté avant que Betaflight n'écrive son fichier.
        check(&dir, "a", true).unwrap();
        check(&dir, "b", true).unwrap();
        fs::write(dir.join("eeprom.bin"), "").unwrap();
        check(&dir, "b", true).unwrap();
        assert!(check(&dir, "a", true).unwrap_err().contains("--dossier"));
        assert!(check(&dir, "a", false).is_err());
        // Dossier d'avant la copie : origine inconnue.
        fs::remove_file(dir.join(APPLIED)).unwrap();
        assert!(check(&dir, "a", true).is_err());
        check(&dir, "a", false).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }
}
