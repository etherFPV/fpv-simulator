//! Contenu inventé : aucune vraie règle ici.
use drone_theory::{Exam, programme};

pub fn meta(id: &str, topic: &str) -> String {
    format!(
        r#"id = "{id}"
version = 1
exam = "A1A3"
topic = "{topic}"
country = "FR"
source_title = "Règlement de la planète Essai"
source_url = "https://example.org/essai"
source_edition = "Édition 1"
source_date = 2020-01-01
checked_on = 2020-02-29
expires_on = 2020-08-29
author = "essai"
license = "CC0-1.0"
status = "draft"
"#
    )
}

pub fn question(id: &str, topic: &str) -> String {
    let meta = meta(id, topic);
    format!(
        r#"[[question]]
{meta}objective = "essai"
text = "Question {id} ?"
choices = ["un faux", "juste", "deux faux"]
answer = 1
explanation = "Règle inventée."
why_wrong = ["raison de un faux", "", "raison de deux faux"]
"#
    )
}

pub fn sheet(topic: &str) -> String {
    let meta = meta(&format!("fiche-{topic}"), topic);
    format!("[[sheet]]\n{meta}title = \"Fiche {topic}\"\ntext = \"Texte inventé sur {topic}.\"\n")
}

/// Une fiche et trois questions par thème ; la première couvre tout le programme.
pub fn content() -> String {
    let mut all = String::from("schema = 1\n");
    for &t in Exam::A1A3.topics() {
        all += &sheet(t.name());
        for i in 1..=3 {
            all += &question(&format!("{}-{i}", t.name()), t.name());
        }
    }
    cover(&all, Exam::A1A3)
}

/// Assez de questions A1/A3 pour un examen blanc : six par thème.
#[allow(dead_code)] // Chaque fichier d'essais compile ce module pour lui seul.
pub fn a1a3() -> String {
    a1a3_with(6)
}

pub fn a1a3_with(questions: usize) -> String {
    let mut all = content();
    for t in Exam::A1A3.topics() {
        for i in 4..=questions {
            all += &question(&format!("{}-{i}", t.name()), t.name());
        }
    }
    all
}

/// La première question couvre tout le programme.
fn cover(all: &str, exam: Exam) -> String {
    let codes: Vec<_> = programme(exam).iter().map(|(code, _)| code).collect();
    let covers = format!("objective = \"essai\"\ncovers = {codes:?}");
    all.replacen("objective = \"essai\"", &covers, 1)
}

/// Contenu A2 inventé : une fiche, 20 questions de révision et 30 de réserve par thème.
pub fn a2() -> String {
    a2_with(20, 30)
}

pub fn a2_with(revision: usize, reserve: usize) -> String {
    let mut all = String::from("schema = 1\n");
    for t in Exam::A2.topics() {
        let t = t.name();
        all += &sheet(t);
        for i in 1..=revision + reserve {
            let pool = if i > revision { "reserve" } else { "revision" };
            all += &question(&format!("{t}-{pool}-{i}"), t);
            all += &format!("pool = \"{pool}\"\n");
        }
    }
    cover(&all, Exam::A2).replace("\"A1A3\"", "\"A2\"")
}
