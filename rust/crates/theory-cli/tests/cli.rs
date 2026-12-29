#[path = "../../drone-theory/tests/common/mod.rs"]
mod common;

use doc_store::Store;
use drone_theory::{Bank, Course, Date, Exam, Progress};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
        self.start_in("UTC0", args)
    }

    /// `zone` : fuseau horaire de l'ordinateur.
    fn start_in(&self, zone: &str, args: &[&str]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_theory-cli"))
            .env("TZ", zone)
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
///
/// Répond aussi à la demande d'envoi d'une copie.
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
            let letter = letter.trim_start_matches("* ");
            choices.push((letter.to_owned(), choice.to_owned()));
        }
        if line.starts_with('[') {
            choices.clear();
        }
        if line.starts_with("Réponse") || line.contains("Tapez oui") {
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
    let all = w.play(&["diagnostic", "--graine", "5"], |_| "un faux");
    assert_eq!(all.matches("à apprendre : fiche").count(), 9, "{all}");
    for t in Exam::A1A3.topics() {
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

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs()
}

/// Contenu d'essai vérifié ces dernières 24 h : un examen commencé avant minuit reste possible.
fn fresh(text: &str) -> String {
    let today = Date::from_unix_seconds(now() - 24 * 3600);
    text.replace("2020-02-29", &today.to_string())
        .replace("2020-08-29", &today.plus_days(30).to_string())
}

/// Même dossier d'élève que `Work::new`, avec un contenu A2 à jour.
fn a2_work(name: &str) -> Work {
    let w = Work::new(name);
    fs::write(w.0.join("contenu/essai.toml"), fresh(&common::a2())).unwrap();
    w
}

/// Mention, brouillon, dates et formation officielle : à chaque lancement.
#[test]
fn every_start_says_what_this_is_not() {
    let w = Work::new("rappel");
    for args in [&["diagnostic"][..], &["fiche", "surete"], &["reviser"]] {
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
    let fresh = fresh(&common::content()).replace("version = 1\n", "version = 2\n");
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
    let answers = ["zut", "deux faux", "juste", "juste", "juste"];
    let all = w.play(&args, |n| answers[n]);
    let asked: Vec<_> = all.lines().filter(|l| l.starts_with('[')).collect();
    assert_eq!(asked.len(), 4, "{all}");
    assert_eq!(asked[0], asked[3]);
    assert!(all.contains("raison de deux faux") && all.contains("Règle inventée."));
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

/// Le BAPD demande un entraînement réel : dit avant chaque écran A2.
#[test]
fn every_a2_screen_first_says_that_real_training_is_needed() {
    let w = a2_work("a2-rappel");
    fs::write(w.0.join("contenu/essai.toml"), a2_with_passages()).unwrap();
    for args in [
        &["a2"][..],
        &["a2", "fiche", "risque-sol"],
        &["a2", "diagnostic"],
        &["a2", "reviser"],
        &["a2", "examen"],
        &["a2", "bilan"],
        &["a2", "controler"],
    ] {
        let all = w.play(args, |_| "q");
        for part in [
            "Le BAPD demande un entraînement réel, que ce simulateur ne remplace pas.",
            "Brouillon non relu par un professionnel",
            "Préparation non officielle",
        ] {
            let at = all.find(part);
            assert!(at.is_some_and(|i| i < 800), "{args:?} : {part}\n{all}");
        }
    }
}

#[test]
fn a_mock_exam_is_marked_only_at_the_end() {
    let w = a2_work("a2-examen");
    // Sept erreurs, dont une corrigée en revenant en arrière.
    let mut n = 0;
    let all = w.play(&["a2", "examen", "--graine", "3"], |_| {
        n += 1;
        match n {
            1..=8 => "un faux",
            9 => "8",
            10..=32 => "juste",
            33 => "oui",
            _ => panic!("copie toujours pas envoyée"),
        }
    });
    let (during, after) = all.split_once("0 sans réponse").unwrap();
    assert!(!during.contains("raison de") && !during.contains("Règle inventée"));
    assert_eq!(after.matches("raison de un faux").count(), 7, "{after}");
    let line = "23/30, réussi sur un brouillon non relu (23 demandées) ; aucune question déjà vue.";
    assert!(after.contains(line), "{after}");
    assert!(
        during.contains("entièrement nouveaux restants : 5.\nDont 3 sans"),
        "{during}"
    );
    assert!(after.contains("Indicateur « prêt » fermé : brouillon non relu"));
    assert!(after.contains("Réussir ici ne donne ni titre"));
    let summary = w.play(&["a2", "bilan"], |_| "q");
    assert!(
        summary.contains("23/30") && summary.contains("restants : 4.\nDont 2 sans"),
        "{summary}"
    );
}

/// L'A2 garde sa progression à part, et un examen tué reprend avec ses réponses.
#[test]
fn a_killed_exam_goes_on_and_leaves_the_a1a3_progress_alone() {
    let w = Work::new("a2-arret");
    w.play(&["diagnostic", "--graine", "5"], |_| "juste");
    let files = || {
        let mut all = BTreeMap::new();
        let mut dirs = vec![w.0.join("eleve/progression")];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    all.insert(path.clone(), fs::read(path).unwrap());
                }
            }
        }
        all
    };
    let before = files();
    assert!(!before.is_empty());
    fs::write(w.0.join("contenu/essai.toml"), fresh(&common::a2())).unwrap();

    let mut child = w.start(&["a2", "examen"]);
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    input.write_all(b"a\nb\nc\n").unwrap();
    // La quatrième question s'affiche une fois la troisième réponse enregistrée.
    assert!(lines.any(|l| l.unwrap().starts_with("[4/30")));
    child.kill().unwrap();
    child.wait().unwrap();

    // Ni correction d'une question de la copie, ni autre écriture dans la même progression.
    for word in ["reviser", "diagnostic"] {
        let why = w.refused(&["a2", word]);
        assert!(
            why.contains("Un examen blanc est en cours"),
            "{word} : {why}"
        );
    }

    let mut n = 0;
    let all = w.play(&["a2", "examen"], |_| {
        n += 1;
        ["2", "3", "4", "e", "a", "e", "oui"][n - 1]
    });
    assert!(all.contains("Examen repris"), "{all}");
    let given: Vec<_> = all.lines().filter(|l| l.starts_with("* ")).collect();
    let letters: Vec<_> = given.iter().map(|l| &l[2..3]).collect();
    assert_eq!(letters[..3], ["A", "B", "C"], "{all}");
    assert_eq!(all.matches("27 sans réponse").count(), 2, "{all}");
    assert_eq!(files(), before);
}

