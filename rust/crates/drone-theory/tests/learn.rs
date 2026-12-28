mod common;
use common::{a2, content};
use drone_theory::{Bank, Date, Exam, Level, Progress, Question, Topic, draw};
use std::collections::BTreeSet;

fn bank() -> Bank {
    Bank::from_toml([("essai.toml", content().as_str())]).unwrap()
}

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn ids(list: &[&Question]) -> Vec<String> {
    list.iter().map(|q| q.meta.id.clone()).collect()
}

#[test]
fn mixed_choices_keep_their_answer_and_their_reason() {
    let bank = bank();
    let q = &bank.questions()[0];
    let mut orders = BTreeSet::new();
    for seed in 0..1000 {
        let d = draw(q, seed);
        assert_eq!(d.choices(), draw(q, seed).choices());
        let mut right = 0;
        for (i, choice) in d.choices().into_iter().enumerate() {
            let why = d.why_wrong(i);
            if choice == "juste" {
                assert_eq!((why, d.right()), (None, i));
                right += 1;
            } else {
                assert_eq!(why, Some(format!("raison de {choice}").as_str()));
            }
        }
        assert_eq!(right, 1);
        orders.insert(d.choices().join("/"));
    }
    assert_eq!(orders.len(), 6);
}

#[test]
fn a_diagnostic_has_two_questions_per_topic_and_can_be_drawn_again() {
    let bank = bank();
    let first = ids(&bank.diagnostic(7));
    assert_eq!(first, ids(&bank.diagnostic(7)));
    assert_ne!(first, ids(&bank.diagnostic(8)));
    assert_eq!(first.iter().collect::<BTreeSet<_>>().len(), 18);
    for t in Exam::A1A3.topics() {
        let of_topic = first.iter().filter(|id| id.starts_with(t.name()));
        assert_eq!(of_topic.count(), 2);
    }
    // Quatre par thème en A2.
    let a2 = Bank::from_toml([("essai.toml", a2().as_str())]).unwrap();
    let list = a2.diagnostic(7);
    for t in Exam::A2.topics() {
        assert_eq!(list.iter().filter(|q| q.meta.topic == *t).count(), 4);
    }
    // Une question retirée n'est plus posée.
    let less = content().replacen(
        "status = \"draft\"\nobjective",
        "status = \"withdrawn\"\nobjective",
        1,
    );
    let less = Bank::from_toml([("essai.toml", less.as_str())]).unwrap();
    for seed in 0..50 {
        assert!(!ids(&less.diagnostic(seed)).contains(&"securite-1".into()));
    }
}

#[test]
fn a_topic_is_ranked_by_its_answers() {
    let got = [(0, 0), (0, 2), (1, 2), (2, 2)].map(|(right, asked)| Level::of(right, asked));
    assert_eq!(
        got,
        [
            Level::ToLearn,
            Level::ToLearn,
            Level::ToReview,
            Level::Known
        ]
    );
}

#[test]
fn a_right_answer_comes_back_later_and_later() {
    let bank = bank();
    let q = &bank.questions()[0];
    let mut p = Progress::default();
    let mut today = day("2026-12-27");
    for gap in [1, 3, 7, 14, 30, 30] {
        p.answer(q, true, today);
        assert_eq!(p.due(q), Some(today.plus_days(gap)));
        // Répéter le même jour n'éloigne pas l'échéance.
        p.answer(q, true, today);
        assert_eq!(p.due(q), Some(today.plus_days(gap)));
        today = today.plus_days(gap);
    }
    p.answer(q, false, today);
    assert_eq!(p.due(q), Some(today.plus_days(1)));
    today = today.plus_days(1);
    p.answer(q, true, today);
    assert_eq!(p.due(q), Some(today.plus_days(1)));
}

#[test]
fn a_missed_question_comes_first_until_two_right_answers() {
    let bank = bank();
    let mut p = Progress::default();
    let start = day("2026-12-27");
    for q in bank.questions() {
        p.answer(q, true, start);
    }
    let missed = &bank.questions()[13];
    p.answer(missed, false, start);
    let first = |p: &Progress, today| ids(&bank.review(p, today, 1, None))[0].clone();
    let mut today = start.plus_days(1);
    assert_eq!(first(&p, today), missed.meta.id);
    assert_eq!(bank.review(&p, today, 1, None).len(), 27);
    p.answer(missed, true, today);
    // Encore une : toujours devant celles dont l'échéance est plus ancienne.
    today = today.plus_days(1);
    assert_eq!(first(&p, today), missed.meta.id);
    p.answer(missed, true, today);
    today = today.plus_days(3);
    assert_ne!(first(&p, today), missed.meta.id);
}

#[test]
fn new_questions_start_with_the_weak_topics() {
    let bank = bank();
    let mut p = Progress::default();
    let today = day("2026-12-27");
    for q in bank
        .questions()
        .iter()
        .filter(|q| q.meta.id.ends_with("-1"))
    {
        p.answer(q, q.meta.topic != Topic::Assurance, today);
    }
    let next = bank.review(&p, today, 3, None);
    assert_eq!(next.len(), 18);
    assert!(next[..2].iter().all(|q| q.meta.topic == Topic::Assurance));
    let only = bank.review(&p, today, 3, Some(Topic::Surete));
    assert_eq!(only.len(), 2);
    assert!(only.iter().all(|q| q.meta.topic == Topic::Surete));
}

