mod common;
use common::{a1a3, a2, content};
use drone_theory::{
    Bank, Closed, Course, Date, Exam, Pool, Question, Readiness, Report, Topic, draw,
};
use std::collections::{BTreeMap, BTreeSet};

const DAY: u64 = 86_400;
const EXAM_SECONDS: u64 = 3600;

fn read(text: &str) -> Bank {
    Bank::from_toml([("essai.toml", text)]).unwrap()
}

fn bank() -> Bank {
    read(&a2())
}

fn reviewed() -> Bank {
    read(&a2().replace("\"draft\"", "\"valid\""))
}

/// 1er mai 2020 à midi, entre la vérification et l'expiration du contenu d'essai.
fn noon() -> u64 {
    let days = (0..).find(|d| Date::from_unix_seconds(d * DAY).to_string() == "2020-05-01");
    days.unwrap() * DAY + DAY / 2
}

fn day(now: u64) -> Date {
    Date::from_unix_seconds(now)
}

/// Répond aux questions de l'examen en cours ; `wrong` erreurs, dans les thèmes tour à tour.
fn fill(course: &mut Course, bank: &Bank, now: u64, wrong: usize) {
    let running = course.running().unwrap();
    let seed = running.seed();
    let list = running.questions(bank).unwrap();
    let topics = bank.exam().topics();
    let mut left: BTreeMap<Topic, usize> = BTreeMap::new();
    for i in 0..wrong {
        *left.entry(topics[i % topics.len()]).or_default() += 1;
    }
    for (n, q) in list.into_iter().enumerate() {
        let right = draw(q, seed).right();
        let miss = left.get_mut(&q.meta.topic).filter(|n| **n > 0);
        let shown = match miss {
            Some(n) => {
                *n -= 1;
                (right + 1) % 3
            }
            None => right,
        };
        assert!(course.choose(n, shown, now));
    }
}

fn sit<'a>(course: &mut Course, bank: &'a Bank, now: u64, wrong: usize) -> Report<'a> {
    course.start(bank, now, now, day(now)).unwrap();
    fill(course, bank, now, wrong);
    course.submit(bank, day(now)).unwrap()
}

#[test]
fn twenty_three_right_answers_pass_and_twenty_two_fail() {
    let bank = bank();
    for (wrong, passed) in [(0, true), (7, true), (8, false), (30, false)] {
        let mut c = Course::default();
        let report = sit(&mut c, &bank, noon(), wrong);
        assert_eq!(report.attempt.right(), 30 - wrong);
        assert_eq!(report.attempt.passed(), passed, "{wrong} erreurs");
        assert_eq!(report.missed.len(), wrong);
        let by_topic: usize = report.attempt.topics().map(|(_, n)| n).sum();
        assert_eq!(by_topic, 30 - wrong);
        assert_eq!(c.exams(), [report.attempt]);
    }
    assert_eq!(Exam::A2.pass(), 23);
}

#[test]
fn a_thousand_exams_have_ten_different_questions_per_topic() {
    let bank = bank();
    let mut firsts = BTreeSet::new();
    for seed in 0..1000 {
        let mut c = Course::default();
        c.start(&bank, seed, noon(), day(noon())).unwrap();
        let list = c.running().unwrap().questions(&bank).unwrap();
        for t in Exam::A2.topics() {
            let of_topic = || list.iter().filter(|q| q.meta.topic == *t);
            assert_eq!(of_topic().count(), 10);
            assert_eq!(of_topic().filter(|q| q.pool == Pool::Reserve).count(), 3);
        }
        let ids: BTreeSet<_> = list.iter().map(|q| &q.meta.id).collect();
        assert_eq!(ids.len(), 30);
        firsts.insert(list[0].meta.topic);
    }
    // Thèmes mêlés, pas posés par paquets.
    assert_eq!(firsts.len(), 3);
}

#[test]
fn five_exams_have_nine_new_questions_each_and_the_sixth_has_none() {
    let bank = bank();
    let mut c = Course::default();
    let mut shown = BTreeSet::new();
    for n in 0..6 {
        let now = noon() + n * DAY;
        assert_eq!(
            c.fresh_exams(&bank, day(now)),
            5_usize.saturating_sub(n as usize)
        );
        c.start(&bank, n, now, day(now)).unwrap();
        let list = c.running().unwrap().questions(&bank).unwrap();
        let reserve = list.iter().filter(|q| q.pool == Pool::Reserve);
        let new = reserve.filter(|q| shown.insert(q.meta.id.clone())).count();
        assert_eq!(new, if n < 5 { 9 } else { 0 });
        fill(&mut c, &bank, now, 0);
        let report = c.submit(&bank, day(now)).unwrap();
        assert_eq!(report.attempt.fresh(), new);
    }
}