/// Deux secondes avant la fin, sans rien taper : la copie part seule.
#[test]
fn the_copy_is_sent_when_the_time_is_over() {
    let w = a2_work("a2-temps");
    let bank = Bank::from_toml([("essai.toml", fresh(&common::a2()).as_str())]).unwrap();
    let mut course = Course::default();
    let start = now() + 2 - Exam::A2.seconds().unwrap();
    // Pas le jour de `start` : peu après minuit UTC, ce serait la veille du contrôle des questions.
    let day = Date::from_unix_seconds(now());
    course.start(&bank, 1, start, day).unwrap();
    let store = Store::open(&w.0.join("eleve")).unwrap();
    store
        .create("progression-a2", course.to_json().as_bytes(), "essai")
        .unwrap();
    let mut child = w.start(&["a2", "examen"]);
    // L'entrée reste ouverte : c'est le temps, et rien d'autre, qui finit l'examen.
    let _input = child.stdin.take().unwrap();
    let mut out = child.stdout.take().unwrap();
    let (send, done) = channel();
    std::thread::spawn(move || {
        let mut all = String::new();
        out.read_to_string(&mut all).unwrap();
        send.send(all)
    });
    let all = done.recv_timeout(Duration::from_secs(10));
    child.kill().unwrap();
    child.wait().unwrap();
    let all = all.expect("examen toujours ouvert après la fin du temps");
    assert!(all.contains("Temps écoulé : copie envoyée."), "{all}");
    assert!(all.contains("0/30, non réussi"), "{all}");
}

#[test]
fn an_exam_that_cannot_be_held_is_refused() {
    let w = Work::new("a2-refus");
    // Contenu A1/A3 donné à l'A2, thème de l'autre examen, examen blanc A1/A3.
    assert!(w.refused(&["a2", "examen"]).contains("autre examen"));
    w.refused(&["a2", "fiche", "surete"]);
    w.refused(&["fiche", "risque-sol"]);
    let why = w.refused(&["examen"]);
    assert!(
        why.contains("0 questions à jour dans le thème securite"),
        "{why}"
    );
    // Contenu expiré : plus aucune question à poser.
    fs::write(w.0.join("contenu/essai.toml"), common::a2()).unwrap();
    let why = w.refused(&["a2", "examen"]);
    assert!(
        why.contains("0 questions à jour dans le thème meteorologie"),
        "{why}"
    );
}