/// Le diagnostic ne montre pas la correction : la question ratée revient tout de suite.
#[test]
fn a_question_missed_in_the_diagnostic_is_due_the_same_day() {
    let bank = bank();
    let mut p = Progress::default();
    let today = day("2026-12-27");
    p.diagnose(&bank.questions()[4], false, today);
    p.diagnose(&bank.questions()[5], true, today);
    let next = ids(&bank.review(&p, today, 1, None));
    assert_eq!(next[0], bank.questions()[4].meta.id);
    assert!(!next.contains(&bank.questions()[5].meta.id));
}

/// Réponses datées dans le futur par une horloge fausse, puis remise à l'heure.
#[test]
fn a_question_dated_in_the_future_is_asked_now_and_the_others_keep_their_date() {
    let bank = bank();
    let (today, future) = (day("2026-12-27"), day("2027-12-27"));
    let (early, late) = bank.questions().split_at(25);
    for (right, gap) in [(true, 3), (false, 1)] {
        let mut p = Progress::default();
        early.iter().for_each(|q| p.answer(q, true, today));
        late.iter().for_each(|q| p.answer(q, true, future));
        let asked: BTreeSet<_> = ids(&bank.review(&p, today, 1, None)).into_iter().collect();
        assert_eq!(asked, late.iter().map(|q| q.meta.id.clone()).collect());
        late.iter().for_each(|q| p.answer(q, right, today));
        assert!(bank.review(&p, today, 1, None).is_empty());
        for q in late {
            assert_eq!(p.due(q), Some(today.plus_days(gap)));
        }
        for q in early {
            assert_eq!(p.due(q), Some(today.plus_days(1)));
        }
    }
}

#[test]
fn a_session_always_keeps_room_for_new_questions() {
    let bank = bank();
    let mut p = Progress::default();
    let today = day("2026-12-27");
    let new = |p: &Progress| {
        let list = bank.session(p, today.plus_days(1), 1, None);
        (
            list.len(),
            list.iter().filter(|q| p.due(q).is_none()).count(),
        )
    };
    assert_eq!(new(&p), (10, 10));
    for (n, q) in bank.questions().iter().enumerate() {
        let left = bank.questions().len() - n;
        // Places réservées aux nouvelles, ou laissées par les échues.
        assert_eq!(new(&p), (10, left.min(3.max(10_usize.saturating_sub(n)))));
        p.answer(q, true, today);
    }
    assert_eq!(new(&p), (10, 0));
}

#[test]
fn a_withdrawn_question_sets_no_date() {
    let text = content().replacen("\"draft\"\nobjective", "\"withdrawn\"\nobjective", 1);
    let bank = Bank::from_toml([("essai.toml", text.as_str())]).unwrap();
    let mut p = Progress::default();
    let today = day("2026-12-27");
    p.answer(&bank.questions()[0], true, today);
    assert_eq!(bank.next_review(&p, None), None);
    p.answer(&bank.questions()[1], true, today.plus_days(5));
    assert_eq!(bank.next_review(&p, None), Some(today.plus_days(6)));
}

#[test]
fn a_corrected_question_is_new_again() {
    let old = bank();
    let mut p = Progress::default();
    let today = day("2026-12-27");
    p.answer(&old.questions()[0], true, today);
    let text = content().replacen("version = 1\n", "version = 2\n", 2);
    let new = Bank::from_toml([("essai.toml", text.as_str())]).unwrap();
    assert_eq!(new.questions()[0].meta.version, 2);
    assert_eq!(p.due(&new.questions()[0]), None);
    assert_eq!(new.review(&p, today, 1, None).len(), 27);
}

#[test]
fn progress_is_read_back_and_a_damaged_one_is_refused() {
    let bank = bank();
    let mut p = Progress::default();
    p.answer(&bank.questions()[0], false, day("2026-12-27"));
    let text = p.to_json();
    assert_eq!(Progress::from_json(&text).unwrap(), p);
    for (from, to) in [
        ("2026-12-27", "2026-02-30"),
        ("\"step\": 0", "\"step\": 9"),
        ("\"schema\": 1", "\"schema\": 2"),
        ("\"step\"", "\"pas\""),
    ] {
        assert!(text.contains(from), "{from} : {text}");
        Progress::from_json(&text.replacen(from, to, 1)).unwrap_err();
    }
}

/// Fichier écrit par la version précédente, avant l'A2 : lu, puis réécrit à l'identique.
#[test]
fn an_older_a1a3_progress_is_kept_as_it_is() {
    let old = r#"{
  "schema": 1,
  "questions": {
    "securite-1": {
      "version": 1,
      "step": 2,
      "due": "2026-12-30",
      "last": "2026-12-27",
      "right": true,
      "to_confirm": 0
    }
  }
}"#;
    let p = Progress::from_json(old).unwrap();
    assert_eq!(p.due(&bank().questions()[0]), Some(day("2026-12-30")));
    assert_eq!(p.to_json(), old);
}