/// Même abandonné et annulé, un examen a montré ses questions.
#[test]
fn an_exam_never_finished_uses_its_new_questions() {
    let bank = bank();
    let mut c = Course::default();
    c.start(&bank, 1, noon(), day(noon())).unwrap();
    assert_eq!(c.fresh_exams(&bank, day(noon())), 4);
    // Une question corrigée pendant l'examen : la copie n'a plus de sens.
    let changed = read(&a2().replace("version = 1\n", "version = 2\n"));
    assert!(c.submit(&changed, day(noon())).is_none());
    assert!(c.running().is_none() && c.exams().is_empty());
    assert_eq!(c.fresh_exams(&bank, day(noon())), 4);
    // Neuves nulle part ailleurs : les neuf se revoient aussitôt.
    let review = changed.review(&c.progress, day(noon()), 1, None);
    let shown = review.iter().filter(|q| q.pool == Pool::Reserve);
    assert_eq!((review.len(), shown.count()), (69, 9));
}

#[test]
fn a_reserve_question_waits_for_an_exam_then_joins_the_review() {
    let bank = bank();
    let mut c = Course::default();
    let today = day(noon());
    let reserve = |list: Vec<&Question>| {
        let list = list.into_iter().filter(|q| q.pool == Pool::Reserve);
        list.map(|q| q.meta.id.clone()).collect::<BTreeSet<_>>()
    };
    assert_eq!(bank.review(&c.progress, today, 1, None).len(), 60);
    for seed in 0..100 {
        assert!(reserve(bank.diagnostic(seed)).is_empty());
    }
    c.start(&bank, 4, noon(), day(noon())).unwrap();
    let shown = reserve(c.running().unwrap().questions(&bank).unwrap());
    // Pas avant la fin : la révision donnerait la réponse pendant l'examen.
    assert!(reserve(bank.review(&c.progress, today, 1, None)).is_empty());
    let report = c.submit(&bank, today).unwrap();
    assert_eq!(report.missed.len(), 30);
    let next = bank.review(&c.progress, today.plus_days(1), 1, None);
    assert_eq!(next.len(), 69);
    assert_eq!(reserve(next[..30].to_vec()), shown);
}

#[test]
fn a_late_answer_is_refused_and_the_copy_keeps_the_others() {
    let bank = bank();
    let mut c = Course::default();
    let start = noon();
    c.start(&bank, 3, start, day(start)).unwrap();
    let running = c.running().unwrap();
    let list = running.questions(&bank).unwrap();
    let right: Vec<_> = list
        .iter()
        .map(|q| draw(q, running.seed()).right())
        .collect();
    assert!(c.choose(0, right[0], start + 10));
    assert!(c.choose(1, right[1], start + EXAM_SECONDS - 1));
    assert_eq!(c.tick(start + EXAM_SECONDS - 1), Some(1));
    assert!(!c.choose(2, right[2], start + EXAM_SECONDS));
    assert_eq!(c.tick(start + EXAM_SECONDS), Some(0));
    let report = c.submit(&bank, day(start)).unwrap();
    assert_eq!(report.attempt.right(), 2);
    let empty = report.missed.iter().filter(|(_, shown)| shown.is_none());
    assert_eq!(empty.count(), 28);
}

/// Arrêt brutal : relu depuis le disque, l'examen garde ses réponses et son temps continue.
#[test]
fn a_stopped_exam_goes_on_where_it_was_and_its_time_too() {
    let bank = bank();
    let mut c = Course::default();
    c.start(&bank, 3, noon(), day(noon())).unwrap();
    assert!(c.choose(4, 2, noon() + 60));
    let mut again = Course::from_json(&c.to_json()).unwrap();
    assert_eq!(again, c);
    // Recommencer ne tire pas un autre examen.
    again
        .start(&bank, 99, noon() + 600, day(noon() + 600))
        .unwrap();
    assert_eq!(again.running().unwrap().answers().nth(4), Some(Some(2)));
    assert_eq!(again.running().unwrap().seed(), 3);
    assert_eq!(again.tick(noon() + 600), Some(EXAM_SECONDS - 600));
}

#[test]
fn a_clock_set_back_gives_no_time_back() {
    let bank = bank();
    let mut c = Course::default();
    c.start(&bank, 3, noon(), day(noon())).unwrap();
    assert_eq!(c.tick(noon() + 3000), Some(600));
    assert_eq!(c.tick(noon() - 365 * DAY), Some(600));
    assert_eq!(c.tick(noon() - 365 * DAY + 100), Some(500));
    assert!(!c.choose(0, 0, noon() - 365 * DAY + 600));
}

