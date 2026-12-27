#[path = "../../drone-theory/tests/common/mod.rs"]
mod common;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// Dossier de travail hors du dépôt, avec un contenu inventé.
struct Work(PathBuf);

impl Work {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("theory-cli-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("contenu")).unwrap();
        fs::write(dir.join("contenu/essai.toml"), common::content()).unwrap();
        Self(dir)
    }

    fn start(&self, args: &[&str]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_theory-cli"))
            .args(args)
            .arg("--contenu")
            .arg(self.0.join("contenu"))
            .arg("--dossier")
            .arg(self.0.join("eleve"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Répond à chaque question avec le choix voulu ; rend tout ce qui est affiché.
    fn play(&self, args: &[&str], mut want: impl FnMut(usize) -> &'static str) -> String {
        let mut child = self.start(args);
        let (all, _) = talk(&mut child, usize::MAX, &mut want);
        assert!(child.wait().unwrap().success(), "{all}");
        all
    }

    fn refused(&self, args: &[&str]) -> String {
        let out = self.start(args).wait_with_output().unwrap();
        assert!(!out.status.success(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lit et répond, `max` réponses au plus. Rend le texte et le nombre de réponses.
fn talk(
    child: &mut Child,
    max: usize,
    want: &mut impl FnMut(usize) -> &'static str,
) -> (String, usize) {
    let mut input = child.stdin.take().unwrap();
    let (mut all, mut choices, mut n) = (String::new(), Vec::new(), 0);
    for line in BufReader::new(child.stdout.as_mut().unwrap()).lines() {
        let line = line.unwrap();
        if let Some((letter, choice)) = line.trim().split_once(") ") {
            choices.push((letter.to_owned(), choice.to_owned()));
        }
        if line.starts_with('[') {
            choices.clear();
        }
        if line.starts_with("Réponse") {
            let wanted = want(n);
            let found = choices.iter().find(|(_, c)| c == wanted);
            // Un mot absent des choix est tapé tel quel.
            let typed = found.map_or(wanted, |(letter, _)| letter);
            writeln!(input, "{typed}").unwrap();
            n += 1;
        }
        all += &format!("{line}\n");
        // La correction s'affiche une fois la réponse enregistrée.
        if n == max && (line.starts_with("Juste") || line.starts_with("Faux")) {
            break;
        }
    }
    (all, n)
}

#[test]
fn a_diagnostic_ranks_the_topics_and_opens_the_weak_sheets() {
    let w = Work::new("diagnostic");
    let all = w.play(&["diagnostic", "--graine", "5"], |_| "faux un");
    assert_eq!(all.matches("à apprendre : fiche").count(), 9, "{all}");
    for t in drone_theory::Topic::ALL {
        let sheet = w.play(&["fiche", t.name()], |_| "q");
        assert!(sheet.contains(&format!("Texte inventé sur {}.", t.name())));
    }
    // Les 18 ratées passent avant les 9 nouvelles.
    let mut asked = Vec::new();
    let next = w.play(&["reviser", "--graine", "5"], |_| "juste");
    asked.extend(next.lines().filter(|l| l.starts_with('[')));
    assert_eq!(asked.len(), 10);
    assert!(asked.iter().all(|q| all.contains(*q)), "{next}");
}

/// Mention, brouillon, dates et formation officielle : à chaque lancement.
#[test]
fn every_start_says_what_this_is_not() {
    let w = Work::new("rappel");
    for args in [
        &["diagnostic"][..],
        &["fiche", "surete"],
        &["reviser"],
        &["controler"],
    ] {
        let all = w.play(args, |_| "q");
        for part in [
            "Préparation non officielle",
            "Brouillon non relu par un professionnel",
            "vérifié le 29/02/2020",
            "jusqu'au 29/08/2020",
            "À VÉRIFIER",
            "https://www.ecologie.gouv.fr/politiques-publiques/formation-categorie-ouverte-uas",
        ] {
            assert!(all.contains(part), "{args:?} : {part} absent\n{all}");
        }
    }
}

#[test]
fn a_missed_question_returns_at_the_end_of_the_session() {
    let w = Work::new("reviser");
    let args = ["reviser", "assurance", "--graine", "1"];
    // Une frappe inconnue est redemandée, elle ne compte pas comme une erreur.
    let answers = ["zut", "faux deux", "juste", "juste", "juste"];
    let all = w.play(&args, |n| answers[n]);
    let asked: Vec<_> = all.lines().filter(|l| l.starts_with('[')).collect();
    assert_eq!(asked.len(), 4, "{all}");
    assert_eq!(asked[0], asked[3]);
    assert!(all.contains("raison de faux deux") && all.contains("Règle inventée."));
    assert!(all.contains("Règlement de la planète Essai"));
    let after = w.play(&args, |_| panic!("rien à revoir ce jour"));
    assert!(after.contains("Prochaine révision"), "{after}");
}

#[test]
fn a_killed_session_keeps_the_answers_already_given() {
    let w = Work::new("arret");
    let mut child = w.start(&["reviser", "surete"]);
    let (_, n) = talk(&mut child, 2, &mut |_| "juste");
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(n, 2);
    let mut left = 0;
    w.play(&["reviser", "surete"], |n| {
        left = n + 1;
        "juste"
    });
    assert_eq!(left, 1);
}

#[test]
fn a_wrong_call_or_a_wrong_file_is_refused() {
    let w = Work::new("refus");
    w.refused(&[]);
    w.refused(&["fiche"]);
    w.refused(&["fiche", "meteo"]);
    w.refused(&["diagnostic", "--graine", "x"]);
    w.refused(&["reviser", "--inconnu", "x"]);
    let bad = common::content().replacen("answer = 1", "answer = 7", 1);
    fs::write(w.0.join("contenu/essai.toml"), bad).unwrap();
    assert!(w.refused(&["controler"]).contains("securite-1"));
    fs::remove_file(w.0.join("contenu/essai.toml")).unwrap();
    w.refused(&["controler"]);
}
