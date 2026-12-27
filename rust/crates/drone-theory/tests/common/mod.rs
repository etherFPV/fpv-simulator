//! Contenu inventé : aucune vraie règle ici.
use drone_theory::Topic;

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

/// Une fiche et trois questions par thème.
pub fn content() -> String {
    let mut all = String::from("schema = 1\n");
    for t in Topic::ALL {
        all += &sheet(t.name());
        for i in 1..=3 {
            all += &question(&format!("{}-{i}", t.name()), t.name());
        }
    }
    all
}