#[test]
fn a_closed_exam_says_why() {
    let start = |text: &str, now| Course::default().start(&read(text), 1, now, day(now));
    let all = a2();
    // Trois questions par thème : un examen A1/A3 en demande cinq en sécurité.
    let few = Closed::TooFew(Topic::Securite, 3);
    assert_eq!(start(&content(), noon()), Err(few));
    // Avant la vérification du contenu, puis après son dernier jour.
    assert_eq!(start(&all, noon() - 100 * DAY), Err(Closed::WrongClock));
    let late = Closed::TooFew(Topic::Meteorologie, 0);
    assert_eq!(start(&all, noon() + 200 * DAY), Err(late));
    // 9 questions, puis 10, en météorologie : les autres sont retirées.
    for left in [9, 10] {
        let mut parts = all
            .split("[[question]]")
            .map(str::to_owned)
            .collect::<Vec<_>>();
        for q in &mut parts[1..=35 - left] {
            *q = q.replace("\"draft\"", "\"withdrawn\"");
        }
        let few = Closed::TooFew(Topic::Meteorologie, left);
        let want = if left < 10 { Err(few) } else { Ok(()) };
        assert_eq!(start(&parts.join("[[question]]"), noon()), want);
    }
}

/// Chaque condition du critère, ôtée une par une.
#[test]
fn ready_needs_two_good_recent_exams_on_two_days() {
    let bank = reviewed();
    // Pour chaque examen : jour, erreurs. Puis le jour où on regarde.
    let state = |exams: &[(u64, usize)], today: u64| {
        let mut c = Course::default();
        for (n, (d, wrong)) in exams.iter().enumerate() {
            sit(&mut c, &bank, noon() + d * DAY + n as u64, *wrong);
        }
        c.readiness(&bank, day(noon() + today * DAY))
    };
    use Readiness::{Exhausted, NotYet, Ready, WrongClock};
    assert_eq!(state(&[], 0), NotYet);
    assert_eq!(state(&[(0, 4)], 0), NotYet);
    assert_eq!(state(&[(0, 4), (1, 4)], 1), Ready);
    assert_eq!(state(&[(0, 4), (0, 4)], 1), NotYet);
    assert_eq!(state(&[(0, 5), (1, 4)], 1), NotYet);
    assert_eq!(state(&[(0, 4), (1, 9), (2, 4)], 2), Ready);
    assert_eq!(state(&[(0, 4), (1, 4), (2, 9), (3, 9)], 3), NotYet);
    assert_eq!(state(&[(0, 4), (1, 4)], 14), Ready);
    assert_eq!(state(&[(0, 4), (1, 4)], 15), NotYet);
    // Horloge reculée après les examens, ou entre les deux.
    assert_eq!(state(&[(0, 4), (5, 4)], 4), WrongClock);
    assert_eq!(state(&[(5, 4), (0, 4)], 6), WrongClock);
    // Cinquième examen : encore neuf questions neuves ; le sixième ne compte plus.
    let bad = [(0, 9), (1, 9), (2, 9)];
    let with = |more: &[(u64, usize)]| [&bad[..], more].concat();
    assert_eq!(state(&with(&[(3, 4), (4, 4)]), 4), Ready);
    assert_eq!(state(&with(&[(3, 9), (4, 4)]), 4), Exhausted);
    assert_eq!(state(&with(&[(3, 9), (4, 4), (5, 0)]), 5), Exhausted);
}

#[test]
fn ready_needs_seven_right_answers_in_every_topic() {
    let bank = reviewed();
    for (misses, want) in [(3, Readiness::Ready), (4, Readiness::NotYet)] {
        let mut c = Course::default();
        for d in 0..2 {
            let now = noon() + d * DAY;
            c.start(&bank, d, now, day(now)).unwrap();
            let running = c.running().unwrap();
            let (seed, mut left) = (running.seed(), misses);
            for (n, q) in running.questions(&bank).unwrap().into_iter().enumerate() {
                let miss = q.meta.topic == Topic::Performances && left > 0;
                left -= usize::from(miss);
                let shown = (draw(q, seed).right() + usize::from(miss)) % 3;
                assert!(c.choose(n, shown, now));
            }
            let report = c.submit(&bank, day(now)).unwrap();
            assert_eq!(report.attempt.right(), 30 - misses);
        }
        assert_eq!(c.readiness(&bank, day(noon() + DAY)), want);
    }
}

