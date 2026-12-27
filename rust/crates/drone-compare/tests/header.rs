//! Chaque résultat dit d'abord quel code et quelles options l'ont produit. Un exécutable périmé a
//! déjà faussé une étude : docs/etudes/2026-12-27-calage-vols-reels.md.
use std::process::Command;

fn git(args: &[&str]) -> String {
    let out = Command::new("git").args(args).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn the_output_starts_with_the_code_version_the_sheet_and_the_options() {
    let sheet = "../../../config/calage/tii-racing.toml";
    let out = Command::new(env!("CARGO_BIN_EXE_drone-compare"))
        .args([
            "dossier-absent",
            sheet,
            "--set",
            "duty=0.029",
            "--only",
            "13a",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let commit = git(&["rev-parse", "--short=12", "HEAD"]);
    assert!(!commit.is_empty());
    let sources = ["../drone-core", "../drone-params", "../drone-power", "."];
    let changed = !git(&[&["status", "--porcelain", "--"], &sources[..]].concat()).is_empty();
    let mark = if changed {
        ", code modifié depuis"
    } else {
        ""
    };
    assert_eq!(lines[0], format!("Code : {commit}{mark}"));
    let hash = std::fs::read_to_string(sheet).unwrap();
    let hash = hash.split("params_blake3 = \"").nth(1).unwrap();
    assert_eq!(
        lines[1],
        format!("Fiche : {sheet}, empreinte {}", &hash[..64])
    );
    assert_eq!(lines[2], "Options : --set duty=0.029 --only 13a");
}