/// Quatorze heures d'avance et douze de retard : jamais le même jour.
#[test]
fn an_exam_is_dated_with_the_local_day() {
    let zones = [
        ("<+14>-14", 14 * 3600, false),
        ("<-12>12", -12 * 3600, false),
        // Inconnu : temps universel, et l'élève le sait.
        ("Nulle/Part", 0, true),
    ];
    for (zone, shift, unknown) in zones {
        let w = Work::new(&format!("a2-jour{shift}"));
        // Vérifié hier : l'ouest est encore la veille.
        let yesterday = Date::from_unix_seconds(now()).plus_days(-1);
        let text = common::a2()
            .replace("2020-02-29", &yesterday.to_string())
            .replace("2020-08-29", &yesterday.plus_days(30).to_string());
        fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
        let local = || Date::from_unix_seconds(now().checked_add_signed(shift).unwrap()).french();
        let before = local();
        let mut child = w.start_in(zone, &["a2", "examen"]);
        let mut input = child.stdin.take().unwrap();
        input.write_all(b"e\noui\n").unwrap();
        let out = child.wait_with_output().unwrap();
        let all = String::from_utf8(out.stdout).unwrap();
        let dated = |day: &str| all.contains(&format!("Examen blanc du {day}"));
        assert!(dated(&before) || dated(&local()), "{zone}\n{all}");
        let told = String::from_utf8(out.stderr).unwrap();
        assert_eq!(told.contains("Fuseau horaire inconnu"), unknown, "{told}");
    }
}

#[test]
fn a_right_answer_easy_to_guess_is_counted() {
    let w = Work::new("longueur");
    fs::write(w.0.join("contenu/essai.toml"), fresh(&common::content())).unwrap();
    assert!(!w.play(&["controler"], |_| "q").contains("AVERTISSEMENT"));
    let text = fresh(&common::content())
        .replacen("\"juste\"", "\"bien juste\"", 2)
        .replacen("\"juste\"", "\"tout à fait juste\"", 1)
        .replace("version = 1\n", "version = 2\n");
    fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    let all = w.play(&["controler"], |_| "q");
    let want = "plus longue dans 3 questions sur 27, dont 1 d'au moins 25 %. securite-3";
    assert!(all.contains(want), "{all}");
}

/// Une progression d'avant l'examen blanc est gardée, et l'examen n'a ni durée ni réserve.
#[test]
fn an_a1a3_exam_keeps_the_old_progress_and_blocks_the_review() {
    let w = Work::new("a1a3-examen");
    let text = fresh(&common::a1a3());
    let bank = Bank::from_toml([("essai.toml", text.as_str())]).unwrap();
    fs::write(w.0.join("contenu/essai.toml"), &text).unwrap();
    let today = Date::from_unix_seconds(now());
    let mut old = Progress::default();
    for q in bank.questions() {
        old.answer(q, true, today);
    }
    let store = Store::open(&w.0.join("eleve")).unwrap();
    store
        .create("progression", old.to_json().as_bytes(), "essai")
        .unwrap();

    let all = w.play(&["examen"], |_| "q");
    assert!(
        all.contains("[1/40]")
            && all.contains("Durée non limitée")
            && all.contains("restants : 1."),
        "{all}"
    );
    assert!(all.contains("Brouillon non relu"), "{all}");
    assert!(!all.contains("BAPD"), "{all}");
    let why = w.refused(&["reviser"]);
    assert!(why.contains("finissez-le d'abord avec examen"), "{why}");
    let mut n = 0;
    let all = w.play(&["examen"], |_| {
        n += 1;
        match n {
            1..=10 => "un faux",
            11..=40 => "juste",
            _ => "oui",
        }
    });
    assert!(all.contains("Examen repris"), "{all}");
    assert!(
        all.contains(
            "30/40, réussi sur un brouillon non relu (30 demandées) ; aucune question déjà posée"
        ),
        "{all}"
    );
    assert!(
        all.contains("plus aucun examen entièrement nouveau"),
        "{all}"
    );
    assert!(!all.contains("Réserve"), "{all}");
    assert!(all.contains("Indicateur « prêt » fermé"), "{all}");
    assert!(!all.contains("neuves"), "{all}");
    // Les 54 questions déjà sues ne reviennent pas : les échéances d'avant ont servi.
    let next = w.play(&["reviser"], |_| "q");
    assert!(next.contains("Rien à revoir aujourd'hui"), "{next}");
}