/// Une relecture faite après coup ne valide pas les examens passés sur un brouillon.
#[test]
fn drafts_keep_the_indicator_closed() {
    let (drafts, reviewed) = (bank(), reviewed());
    let mut c = Course::default();
    sit(&mut c, &drafts, noon(), 0);
    sit(&mut c, &drafts, noon() + DAY, 0);
    let today = day(noon() + DAY);
    assert_eq!(c.readiness(&drafts, today), Readiness::Unreviewed);
    assert_eq!(c.readiness(&reviewed, today), Readiness::NotYet);
    // Un seul brouillon suffit.
    let one = read(
        &a2()
            .replace("\"draft\"", "\"valid\"")
            .replacen("\"valid\"", "\"draft\"", 1),
    );
    assert_eq!(c.readiness(&one, today), Readiness::Unreviewed);
}

#[test]
fn a_damaged_course_is_refused() {
    let bank = bank();
    let mut c = Course::default();
    sit(&mut c, &bank, noon(), 5);
    c.start(&bank, 8, noon(), day(noon())).unwrap();
    let text = c.to_json();
    assert_eq!(Course::from_json(&text).unwrap(), c);
    let last = text.rfind("\"schema\": 1").unwrap();
    let nested = format!("{}\"schema\": 2{}", &text[..last], &text[last + 11..]);
    let first_asked = &text[text.find("\"questions\": [").unwrap() + 14..];
    let one = &first_asked[..first_asked.find('}').unwrap() + 2];
    for bad in [
        text.replacen("\"schema\": 1", "\"schema\": 2", 1),
        nested,
        text.replacen(one, "", 1),
        text.replacen("\"fresh\": 3", "\"fresh\": 11", 1),
        text.replacen("\"used\"", "\"passe\"", 1),
    ] {
        assert_ne!(bad, text);
        Course::from_json(&bad).unwrap_err();
    }
}

/// À Paris en hiver, 0 h 30 et 2 h sont le même jour, mais deux jours en temps universel.
#[test]
fn an_exam_belongs_to_the_local_day() {
    let bank = bank();
    let mut c = Course::default();
    let midnight = noon() + DAY / 2;
    let local = day(midnight);
    for now in [midnight - 1800, midnight + 3600] {
        c.start(&bank, now, now, local).unwrap();
        let report = c.submit(&bank, local).unwrap();
        assert_eq!(report.attempt.day(), local);
    }
}

#[test]
fn an_a1a3_exam_has_forty_questions_from_every_topic_and_no_time_limit() {
    let bank = read(&a1a3());
    let quotas = [5, 5, 5, 4, 5, 4, 4, 4, 4];
    for seed in 0..1000 {
        let mut c = Course::default();
        c.start(&bank, seed, noon(), day(noon())).unwrap();
        let list = c.running().unwrap().questions(&bank).unwrap();
        let topics = Exam::A1A3.topics().iter();
        let counts = topics.map(|t| list.iter().filter(|q| q.meta.topic == *t).count());
        assert!(counts.eq(quotas), "graine {seed}");
        let ids: BTreeSet<_> = list.iter().map(|q| &q.meta.id).collect();
        assert_eq!(ids.len(), 40);
    }
    for (wrong, passed) in [(10, true), (11, false)] {
        let mut c = Course::default();
        c.start(&bank, 1, noon(), day(noon())).unwrap();
        // Un mois plus tard, l'examen attend encore ses réponses.
        let later = noon() + 30 * DAY;
        assert_eq!(c.tick(later), None);
        fill(&mut c, &bank, later, wrong);
        let report = c.submit(&bank, day(later)).unwrap();
        assert_eq!(report.attempt.right(), 40 - wrong);
        assert_eq!(report.attempt.passed(), passed, "{wrong} erreurs");
        assert_eq!(Course::from_json(&c.to_json()).unwrap(), c);
    }
}

/// L'examen officiel est gratuit : un seul bon résultat, sur un contenu relu, suffit.
#[test]
fn an_a1a3_pupil_is_sent_to_the_official_exam_at_thirty_four() {
    let (drafts, reviewed) = (
        read(&a1a3()),
        read(&a1a3().replace("\"draft\"", "\"valid\"")),
    );
    let today = day(noon());
    for (wrong, want) in [(6, Readiness::Ready), (7, Readiness::NotYet)] {
        let mut c = Course::default();
        assert_eq!(c.readiness(&reviewed, today), Readiness::NotYet);
        sit(&mut c, &reviewed, noon(), wrong);
        assert_eq!(c.readiness(&reviewed, today), want, "{wrong} erreurs");
        assert_eq!(c.readiness(&drafts, today), Readiness::Unreviewed);
    }
    let mut c = Course::default();
    sit(&mut c, &drafts, noon(), 0);
    assert_eq!(c.readiness(&reviewed, today), Readiness::NotYet);
}
