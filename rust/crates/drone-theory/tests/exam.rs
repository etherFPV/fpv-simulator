mod common;
use common::{a1a3, a1a3_with, a2, a2_with, content};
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
            assert_eq!(of_topic().filter(|q| q.pool == Pool::Reserve).count(), 10);
        }
        let ids: BTreeSet<_> = list.iter().map(|q| &q.meta.id).collect();
        assert_eq!(ids.len(), 30);
        firsts.insert(list[0].meta.topic);
    }
    // Thèmes mêlés, pas posés par paquets.
    assert_eq!(firsts.len(), 3);
}

/// Noms des questions de l'examen en cours.
fn ids(course: &Course) -> BTreeSet<String> {
    let text = course.to_json();
    let running = &text[text.find("\"running\"").unwrap()..];
    let names = running.split("\"id\": \"").skip(1);
    names.map(|t| t[..t.find('"').unwrap()].into()).collect()
}

/// 100 questions par thème, dont 40 de réserve : dix examens, puis retour des plus anciennes.
#[test]
fn ten_exams_in_a_row_never_repeat_a_question_then_the_oldest_return() {
    let bank = read(&a2_with(60, 40));
    let mut c = Course::default();
    let (mut shown, mut copies) = (BTreeSet::new(), Vec::new());
    for n in 0..12 {
        let now = noon() + n as u64 * DAY;
        assert_eq!(c.new_exams(&bank, day(now)), 10_usize.saturating_sub(n));
        assert_eq!(c.fresh_exams(&bank, day(now)), 4_usize.saturating_sub(n));
        c.start(&bank, n as u64, now, day(now)).unwrap();
        let copy = ids(&c);
        assert_eq!(copy.len(), 30);
        if n < 10 {
            assert!(copy.is_disjoint(&shown), "examen {n}");
        } else {
            assert_eq!(copy, copies[n - 10], "examen {n}");
        }
        // Dès le cinquième, les questions étaient ouvertes à la révision.
        let seen = if n < 4 { 0 } else { 30 };
        assert_eq!(c.running().unwrap().seen(), seen);
        shown.extend(copy.iter().cloned());
        copies.push(copy);
        fill(&mut c, &bank, now, 0);
        assert_eq!(c.submit(&bank, day(now)).unwrap().attempt.seen(), seen);
    }
}

/// `name` : ces questions deviennent des variantes l'une de l'autre.
fn related(text: &str, name: &str, ids: impl IntoIterator<Item = String>) -> String {
    ids.into_iter().fold(text.into(), |text, id| {
        let line = format!("id = \"{id}\"\n");
        assert!(text.contains(&line), "{id}");
        text.replacen(&line, &format!("{line}family = \"{name}\"\n"), 1)
    })
}

/// Trois variantes en réserve pour trois examens : il en faut une dans chacun, jamais deux.
#[test]
fn two_variants_never_meet_and_no_promised_exam_is_lost() {
    let text = related(
        &a2(),
        "trois",
        (21..=23).map(|i| format!("performances-reserve-{i}")),
    );
    let text = related(
        &text,
        "deux",
        (1..=2).map(|i| format!("performances-revision-{i}")),
    );
    let bank = read(&text);
    for seed in 0..50 {
        let mut c = Course::default();
        let mut shown = BTreeSet::new();
        for n in 0..8 {
            let today = day(noon());
            assert_eq!(c.new_exams(&bank, today), 5_usize.saturating_sub(n));
            assert_eq!(c.fresh_exams(&bank, today), 3_usize.saturating_sub(n));
            c.start(&bank, seed + 100 * n as u64, noon(), today)
                .unwrap();
            let list = c.running().unwrap().questions(&bank).unwrap();
            for family in ["trois", "deux"] {
                let of = list.iter().filter(|q| q.family.as_deref() == Some(family));
                assert!(of.count() < 2, "{family}, tirage {seed}, examen {n}");
            }
            let copy = ids(&c);
            assert!(n >= 5 || copy.is_disjoint(&shown), "tirage {seed}, {n}");
            shown.extend(copy);
            c.submit(&bank, today).unwrap();
        }
    }
}

