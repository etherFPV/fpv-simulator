//! Contenu inventé : aucune vraie règle ici.
use drone_theory::{Exam, PROGRAMME};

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
choices = ["faux un", "juste", "faux deux"]
answer = 1
explanation = "Règle inventée."
why_wrong = ["raison de faux un", "", "raison de faux deux"]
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
    let codes = PROGRAMME.map(|(code, _)| code);
    let covers = format!("objective = \"essai\"\ncovers = {codes:?}");
    all.replacen("objective = \"essai\"", &covers, 1)
}

/// Assez de questions A1/A3 pour un examen blanc : six par thème.
#[allow(dead_code)] // Chaque fichier d'essais compile ce module pour lui seul.
pub fn a1a3() -> String {
    let mut all = content();
    for t in Exam::A1A3.topics() {
        for i in 4..=6 {
            all += &question(&format!("{}-{i}", t.name()), t.name());
        }
    }
    all
}

/// Contenu A2 inventé : une fiche, 20 questions de révision et 15 de réserve par thème.
pub fn a2() -> String {
    let mut all = String::from("schema = 1\n");
    for t in Exam::A2.topics() {
        let t = t.name();
        all += &sheet(t);
        for i in 1..=35 {
            let pool = if i > 20 { "reserve" } else { "revision" };
            all += &question(&format!("{t}-{pool}-{i}"), t);
            all += &format!("pool = \"{pool}\"\n");
        }
    }
    all.replace("\"A1A3\"", "\"A2\"")
}
