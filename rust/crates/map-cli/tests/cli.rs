use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RING: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../maps/tests/anneau-10.json"
);

struct Work(PathBuf);

impl Work {
    /// Hors du dépôt, sinon refusé.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("drone-map-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// Sortie, ou message d'erreur.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(env!("CARGO_BIN_EXE_drone-map"))
            .args(args)
            .arg("--workspace")
            .arg(&self.0)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap().trim_end().to_owned();
        if out.status.success() {
            Ok(text(out.stdout))
        } else {
            Err(text(out.stderr))
        }
    }

    fn refused(&self, args: &[&str], code: &str) {
        let e = self.run(args).unwrap_err();
        assert!(e.starts_with(&format!("{code} : ")), "{args:?} : {e}");
    }

    /// Identifiant et dossier de la carte générée.
    fn generate(&self, args: &[&str]) -> (String, PathBuf) {
        let out = self.run(&[&["generate", "a"], args].concat()).unwrap();
        let (id, dir) = out.split_once('\t').unwrap();
        (id.into(), dir.into())
    }

    /// Document modifié, prêt pour `put`.
    fn edited(&self, change: impl FnOnce(&mut Value)) -> String {
        let mut d = serde_json::from_str(&self.run(&["get", "a"]).unwrap()).unwrap();
        change(&mut d);
        let path = self.0.join("edite.json");
        fs::write(&path, d.to_string()).unwrap();
        path.to_str().unwrap().into()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().into(), fs::read(e.path()).unwrap()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_map_is_created_generated_twice_and_published() {
    let (w, other) = (Work::new("publier"), Work::new("autre"));
    for w in [&w, &other] {
        assert_eq!(w.run(&["create", "a", RING]).unwrap(), "1");
    }
    let (build, dir) = w.generate(&[]);
    let (again, elsewhere) = other.generate(&[]);
    assert_eq!(build, again);
    assert_eq!(files(&dir), files(&elsewhere));

    let (preview, _) = w.generate(&["--apercu"]);
    w.refused(&["publish", "a", "1.0.0", "--build", &preview], "NOT_FINAL");
    w.refused(&["publish", "a", "../1", "--build", &build], "INVALID_OP");
    let published = w
        .run(&["publish", "a", "1.0.0", "--build", &build])
        .unwrap();
    assert_eq!(
        w.run(&["publish", "a", "1.0.0", "--build", &build])
            .unwrap(),
        published
    );
    let seen = w.run(&["verify", &published]).unwrap();
    assert!(
        seen.contains("10 passages par tour, parcours non contrôlé"),
        "{seen}"
    );

    // Un autre contenu demande un autre numéro ; l'ancien paquet reste.
    let edited = w.edited(|d| d["course"]["laps"] = 5.into());
    assert_eq!(w.run(&["put", "a", &edited, "--base", "1"]).unwrap(), "2");
    w.refused(&["publish", "a", "1.0.1", "--build", &build], "STALE_BUILD");
    let (second, _) = w.generate(&[]);
    w.refused(
        &["publish", "a", "1.0.0", "--build", &second],
        "VERSION_EXISTS",
    );
    w.run(&["publish", "a", "1.0.1", "--build", &second])
        .unwrap();
    w.run(&["verify", &published]).unwrap();
}

#[test]
fn a_stale_or_foreign_edit_changes_nothing() {
    let w = Work::new("conflit");
    w.run(&["create", "a"]).unwrap();
    let edited = w.edited(|d| d["name"] = "Deux".into());
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    w.refused(&["put", "a", &edited, "--base", "1"], "REV_CONFLICT");
    w.refused(&["put", "a", RING, "--base", "2"], "INVALID_OP");
    w.refused(&["get", "b"], "NOT_FOUND");
    assert_eq!(w.run(&["list"]).unwrap(), "a\t2");
}

/// Une mise à jour du générateur ne bloque pas les cartes anciennes.
#[test]
fn an_old_map_is_updated_on_request() {
    let w = Work::new("moteur");
    w.run(&["create", "a"]).unwrap();
    let edited = w.edited(|d| d["engine"] = "0.1.0".into());
    w.run(&["put", "a", &edited, "--base", "1"]).unwrap();
    w.refused(&["generate", "a"], "ENGINE_MISMATCH");
    assert_eq!(w.run(&["engine-update", "a", "--base", "2"]).unwrap(), "3");
    w.generate(&[]);
}
