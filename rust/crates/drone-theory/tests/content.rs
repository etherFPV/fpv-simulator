mod common;
use common::{a2, content, question};
use drone_theory::{Bank, Exam, Pool};

fn load(text: &str) -> Result<Bank, String> {
    Bank::from_toml([("essai.toml", text)]).map_err(|e| e.to_string())
}

#[test]
fn a_full_content_is_read_whatever_the_number_of_files() {
    let bank = load(&content()).unwrap();
    assert_eq!(bank.questions().len(), 27);
    for &t in Exam::A1A3.topics() {
        assert_eq!(bank.sheet(t).title, format!("Fiche {}", t.name()));
    }
    let extra = format!("schema = 1\n{}", question("en-plus", "surete"));
    let all = content();
    let two = Bank::from_toml([("a.toml", all.as_str()), ("b.toml", &extra)]).unwrap();
    assert_eq!(two.questions().len(), 28);
}

/// Chaque faute est refusée, et le message nomme l'élément.
#[test]
fn a_wrong_file_is_refused() {
    let long = format!("text = \"{}\"", "mot ".repeat(301));
    let sheet = "text = \"Texte inventé sur vie-privee.\"";
    let cases = [
        ("schema = 1", "schema = 2", ""),
        ("objective =", "objectif =", "securite-1"),
        (
            "status = \"draft\"",
            "status = \"valide\"",
            "fiche-securite",
        ),
        (
            "source_url = \"https://example.org/essai\"",
            "",
            "fiche-securite",
        ),
        (
            "source_title = \"Règlement de la planète Essai\"",
            "source_title = \" \"",
            "fiche-securite",
        ),
        ("https://example.org", "javascript:", "fiche-securite"),
        ("answer = 1", "answer = 3", "securite-1"),
        ("answer = 1", "answer = 0", "securite-1"),
        ("answer = 1", "answer = -1", "securite-1"),
        ("\"faux un\"", "\"juste\"", "securite-1"),
        ("\"faux un\", ", "", "securite-1"),
        ("raison de faux deux", "", "securite-1"),
        ("id = \"securite-2\"", "id = \"securite-1\"", "securite-1"),
        ("id = \"securite-2\"", "id = \"Sécurité\"", "Sécurité"),
        ("topic = \"vie-privee\"", "topic = \"surete\"", ""),
        // Thème de l'A2 en A1/A3, réserve sans examen blanc.
        (
            "topic = \"securite\"",
            "topic = \"meteorologie\"",
            "fiche-securite",
        ),
        (
            "objective = \"essai\"",
            "objective = \"essai\"\npool = \"reserve\"",
            "securite-1",
        ),
        // Vérifié avant l'édition de la source, plus de six mois, jour impossible.
        (
            "checked_on = 2020-02-29",
            "checked_on = 2019-12-31",
            "fiche-securite",
        ),
        (
            "expires_on = 2020-08-29",
            "expires_on = 2020-08-30",
            "fiche-securite",
        ),
        (
            "expires_on = 2020-08-29",
            "expires_on = 2020-02-28",
            "fiche-securite",
        ),
        (
            "expires_on = 2020-08-29",
            "expires_on = 2020-08-29T10:00:00",
            "fiche-securite",
        ),
        (sheet, long.as_str(), "fiche-vie-privee"),
        (
            sheet,
            "text = \"![x](https://example.org/a.png)\"",
            "fiche-vie-privee",
        ),
        (sheet, "text = \"`rm`\"", "fiche-vie-privee"),
        (sheet, "text = \"<b>x</b>\"", "fiche-vie-privee"),
        (sheet, "text = \"\\u001b[2J\"", "fiche-vie-privee"),
    ];
    for (from, to, named) in cases {
        let text = content();
        assert!(text.contains(from), "{from}");
        let e = load(&text.replacen(from, to, 1)).err();
        let e = e.unwrap_or_else(|| panic!("accepté : {from} -> {to}"));
        assert!(e.contains("essai.toml") || named.is_empty(), "{e}");
        assert!(e.contains(named), "{from} -> {to} : {e}");
    }
    load("").unwrap_err();
    load("schema = 1").unwrap_err();
    let mixed = content().replacen(
        "exam = \"A1A3\"\ntopic = \"surete\"",
        "exam = \"A2\"\ntopic = \"risque-sol\"",
        1,
    );
    assert!(load(&mixed).unwrap_err().contains("fiche-surete"));
}

