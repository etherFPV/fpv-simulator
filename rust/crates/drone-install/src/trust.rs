//! Ce qu'une extension a le droit de contenir, selon qui l'a faite.
use crate::{GAME_VERSION, InstallError, Keys};
use drone_runtime::catalog::ContentCatalog;

/// Nom réservé à nos extensions, seul ou suivi d'un point.
const OURS: &str = "etherfpv";
/// Livrée avec le jeu, jamais installée.
const BASE: &str = "etherfpv.base";
/// Contenus d'un seul fichier `.toml`. Une carte a des fichiers binaires ; un drone, des réglages
/// Betaflight que rien ne filtre encore.
const COMMUNITY_KINDS: [&str; 3] = ["mode", "weather", "world"];
const COMMUNITY_FILE: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Signée par une clé du jeu.
    Official,
    /// Personne ne l'a vérifiée.
    Community,
}

/// Le nom et la signature vont ensemble : une signature fausse ne fait jamais une extension de
/// communauté. Rien n'est lu sur le disque.
pub fn judge(
    catalog: &ContentCatalog,
    manifest: &str,
    signature: Option<&[u8]>,
    keys: &Keys,
) -> Result<Status, InstallError> {
    let id = catalog.id();
    let refused = |why: String| Err(InstallError::Refused(why));
    if id == BASE {
        return refused(format!("{BASE} est livrée avec le jeu"));
    }
    let ours = id == OURS
        || id
            .strip_prefix(OURS)
            .is_some_and(|rest| rest.starts_with('.'));
    let status = match (signature, ours) {
        (Some(signature), true) => {
            keys.check(manifest.as_bytes(), signature)?;
            Status::Official
        }
        (None, true) => {
            let why = format!("« {id} » est un nom réservé aux extensions signées");
            return Err(InstallError::Untrusted(why));
        }
        (Some(_), false) => return refused(format!("« {id} » : seul {OURS}.* se signe")),
        (None, false) => {
            for e in catalog.entries() {
                if !COMMUNITY_KINDS.contains(&e.kind) {
                    let why = "sans signature, seuls des météos, modes et mondes sont permis";
                    return refused(format!("{} : {why}", e.id));
                }
            }
            for (path, bytes, _) in catalog.files() {
                if !path.ends_with(".toml") || bytes > COMMUNITY_FILE {
                    let why = "sans signature, seuls des .toml de 1 Mio au plus sont permis";
                    return refused(format!("{path} : {why}"));
                }
            }
            Status::Community
        }
    };
    match catalog.needs_game() {
        Some(game) if numbers(game) > numbers(GAME_VERSION) => {
            Err(InstallError::NeedsGame(game.into()))
        }
        _ => Ok(status),
    }
}

/// Nombres d'une version déjà contrôlée, à comparer dans l'ordre.
pub fn numbers(version: &str) -> Vec<u16> {
    let parts = version.split('.');
    parts.map(|p| p.parse().unwrap_or(0)).collect()
}