/// Trois familles ont une question en réserve et trois en révision. Le premier examen, de réserve
/// seule, doit prendre les trois : sinon il manque une question au troisième.
#[test]
fn a_family_in_both_pools_never_meets_itself_and_no_promised_exam_is_lost() {
    let mut text = a2_with(21, 12);
    for f in 0..3 {
        let open = (1..=3).map(|i| format!("performances-revision-{}", 3 * f + i));
        let all = open.chain([format!("performances-reserve-{}", 22 + f)]);
        text = related(&text, &format!("f{f}"), all);
    }
    let (bank, today) = (read(&text), day(noon()));
    for seed in 0..50 {
        let (mut c, mut shown) = (Course::default(), BTreeSet::new());
        for n in 0..5 {
            assert_eq!(
                c.new_exams(&bank, today),
                3_usize.saturating_sub(n),
                "{seed}"
            );
            assert_eq!(c.fresh_exams(&bank, today), 1_usize.saturating_sub(n));
            c.start(&bank, seed + 100 * n as u64, noon(), today)
                .unwrap();
            assert_eq!(c.running().unwrap().seen() == 0, n == 0);
            let list = c.running().unwrap().questions(&bank).unwrap();
            let families: Vec<_> = list.iter().filter_map(|q| q.family.as_ref()).collect();
            let different: BTreeSet<_> = families.iter().collect();
            assert_eq!(families.len(), different.len(), "tirage {seed}, examen {n}");
            let copy = ids(&c);
            assert!(n >= 3 || copy.is_disjoint(&shown), "tirage {seed}, {n}");
            shown.extend(copy);
            c.submit(&bank, today).unwrap();
        }
    }
}

/// Quinze de réserve et quinze de révision par thème : trois examens nouveaux, dont un mêlé.
#[test]
fn an_exam_mixing_reserve_and_review_is_still_new() {
    let bank = read(&a2_with(15, 15));
    let c = Course::default();
    assert_eq!(c.new_exams(&bank, day(noon())), 3);
    assert_eq!(c.fresh_exams(&bank, day(noon())), 1);
}

/// 30 questions de réserve, mais 12 variantes d'une seule : deux examens, pas trois.
#[test]
fn variants_do_not_swell_the_number_of_new_exams() {
    let same = (21..=32).map(|i| format!("performances-reserve-{i}"));
    let bank = read(&related(&a2(), "douze", same));
    let c = Course::default();
    assert_eq!(c.fresh_exams(&bank, day(noon())), 2);
    assert_eq!(c.new_exams(&bank, day(noon())), 4);
}

/// Vingt variantes d'une seule question ne comptent qu'une fois.
#[test]
fn variants_count_once_to_open_the_exam() {
    let all = (1..=20).map(|i| format!("performances-revision-{i}"));
    let text = related(&a2_with(20, 9), "une", all);
    let start = |text: &str| Course::default().start(&read(text), 1, noon(), day(noon()));
    assert_eq!(start(&text), Ok(()));
    let text = text.replacen("id = \"performances-reserve-29\"", "id = \"autre\"", 1);
    let text = related(
        &text,
        "deux",
        ["autre".into(), "performances-reserve-28".into()],
    );
    assert_eq!(start(&text), Err(Closed::TooFew(Topic::Performances, 9)));
}

