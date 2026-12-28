//! Commande `extension` : fait une archive, l'installe ou la retire, comme le fera le menu.
use drone_install::{
    Keys, Library, Outcome, Status, clean, inspect, install, message, pack, remove, restore,
};
use std::fs;
use std::io::Write;
use std::path::Path;

const USAGE: &str = "extension : voir drone-headless aide";

pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut words: Vec<String> = args.collect();
    let keys = match words.iter().position(|w| w == "--cles") {
        None => Keys::built_in(),
        Some(i) => {
            let file = words.get(i + 1).ok_or("--cles : fichier attendu")?;
            let text = fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
            words.drain(i..i + 2);
            Keys::from_toml(&text)
        }
    };
    let keys = keys.map_err(|e| e.to_string())?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["message", manifest] => {
            let bytes = fs::read(manifest).map_err(|e| format!("{manifest} : {e}"))?;
            let written = std::io::stdout().write_all(&message(&bytes));
            return written.map_err(|e| e.to_string());
        }
        ["faire", dir, out] => pack(Path::new(dir), Path::new(out)),
        ["installer", archive, root, ref older @ ..]
            if matches!(older, [] | ["--plus-ancienne"]) =>
        {
            let archive = Path::new(archive);
            let shown = inspect(archive, &keys);
            let done = shown.and_then(|o| {
                install(
                    archive,
                    Path::new(root),
                    &keys,
                    o.manifest,
                    !older.is_empty(),
                )
            });
            done.map(|done| match done {
                Outcome::Installed(id, version) => println!("{id} {version} installée"),
                Outcome::Already => println!("Déjà installée"),
            })
        }
        ["retirer", id, root] => remove(Path::new(root), id),
        ["revenir", id, root] => {
            restore(Path::new(root), id, &keys).map(|version| println!("{id} {version} active"))
        }
        ["lister", base, root] => list(Path::new(base), Path::new(root), &keys),
        _ => return Err(USAGE.into()),
    };
    done.map_err(|e| e.to_string())
}

/// Nettoie, puis ouvre tout, comme au lancement du jeu.
fn list(base: &Path, root: &Path, keys: &Keys) -> Result<(), drone_install::InstallError> {
    for stuck in clean(root)? {
        eprintln!("{stuck}");
    }
    for i in Library::open(base, root, keys)?.installed() {
        let state = match &i.state {
            Ok((_, Status::Official)) => "officielle".into(),
            Ok((_, Status::Community)) => "communauté, non vérifiée".into(),
            Err(e) => format!("refusée : {e}"),
        };
        println!("{}\t{}\t{state}", i.id, i.version);
    }
    Ok(())
}
