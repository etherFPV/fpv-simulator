#[path = "../../drone-theory/tests/common/mod.rs"]
mod common;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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
        let (all, _, _input) = talk(&mut child, usize::MAX, &mut want);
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

/// Lit et répond, `max` réponses au plus. Rend le texte, le nombre de réponses et l'entrée,
/// encore ouverte.
fn talk(
    child: &mut Child,
    max: usize,
    want: &mut impl FnMut(usize) -> &'static str,
) -> (String, usize, ChildStdin) {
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
    (all, n, input)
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
    // 18 ratées et 9 nouvelles : 7 ratées d'abord, puis 3 nouvelles à chaque séance.
    for left in [17, 7] {
        let next = w.play(&["reviser", "--graine", "5"], |_| "juste");
        let asked: Vec<_> = next.lines().filter(|l| l.starts_with('[')).collect();
        let missed: Vec<_> = asked.iter().map(|q| all.contains(*q)).collect();
        assert_eq!(missed, [[true; 7].as_slice(), &[false; 3]].concat());
        let more = format!("Encore {left} questions aujourd'hui");
        assert!(next.contains(&more), "{next}");
        assert!(!next.contains("Prochaine révision"), "{next}");
    }
    let last = w.play(&["reviser"], |_| "juste");
    assert!(
        last.contains("Prochaine révision") && !last.contains("Encore"),
        "{last}"
    );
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

/// Sous la source de la fiche et de la question, pas seulement dans le rappel.
#[test]
fn only_an_expired_rule_is_marked_to_check() {
    let w = Work::new("expire");
    let calls = [&["fiche", "surete"][..], &["reviser", "surete"]];
    let marks = |w: &Work, args| {
        let all = w.play(args, |_| "juste");
        let under: Vec<_> = all.lines().filter(|l| l.contains(" — valable")).collect();
        assert!(!under.is_empty(), "{all}");
        let marked = under.iter().filter(|l| l.ends_with("À VÉRIFIER")).count();
        (marked, under.len(), all.contains("À VÉRIFIER"))
    };
    for args in calls {
        let (marked, all, _) = marks(&w, args);
        assert_eq!(marked, all);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let today = drone_theory::Date::from_unix_seconds(now.as_secs());
    let fresh = common::content()
        .replace("2020-02-29", &today.to_string())
        .replace("2020-08-29", &today.plus_days(30).to_string())
        .replace("version = 1\n", "version = 2\n");
    fs::write(w.0.join("contenu/essai.toml"), fresh).unwrap();
    for args in calls {
        let (marked, _, anywhere) = marks(&w, args);
        assert_eq!((marked, anywhere), (0, false));
    }
}

#[test]
fn an_unreadable_key_is_asked_again() {
    let w = Work::new("frappe");
    let mut child = w.start(&["reviser", "surete"]);
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"\xe9\nq\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let all = String::from_utf8(out.stdout).unwrap();
    assert_eq!(all.matches("Réponse, de A").count(), 2, "{all}");
}

#[test]
fn help_is_given_in_every_usual_way() {
    let w = Work::new("aide");
    for word in ["help", "--help", "-h"] {
        assert!(w.play(&[word], |_| "q").contains("reviser [THEME]"));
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
    let (_, n, _input) = talk(&mut child, 2, &mut |_| "juste");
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