#[test]
fn an_a2_content_has_its_own_topics_and_a_reserve() {
    let bank = load(&a2()).unwrap();
    assert_eq!(bank.exam(), Exam::A2);
    let names: Vec<_> = Exam::A2.topics().iter().map(|t| t.name()).collect();
    assert_eq!(names, ["meteorologie", "performances", "risque-sol"]);
    let reserve = bank.questions().iter().filter(|q| q.pool == Pool::Reserve);
    assert_eq!((bank.questions().len(), reserve.count()), (105, 45));
    load(&a2().replacen("\"reserve\"", "\"secret\"", 1)).unwrap_err();
}

#[test]
fn a_check_older_than_its_source_is_refused() {
    let on = |checked| {
        content()
            .replace("2020-02-29", checked)
            .replace("2020-08-29", "2020-06-30")
    };
    load(&on("2020-01-01")).unwrap();
    load(&on("2019-12-31")).unwrap_err();
}

#[test]
fn six_months_from_the_end_of_a_long_month_stop_at_the_end_of_the_short_one() {
    let on = |last| {
        content()
            .replace("2020-02-29", "2020-08-31")
            .replace("2020-08-29", last)
    };
    load(&on("2021-02-28")).unwrap();
    load(&on("2021-03-01")).unwrap_err();
}

#[test]
fn the_oldest_check_and_the_first_expiry_are_given() {
    let text = content().replacen("checked_on = 2020-02-29", "checked_on = 2020-02-01", 1);
    let text = text.replacen("expires_on = 2020-08-29", "expires_on = 2020-07-15", 1);
    let bank = load(&text).unwrap();
    let checked = bank.in_use().map(|m| m.checked_on).min().unwrap();
    let expires = bank.in_use().map(|m| m.expires_on).min().unwrap();
    assert_eq!(checked.french(), "01/02/2020");
    assert_eq!(expires.to_string(), "2020-07-15");
    let q = &bank.questions()[0];
    assert!(!q.meta.expired("2020-08-29".parse().unwrap()));
    assert!(q.meta.expired("2020-08-30".parse().unwrap()));
}

#[test]
fn a_right_answer_longer_than_the_others_is_measured() {
    // « faux deux » compte 9 lettres ; un accent n'en compte qu'une.
    for (right, by) in [
        ("juste", None),
        ("éééééé là", None),
        ("ééééééé là", Some(11)),
        ("douze lettre", Some(33)),
    ] {
        let text = content().replace("\"juste\"", &format!("\"{right}\""));
        let bank = Bank::from_toml([("essai.toml", text.as_str())]).unwrap();
        assert_eq!(bank.questions()[0].longest_by(), by, "{right}");
    }
}

#[test]
fn a_programme_line_without_any_question_is_found() {
    let all = content();
    assert!(load(&all).unwrap().uncovered().is_empty());
    let missing = |text: String| load(&text).unwrap().uncovered();
    let lost = missing(all.replacen("\"e2vb\", ", "", 1));
    assert_eq!(lost, [("e2vb", "positionnement dégradé")]);
    // Une question retirée ne couvre plus rien.
    let (before, after) = all.split_once("[[question]]").unwrap();
    let after = after.replacen("\"draft\"", "\"withdrawn\"", 1);
    let withdrawn = format!("{before}[[question]]{after}");
    assert_eq!(missing(withdrawn).len(), 69);
    // Un repère inconnu, ou donné en A2.
    let wrong = all.replacen("\"e2vb\"", "\"e2vz\"", 1);
    assert!(load(&wrong).unwrap_err().contains("e2vz"));
    let line = "pool = \"reserve\"\n";
    load(&a2().replacen(line, &format!("{line}covers = [\"a1\"]\n"), 1)).unwrap_err();
}