/// L'ordre des choix change d'un examen à l'autre, mais ni après un arrêt, ni à la correction.
#[test]
fn choices_are_mixed_at_each_exam_and_kept_after_a_stop() {
    let bank = read(&a2_with(0, 10));
    let mut places: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut c = Course::default();
    for n in 0..30 {
        c.start(&bank, n, noon(), day(noon())).unwrap();
        c = Course::from_json(&c.to_json()).unwrap();
        let running = c.running().unwrap();
        for q in running.questions(&bank).unwrap() {
            let right = draw(q, running.seed()).right();
            places.entry(q.meta.id.clone()).or_default().insert(right);
        }
        fill(&mut c, &bank, noon(), 0);
        c = Course::from_json(&c.to_json()).unwrap();
        assert_eq!(c.submit(&bank, day(noon())).unwrap().attempt.right(), 30);
    }
    assert!(places.values().all(|p| p.len() == 3), "{places:?}");
}

/// Même abandonné et annulé, un examen a montré ses questions.
#[test]
fn an_exam_never_finished_uses_its_new_questions() {
    let bank = bank();
    let mut c = Course::default();
    c.start(&bank, 1, noon(), day(noon())).unwrap();
    assert_eq!(c.fresh_exams(&bank, day(noon())), 2);
    // Une question corrigée pendant l'examen : la copie n'a plus de sens.
    let changed = read(&a2().replace("version = 1\n", "version = 2\n"));
    assert!(c.submit(&changed, day(noon())).is_none());
    assert!(c.running().is_none() && c.exams().is_empty());
    assert_eq!(c.fresh_exams(&bank, day(noon())), 2);
    // Neuves nulle part ailleurs : les trente se revoient aussitôt.
    let review = changed.review(&c.progress, day(noon()), 1, None);
    let shown = review.iter().filter(|q| q.pool == Pool::Reserve);
    assert_eq!((review.len(), shown.count()), (90, 30));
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
    assert_eq!(next.len(), 90);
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
        for q in &mut parts[1..=50 - left] {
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
    assert_eq!(state(&[(0, 4), (1, 4), (2, 9), (3, 9)], 3), Exhausted);
    assert_eq!(state(&[(0, 4), (1, 4)], 14), Ready);
    assert_eq!(state(&[(0, 4), (1, 4)], 15), NotYet);
    // Horloge reculée après les examens, ou entre les deux.
    assert_eq!(state(&[(0, 4), (5, 4)], 4), WrongClock);
    assert_eq!(state(&[(5, 4), (0, 4)], 6), WrongClock);
    // Troisième examen : encore trente questions jamais vues. Le quatrième ne prouve plus rien,
    // même sans faute.
    assert_eq!(state(&[(0, 9), (1, 4), (2, 4)], 2), Ready);
    assert_eq!(state(&[(0, 9), (1, 9), (2, 4)], 2), Exhausted);
    assert_eq!(state(&[(0, 9), (1, 9), (2, 4), (3, 0)], 3), Exhausted);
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
        text.replacen("\"fresh\": 10", "\"fresh\": 11", 1),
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

/// A1/A3 : 50 questions par thème, dix examens de 40 au moins, puis les plus anciennes.
#[test]
fn ten_a1a3_exams_in_a_row_never_repeat_a_question() {
    let bank = read(&a1a3_with(50));
    let (mut c, today) = (Course::default(), day(noon()));
    let (mut shown, mut first) = (BTreeSet::new(), BTreeSet::new());
    for n in 0..11 {
        assert_eq!(c.new_exams(&bank, today), 10_usize.saturating_sub(n));
        assert_eq!(c.fresh_exams(&bank, today), 0);
        c.start(&bank, n as u64, noon(), today).unwrap();
        let copy = ids(&c);
        assert_eq!(copy.len(), 40);
        let again = copy.intersection(&shown).count();
        // Quatre thèmes ont tout posé : leurs vingt questions reviennent, les plus anciennes.
        assert_eq!(again, if n < 10 { 0 } else { 20 }, "examen {n}");
        assert!(copy.intersection(&shown).all(|id| first.contains(id)));
        assert_eq!(c.submit(&bank, today).unwrap().attempt.seen(), again);
        if n == 0 {
            first = copy.clone();
        }
        shown.extend(copy);
    }
}
