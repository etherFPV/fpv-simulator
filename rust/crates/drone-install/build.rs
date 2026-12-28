//! Clés publiques du jeu, données à la compilation. Sans elles, toute extension signée est refusée.
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=DRONE_CLES_PUBLIQUES");
    let text = match env::var_os("DRONE_CLES_PUBLIQUES").map(PathBuf::from) {
        None => String::new(),
        Some(path) => {
            println!("cargo::rerun-if-changed={}", path.display());
            fs::read_to_string(&path).expect("DRONE_CLES_PUBLIQUES : fichier illisible")
        }
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("donné par cargo"));
    fs::write(out.join("cles.toml"), text).expect("dossier de cargo");
}