/// Une bonne note sur des questions connues ne prouve rien : l'écran le dit.
#[test]
fn a_used_up_bank_is_said_and_its_mark_proves_nothing() {
    let w = Work::new("a2-epuise");
    let text = fresh(&common::a2_with(0, 10));
    fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    let sit = || {
        let mut n = 0;
        w.play(&["a2", "examen"], |_| {
            n += 1;
            if n <= 30 { "juste" } else { "oui" }
        })
    };
    let first = sit();
    assert!(first.contains("restants : 1.\nDont 1 sans"), "{first}");
    assert!(first.contains("30/30, réussi sur un brouillon non relu (23 demandées) ; aucune"));
    let second = sit();
    let (before, after) = second.split_once("0 sans réponse").unwrap();
    for part in ["plus aucun examen entièrement nouveau", "Réserve épuisée"] {
        assert!(before.contains(part) && after.contains(part), "{second}");
    }
    assert!(
        after
            .contains("; 30 questions sur 30 déjà vues ou ouvertes à la révision, ne prouve rien.")
    );
}

#[test]
fn a_right_answer_often_apart_is_reported() {
    let w = Work::new("isolee");
    // Trois questions où deux choix se ressemblent : une bonne réponse à l'écart est le hasard.
    let pair = |right: &str| format!("[\"Oui, un\", \"{right}\", \"Non, un\"]");
    let old = "[\"un faux\", \"juste\", \"deux faux\"]";
    let alone = "[\"Oui, un\", \"Non\", \"Oui, deux\"]";
    let text = fresh(&common::content())
        .replacen(old, alone, 1)
        .replacen(old, &pair("Oui"), 2);
    fs::write(w.0.join("contenu/essai.toml"), &text).unwrap();
    assert!(
        !w.play(&["controler"], |_| "q")
            .contains("commencent pareil")
    );
    let text = text
        .replacen(old, alone, 1)
        .replace("version = 1\n", "version = 2\n");
    fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    let all = w.play(&["controler"], |_| "q");
    let want = "sur 4 questions où deux choix commencent pareil, la bonne réponse est l'autre 2 fois, 1 attendues.";
    assert!(all.contains(want), "{all}");
}

