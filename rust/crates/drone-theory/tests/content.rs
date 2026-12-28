mod common;
use common::{a2, content, question};
use drone_theory::{Bank, Date, Exam, Pool, Topic};

fn load(text: &str) -> Result<Bank, String> {
    Bank::from_toml([("essai.toml", text)]).map_err(|e| e.to_string())
}

#[test]
fn a_full_content_is_read_whatever_the_number_of_files() {
    let bank = load(&content()).unwrap();
    assert_eq!(bank.questions().len(), 27);
    for &t in Exam::A1A3.topics() {
        let titles: Vec<_> = bank.sheets(t).map(|s| s.title.as_str()).collect();
        assert_eq!(titles, [format!("Fiche {}", t.name())]);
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
        ("\"un faux\"", "\"juste\"", "securite-1"),
        ("\"un faux\", ", "", "securite-1"),
        ("raison de deux faux", "", "securite-1"),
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
    assert_eq!((bank.questions().len(), reserve.count()), (150, 90));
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
    // « deux faux » compte 9 lettres ; un accent n'en compte qu'une.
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
fn a_programme_line_without_any_question_in_date_is_found() {
    let today: Date = "2020-05-01".parse().unwrap();
    for (all, code, lines) in [(content(), "e2vb", 69), (a2(), "b1iC", 23)] {
        let missing = |text: String| load(&text).unwrap().uncovered(today);
        assert!(missing(all.clone()).is_empty());
        let lost = missing(all.replacen(&format!("\"{code}\", "), "", 1));
        assert_eq!(lost.iter().map(|l| l.0).collect::<Vec<_>>(), [code]);
        // Une question retirée, ou expirée, ne couvre plus rien.
        let (before, after) = all.split_once("[[question]]").unwrap();
        for (old, new) in [("\"draft\"", "\"withdrawn\""), ("2020-08-29", "2020-04-30")] {
            let after = after.replacen(old, new, 1);
            assert_eq!(missing(format!("{before}[[question]]{after}")).len(), lines);
        }
        // Un repère inconnu, ou celui de l'autre examen.
        for wrong in ["zz", if code == "e2vb" { "b1iC" } else { "e2vb" }] {
            let text = all.replacen(&format!("\"{code}\""), &format!("\"{wrong}\""), 1);
            assert!(load(&text).unwrap_err().contains(wrong));
        }
    }
}

#[test]
fn a_topic_may_have_several_sheets_but_not_none() {
    let more = content() + &common::sheet("surete").replacen("fiche-surete", "fiche-surete-2", 1);
    let bank = load(&more).unwrap();
    assert_eq!(bank.sheets(Topic::Surete).count(), 2);
    let sheet = common::sheet("surete");
    assert!(content().contains(&sheet));
    assert!(
        load(&content().replacen(&sheet, "", 1))
            .unwrap_err()
            .contains("surete")
    );
}

#[test]
fn a_family_stays_in_one_topic() {
    let pair = |a: &str, b: &str| {
        let name = |text: String, id: &str| {
            let line = format!("id = \"{id}\"\n");
            assert!(text.contains(&line), "{id}");
            text.replacen(&line, &format!("{line}family = \"f\"\n"), 1)
        };
        load(&name(name(a2(), a), b)).map(|_| ())
    };
    pair("performances-reserve-21", "performances-reserve-22").unwrap();
    pair("performances-reserve-21", "performances-revision-1").unwrap();
    let why = pair("performances-reserve-21", "risque-sol-reserve-21").unwrap_err();
    assert!(why.contains("famille f dans deux thèmes"), "{why}");
}

#[test]
fn a_right_answer_apart_from_two_alike_is_seen() {
    for (choices, alone) in [
        (["Oui, un", "Non", "Oui, deux"], Some(true)),
        (["Oui, un", "oui", "Non"], Some(false)),
        (["L'aile", "L'avion", "Le nez"], Some(false)),
        (["Un", "Deux", "Trois"], None),
        (["Un a", "Un b", "Un c"], None),
    ] {
        let text = content().replace(
            "[\"un faux\", \"juste\", \"deux faux\"]",
            &format!("{choices:?}"),
        );
        let bank = load(&text).unwrap();
        assert_eq!(bank.questions()[0].stands_alone(), alone, "{choices:?}");
    }
}

/// Le passage est le paragraphe qui commence par ce titre ; sans titre, le premier.
#[test]
fn a_passage_is_a_paragraph_of_a_sheet_of_the_same_topic() {
    let text = "Texte inventé sur surete.";
    let sheet = content().replacen(text, "Début.\\n\\nTitre\\n- un\\n- deux\\n\\nFin.", 1);
    let link = |family: &str, sheet: &str, heading: &str| {
        format!("[[passage]]\nfamily = \"{family}\"\nsheet = \"fiche-{sheet}\"\n{heading}")
    };
    let bank = |links: &str| load(&format!("{sheet}{links}"));
    let found = |links: &str| {
        let bank = bank(links).unwrap();
        let q = bank.questions().iter().find(|q| q.meta.id == "surete-2");
        bank.passage(q.unwrap()).unwrap().1.to_owned()
    };
    assert_eq!(found(&link("surete-2", "surete", "")), "Début.");
    let titled = link("surete-2", "surete", "heading = \"Titre\"\n");
    assert_eq!(found(&titled), "Titre\n- un\n- deux");
    for (wrong, why) in [
        (
            link("surete-2", "surete", "heading = \"- un\"\n"),
            "titre absent",
        ),
        (link("surete-2", "securite", ""), "fiche absente"),
        (link("personne", "surete", ""), "aucune question"),
        (titled.clone() + &titled, "deux fois"),
    ] {
        let e = bank(&wrong).map(|_| ()).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}
