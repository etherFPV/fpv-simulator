//! Ce qu'une extension a le droit de contenir, selon qui l'a faite.
use crate::{GAME_VERSION, InstallError, Keys};
use drone_runtime::catalog::ContentCatalog;
use map_format::is_version;
use serde::Deserialize;
use std::path::Path;

/// Nom réservé à nos extensions, seul ou suivi d'un point.
const OURS: &str = "etherfpv";
/// Livrée avec le jeu, jamais installée.
const BASE: &str = "etherfpv.base";
/// Contenus d'un seul fichier `.toml`. Une carte a des fichiers binaires ; un drone, des réglages
/// Betaflight que rien ne filtre encore ; un mode, aucun menu pour le choisir.
const COMMUNITY_KINDS: [&str; 2] = ["weather", "world"];
const COMMUNITY_FILE: u64 = 1 << 20;
const COMMUNITY_FILES: usize = 200;
/// Lire un manifeste peut prendre cent fois sa taille en mémoire.
const COMMUNITY_MANIFEST: usize = 256 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Signée par une clé du jeu.
    Official,
    /// Personne ne l'a vérifiée.
    Community,
}

/// Avant d'interpréter le manifeste : vrai si une clé du jeu l'a signé. Une signature fausse est
/// refusée, jamais oubliée.
pub fn vouch(manifest: &[u8], signature: Option<&[u8]>, keys: &Keys) -> Result<bool, InstallError> {
    match signature {
        Some(signature) => keys.check(manifest, signature).map(|()| true),
        None if manifest.len() > COMMUNITY_MANIFEST => {
            let why = "sans signature, extension.toml fait 256 Kio au plus";
            Err(InstallError::Refused(why.into()))
        }
        None => Ok(false),
    }
}

/// Interprète le manifeste. Une extension faite pour un jeu plus récent peut avoir un format ou des
/// champs inconnus d'ici : la version demandée passe alors avant la faute trouvée.
pub fn read(dir: &Path, manifest: &str) -> Result<ContentCatalog, InstallError> {
    #[derive(Deserialize)]
    struct Probe {
        requires: Requires,
    }
    #[derive(Deserialize)]
    struct Requires {
        game: String,
    }
    ContentCatalog::declared(dir, manifest).map_err(|fault| {
        match toml::from_str::<Probe>(manifest).map(|p| p.requires.game) {
            Ok(game) if is_version(&game) && too_new(&game) => InstallError::NeedsGame(game),
            _ => fault.into(),
        }
    })
}

fn too_new(game: &str) -> bool {
    numbers(game) > numbers(GAME_VERSION)
}

/// Le nom et la signature vont ensemble. `signed` vient de [`vouch`]. Rien n'est lu sur le disque.
pub fn judge(catalog: &ContentCatalog, signed: bool) -> Result<Status, InstallError> {
    let id = catalog.id();
    let refused = |why: String| Err(InstallError::Refused(why));
    if id == BASE {
        return refused(format!("{BASE} est livrée avec le jeu"));
    }
    let ours = id == OURS
        || id
            .strip_prefix(OURS)
            .is_some_and(|rest| rest.starts_with('.'));
    let status = match (signed, ours) {
        (true, true) => Status::Official,
        (false, true) => {
            let why = format!("« {id} » est un nom réservé aux extensions signées");
            return Err(InstallError::Untrusted(why));
        }
        (true, false) => return refused(format!("« {id} » : seul {OURS}.* se signe")),
        (false, false) => {
            if catalog.files().count() > COMMUNITY_FILES {
                let why = "sans signature, 200 fichiers au plus sont permis";
                return refused(why.into());
            }
            for e in catalog.entries() {
                if !COMMUNITY_KINDS.contains(&e.kind) {
                    let why = "sans signature, seuls des météos et des mondes sont permis";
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
        Some(game) if too_new(game) => Err(InstallError::NeedsGame(game.into())),
        _ => Ok(status),
    }
}

/// Nombres d'une version déjà contrôlée, à comparer dans l'ordre.
pub fn numbers(version: &str) -> Vec<u16> {
    let parts = version.split('.');
    parts.map(|p| p.parse().unwrap_or(0)).collect()
}
