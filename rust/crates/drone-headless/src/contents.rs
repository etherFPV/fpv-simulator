//! Commande `contenu` : contrôle une extension et, sur demande, refait ses empreintes.
use drone_core::PHYSICS_VERSION;
use drone_runtime::catalog::{CatalogError, ContentCatalog, seal};
use std::path::Path;

const MAP_ADVICE: &str =
    "Une carte publiée ne change pas : remettre ses fichiers, ou publier une nouvelle version";

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let dir = args.next().ok_or("contenu : dossier attendu")?;
    let (mut sealing, mut origin) = (false, None);
    while let Some(word) = args.next() {
        match word.as_str() {
            "--sceller" => sealing = true,
            "--origine" => origin = Some(args.next().ok_or("--origine : valeur absente")?),
            _ => return Err(format!("Option inconnue : {word}")),
        }
    }
    if origin.is_some() && !sealing {
        return Err("--origine : sans effet sans --sceller".into());
    }
    let folder = Path::new(&dir);
    if sealing {
        seal(folder, origin.as_deref()).map_err(|e| match e {
            CatalogError::Unlisted(_) => {
                format!("{e}. Fichier nouveau : dire d'où il vient avec --origine TEXTE")
            }
            CatalogError::Content { .. } => {
                format!("{e}\nManifeste inchangé. {MAP_ADVICE}")
            }
            e => e.to_string(),
        })?;
    }
    let catalog = ContentCatalog::open(folder).and_then(|c| c.check_all().map(|()| c));
    let catalog = catalog.map_err(|e| match e {
        CatalogError::Changed(ref p) | CatalogError::Missing(ref p) if p.contains(".dsmap/") => {
            format!("{e}\n{MAP_ADVICE}")
        }
        CatalogError::Changed(_) | CatalogError::Unlisted(_) | CatalogError::Missing(_) => {
            format!("{e}\nSi c'est voulu : drone-headless contenu {dir} --sceller")
        }
        e => e.to_string(),
    })?;
    for e in catalog.entries() {
        println!("{}\t{}\t{}\t{}", e.id, e.kind, e.title.fr, e.title.en);
    }
    println!("Contenu intact. Physique {PHYSICS_VERSION}");
    Ok(())
}