/// Un mot qui ne se trouve que dans des choix faux, ou un « non » toujours juste, se devinent.
#[test]
fn words_that_give_the_answer_away_are_reported() {
    let w = Work::new("mots");
    let old = "[\"un faux\", \"juste\", \"deux faux\"]";
    let mut version = 0;
    let mut warnings = |choices: &[&str]| {
        version += 1;
        let text = fresh(&common::content());
        let mut text = text.replace("version = 1\n", &format!("version = {version}\n"));
        for c in choices {
            text = text.replacen(old, c, 1);
        }
        fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
        let all = w.play(&["controler"], |_| "q");
        let lines = all.lines().filter(|l| l.contains("sur") && l.contains('«'));
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    let wrong = "[\"Jamais\", \"À droite\", \"S'il pleut\"]";
    let right = "[\"À gauche\", \"Seulement ici\", \"À droite\"]";
    // Deux choix marqués sur trois sont faux : c'est le hasard.
    assert_eq!(warnings(&[wrong, right]), [""; 0]);
    let all = warnings(&[wrong, wrong]);
    assert!(
        all.len() == 1 && all[0].contains(": 0 bonnes réponses sur 4 choix"),
        "{all:?}"
    );
    let all = warnings(&[right, right]);
    assert!(
        all.len() == 1 && all[0].contains(": 2 bonnes réponses sur 2 choix"),
        "{all:?}"
    );

    let no = "[\"Oui, un\", \"Non, un\", \"Oui, deux\"]";
    let yes = "[\"Non, un\", \"Oui, un\", \"Non, deux\"]";
    assert_eq!(warnings(&[no, yes]), [""; 0]);
    for (choices, n) in [([no, no], 2), ([yes, yes], 0)] {
        let all = warnings(&choices);
        let want = format!("« non » {n} fois sur 2 questions");
        assert!(all.iter().any(|l| l.contains(&want)), "{all:?}");
    }
}

#[test]
fn a_changed_text_needs_a_new_version() {
    let w = Work::new("version");
    let write = |text: &str| fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    let text = fresh(&common::content());
    let changed = text.replacen("\"juste\"", "\"exact\"", 1);
    write(&text);
    w.play(&["controler"], |_| "q");
    write(&changed);
    // Refusé à chaque fois : un refus n'enregistre rien.
    for _ in 0..2 {
        let why = w.refused(&["controler"]);
        assert!(why.contains("sans hausse de version : securite-1"), "{why}");
    }
    let newer = changed.replace("version = 1\n", "version = 2\n");
    write(&newer);
    w.play(&["controler"], |_| "q");
    // Ni retour en arrière, ni changement d'une fiche.
    write(&text);
    w.refused(&["controler"]);
    let sheet = newer.split("[[question]]").next().unwrap();
    let title = sheet.lines().find(|l| l.starts_with("title")).unwrap();
    write(&newer.replacen(title, "title = \"Autre\"", 1));
    assert!(w.refused(&["controler"]).contains("version : fiche-"));
}

#[test]
fn a_control_fails_when_a_programme_line_has_no_question() {
    let w = Work::new("programme");
    let write = |text: String| fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    write(fresh(&common::content()));
    w.play(&["controler"], |_| "q");
    write(fresh(&common::content()).replacen("\"h3\", ", "", 1));
    let why = w.refused(&["controler"]);
    assert!(
        why.contains("h3 assurance : règles de chaque pays"),
        "{why}"
    );
    // Contenu expiré : plus rien n'est couvert.
    write(common::a2());
    assert!(
        w.refused(&["a2", "controler"])
            .contains("b3iii règle 1 pour 1")
    );
}

/// Contenu A2 dont chaque question a sa famille, et chaque famille son passage ; une famille a
/// deux questions.
fn a2_with_passages() -> String {
    let mut text = fresh(&common::a2_with(3, 10));
    let mut links = String::new();
    let ids: Vec<_> = text
        .lines()
        .filter_map(|l| l.strip_prefix("id = \""))
        .collect();
    let ids: Vec<_> = ids
        .iter()
        .map(|l| l.trim_end_matches('"').to_owned())
        .collect();
    for id in ids
        .iter()
        .filter(|id| !id.starts_with("fiche-") && *id != "risque-sol-revision-2")
    {
        let topic = id.rsplitn(3, '-').last().unwrap();
        let family = if id == "risque-sol-revision-1" {
            "paire"
        } else {
            id
        };
        links += &format!("[[passage]]\nfamily = \"{family}\"\nsheet = \"fiche-{topic}\"\n");
    }
    for n in 1..=2 {
        let line = format!("id = \"risque-sol-revision-{n}\"\n");
        text = text.replacen(&line, &format!("{line}family = \"paire\"\n"), 1);
    }
    text + &links
}

#[test]
fn an_error_sends_back_to_the_passage_of_the_sheet() {
    let w = Work::new("passages");
    fs::write(w.0.join("contenu/essai.toml"), a2_with_passages()).unwrap();
    let passage = "À relire, fiche « Fiche risque-sol » :\nTexte inventé sur risque-sol.";
    // Trois questions ouvertes à la révision : ratées, puis justes en fin de séance.
    let right = w.play(&["a2", "reviser", "performances"], |_| "juste");
    assert!(!right.contains("À relire"), "{right}");
    let mut n = 0;
    let all = w.play(&["a2", "reviser", "risque-sol"], |_| {
        n += 1;
        if n <= 3 { "un faux" } else { "q" }
    });
    assert_eq!(all.matches(passage).count(), 3, "{all}");
    // Même paragraphe pour les trois : dit une fois.
    let all = w.play(&["a2", "bilan"], |_| "q");
    let line = "  a2 fiche fiche-risque-sol : « Texte inventé sur risque-sol. »";
    assert_eq!(all.matches("a2 fiche ").count(), 1, "{all}");
    assert!(all.contains(line), "{all}");
    let sheet = w.play(&["a2", "fiche", "fiche-risque-sol"], |_| "q");
    assert!(sheet.contains("Texte inventé sur risque-sol."), "{sheet}");
    assert!(
        !sheet.contains("Texte inventé sur performances."),
        "{sheet}"
    );
    w.refused(&["a2", "fiche", "fiche-inconnue"]);
}

#[test]
fn a_control_fails_when_a_family_has_no_passage() {
    let w = Work::new("sans-passage");
    let text = a2_with_passages();
    let write = |text: &str| fs::write(w.0.join("contenu/essai.toml"), text).unwrap();
    write(&text);
    let all = w.play(&["a2", "controler"], |_| "q");
    assert!(all.contains("renvoie à un passage"), "{all}");
    let link = "[[passage]]\nfamily = \"paire\"\nsheet = \"fiche-risque-sol\"\n";
    assert!(text.contains(link));
    write(&text.replacen(link, "", 1));
    let why = w.refused(&["a2", "controler"]);
    assert!(why.contains("Sans passage de fiche : paire\n"), "{why}");
}
