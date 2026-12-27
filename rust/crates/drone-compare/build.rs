//! Note la version du code dans l'exécutable : un exécutable périmé se voit ainsi dans sa sortie.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.trim().to_string())
}

fn main() {
    // Tout ce dont le résultat dépend dans le dépôt.
    let sources = ["../drone-core", "../drone-params", "../drone-power", "."];
    let mut status = vec!["status", "--porcelain", "--"];
    status.extend(sources);
    let version = match (git(&["rev-parse", "--short=12", "HEAD"]), git(&status)) {
        (Some(commit), Some(changes)) if changes.is_empty() => commit,
        (Some(commit), _) => format!("{commit}, code modifié depuis"),
        (None, _) => "inconnue".into(),
    };
    println!("cargo::rustc-env=CODE_VERSION={version}");
    sources
        .iter()
        .for_each(|s| println!("cargo::rerun-if-changed={s}"));
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={log}");
    }
}
