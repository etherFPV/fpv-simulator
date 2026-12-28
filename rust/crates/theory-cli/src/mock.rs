//! Examen blanc dans le terminal : ni aide, ni correction avant la fin.
use crate::student::Student;
use crate::{NO_TITLE, Result, local_day, prefix, source};
use drone_theory::{Attempt, Bank, Closed, Course, Date, Exam, Question, Readiness, Report, draw};
use std::io::{BufRead, stdin};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LETTERS: [&str; 4] = ["A", "B", "C", "D"];

/// Règlement et guide DSAC : 40 questions. Page de formation de la DGAC : 30, sans limite de temps.
const FORMAT_A1A3: &str = "\
Durée non limitée. Le règlement (UE) 2019/947 et le guide DSAC demandent 40 questions, mais une page
de la DGAC en annonce 30 (textes lus le 28/12/2026) : l'examen réel peut différer.
Toutes les questions sont ouvertes à la révision : une bonne note ici ne prouve pas que vous
réussirez l'examen réel.";

/// Heure qui ne recule pas pendant l'examen, et qui compte aussi la mise en veille.
struct Clock {
    start: Instant,
    unix: u64,
}

fn unix() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs())
}

impl Clock {
    fn now(&self) -> u64 {
        unix().max(self.unix + self.start.elapsed().as_secs())
    }
}

/// Lignes tapées, lues à part : le temps doit pouvoir finir pendant une attente.
fn keyboard() -> Receiver<String> {
    let (send, lines) = channel();
    std::thread::spawn(move || {
        let mut line = Vec::new();
        while stdin()
            .lock()
            .read_until(b'\n', &mut line)
            .is_ok_and(|n| n > 0)
        {
            let typed = String::from_utf8_lossy(&line).trim().to_lowercase();
            if send.send(typed).is_err() {
                break;
            }
            line.clear();
        }
    });
    lines
}

enum Typed {
    Line(String),
    Closed,
    TimeUp,
}

fn typed(lines: &Receiver<String>, course: &mut Course, clock: &Clock) -> Typed {
    loop {
        if course.tick(clock.now()) == Some(0) {
            return Typed::TimeUp;
        }
        match lines.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => return Typed::Line(line),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Typed::Closed,
        }
    }
}

fn closed(why: Closed) -> String {
    match why {
        Closed::WrongClock => "Examen blanc fermé : la date de cet ordinateur est avant la \
                               vérification du contenu."
            .into(),
        Closed::TooFew(t, n) => format!(
            "Examen blanc fermé : {n} questions à jour dans le thème {}, {} au moins.",
            t.name(),
            Exam::quota(t)
        ),
    }
}

/// Une question et le choix déjà donné ; `n` à partir de 0.
fn show(q: &Question, seed: u64, n: usize, given: &[Option<usize>], left: Option<u64>) {
    let left = left.map(|s| format!(" — reste {} min", s.div_ceil(60)));
    println!(
        "\n[{}/{}{}] {}",
        n + 1,
        given.len(),
        left.unwrap_or_default(),
        q.text
    );
    for (i, choice) in draw(q, seed).choices().into_iter().enumerate() {
        let mark = if given[n] == Some(i) { "*" } else { " " };
        println!("{mark} {}) {choice}", LETTERS[i]);
    }
    println!("Réponse, s suivante, p précédente, un numéro, e envoyer, q quitter :");
}

pub fn exam(bank: &Bank, student: &mut Student, seed: u64) -> Result<()> {
    let clock = Clock {
        start: Instant::now(),
        unix: unix(),
    };
    let resumed = student.course.running().is_some();
    let now = clock.now();
    let new = new_exams(bank, student, local_day(now)?);
    let started = student.course.start(bank, seed, now, local_day(now)?);
    started.map_err(closed)?;
    student.course.tick(clock.now());
    student.save()?;
    let running = student.course.running().expect("commencé juste au-dessus");
    let (seed, list) = (running.seed(), running.questions(bank));
    let Some(list) = list else {
        // Rendre la copie la retire : ses questions ne sont plus celles du contenu.
        student.course.submit(bank, local_day(unix())?);
        student.save()?;
        return Err(format!(
            "Contenu modifié depuis le début : examen annulé, ses questions neuves passent en \
             révision. Relancez {}examen.",
            prefix(bank.exam())
        ));
    };
    println!(
        "\n{} : {} questions, {} bonnes réponses pour réussir.\n{}",
        if resumed {
            "Examen repris"
        } else {
            "Examen blanc"
        },
        list.len(),
        bank.exam().pass(),
        match bank.exam() {
            Exam::A1A3 => FORMAT_A1A3,
            Exam::A2 =>
                "Durée : 1 h. Ni document, ni prise de notes, ni calculatrice.\n\
                 Le temps continue si vous quittez.",
        }
    );
    if !resumed {
        println!("Avant celui-ci : {new}");
    }
    let lines = keyboard();
    let mut n = 0;
    let mut confirm = false;
    loop {
        let running = student.course.running().expect("rendu seulement plus bas");
        let given: Vec<_> = running.answers().collect();
        let empty = given.iter().filter(|g| g.is_none()).count();
        if confirm {
            println!("\n{empty} sans réponse. Tapez oui pour envoyer la copie :");
        } else {
            show(list[n], seed, n, &given, running.left());
        }
        let line = match typed(&lines, &mut student.course, &clock) {
            Typed::Line(line) => line,
            Typed::TimeUp => {
                println!("\nTemps écoulé : copie envoyée.");
                break;
            }
            Typed::Closed => "q".into(),
        };
        if std::mem::take(&mut confirm) {
            if line == "oui" {
                break;
            }
            // Une lettre répondrait à une question qui n'est plus à l'écran.
            if line != "q" && line.parse::<usize>().is_err() {
                continue;
            }
        }
        let last = list.len() - 1;
        match line.as_str() {
            "q" => {
                student.save()?;
                let a2 = prefix(bank.exam());
                println!("\nExamen en cours : relancez {a2}examen pour le finir.");
                return Ok(());
            }
            "e" => confirm = true,
            "s" => n = (n + 1).min(last),
            "p" => n = n.saturating_sub(1),
            _ => {
                let letters = &LETTERS[..list[n].choices.len()];
                let shown = letters.iter().position(|l| l.eq_ignore_ascii_case(&line));
                let number = line.parse().ok().filter(|i| (1..=list.len()).contains(i));
                if let Some(shown) = shown {
                    if student.course.choose(n, shown, clock.now()) {
                        student.save()?;
                        // Après la dernière, proposer d'envoyer.
                        confirm = n == last;
                        n = (n + 1).min(last);
                    }
                } else if let Some(number) = number {
                    n = number - 1;
                }
            }
        }
    }
    let today = local_day(unix())?;
    let report = student.course.submit(bank, today);
    student.save()?;
    correct(bank.exam(), &report.ok_or("examen annulé")?, today);
    summary(bank, student, today);
    Ok(())
}

/// Ce qu'il reste de nouveau, dit sans embellir.
fn new_exams(bank: &Bank, student: &Student, today: Date) -> String {
    let (new, fresh) = (
        student.course.new_exams(bank, today),
        student.course.fresh_exams(bank, today),
    );
    let all = match new {
        0 => "plus aucun examen entièrement nouveau, des questions déjà posées reviennent".into(),
        n => format!("examens entièrement nouveaux restants : {n}"),
    };
    let proof = match fresh {
        _ if bank.exam() == Exam::A1A3 => return format!("{all}."),
        0 => "Réserve épuisée : la note ne prouve plus votre niveau".into(),
        n => format!("Dont {n} sans question ouverte à la révision, seuls à prouver un niveau"),
    };
    format!("{all}.\n{proof}.")
}

fn correct(exam: Exam, report: &Report, today: Date) {
    for (q, shown) in &report.missed {
        let d = draw(q, report.seed);
        let choices = d.choices();
        println!("\n[{}] {}", q.meta.topic.name(), q.text);
        match shown.and_then(|i| Some((choices.get(i)?, d.why_wrong(i)?))) {
            Some((choice, why)) => println!("Votre réponse : {choice}\nFaux. {why}"),
            None => println!("Sans réponse."),
        }
        println!("Bonne réponse : {}\n{}", choices[d.right()], q.explanation);
        source(&q.meta, today);
    }
    let a = &report.attempt;
    println!("\n{}", line(exam, a));
    for (t, right) in a.topics() {
        let (name, all) = (t.name(), Exam::quota(t));
        // Moins de 80 %.
        let review = if right * 5 < all * 4 {
            format!(" — à revoir : {}fiche {name}", prefix(exam))
        } else {
            String::new()
        };
        println!("  {name} : {right}/{all}{review}");
    }
}

fn line(exam: Exam, a: &Attempt) -> String {
    let result = if a.passed() { "réussi" } else { "non réussi" };
    let total = exam.size();
    let draft = if a.reviewed() {
        ""
    } else {
        " sur un brouillon non relu"
    };
    let seen = match a.seen() {
        0 if exam == Exam::A1A3 => "aucune question déjà posée à un examen".into(),
        n if exam == Exam::A1A3 => format!("{n} questions sur {total} déjà posées à un examen"),
        0 => "aucune question déjà vue".into(),
        n => {
            format!("{n} questions sur {total} déjà vues ou ouvertes à la révision, ne prouve rien")
        }
    };
    format!(
        "Examen blanc du {} : {}/{total}, {result}{draft} ({} demandées) ; {seen}.",
        a.day().french(),
        a.right(),
        exam.pass()
    )
}

/// Examens passés, réserve et indicateur.
pub fn summary(bank: &Bank, student: &Student, today: Date) {
    let (course, exam) = (&student.course, bank.exam());
    println!("\nBilan");
    if course.running().is_some() {
        println!(
            "Un examen est en cours : {}examen pour le finir.",
            prefix(exam)
        );
    }
    if course.exams().is_empty() {
        println!("Aucun examen blanc rendu.");
    }
    for a in course.exams() {
        println!("{}", line(exam, a));
    }
    // Deux erreurs dans la même famille : un seul passage.
    let mut passages: Vec<_> = Vec::new();
    for (sheet, text) in bank
        .missed(&course.progress)
        .filter_map(|q| bank.passage(q))
    {
        let place = (&sheet.meta.id, text.lines().next().unwrap_or_default());
        if !passages.contains(&place) {
            passages.push(place);
        }
    }
    if !passages.is_empty() {
        println!("À relire, d'après vos dernières erreurs :");
    }
    for (id, heading) in passages {
        println!("  {}fiche {id} : « {heading} »", prefix(exam));
    }
    println!("Pour la suite : {}", new_exams(bank, student, today));
    println!(
        "{}",
        match course.readiness(bank, today) {
            Readiness::Unreviewed =>
                "Indicateur « prêt » fermé : brouillon non relu par un télépilote formé.",
            Readiness::WrongClock =>
                "Indicateur « prêt » arrêté : dates d'examen dans le désordre, horloge à contrôler.",
            Readiness::NotYet if exam == Exam::A1A3 =>
                "Visez 34 sur 40 à votre dernier examen blanc, puis passez l'examen officiel : il est \
                 gratuit, et les essais ne sont pas limités.",
            Readiness::NotYet =>
                "Pas encore prêt : il faut deux des trois derniers examens à 26 ou plus, sur deux \
                 jours, sans question déjà vue et 7 sur 10 dans chaque thème.",
            Readiness::Exhausted => "Plus de questions neuves : l'indicateur « prêt » s'arrête.",
            Readiness::Ready => "Prêt d'après nos questions. L'examen réel peut différer.",
        }
    );
    println!("{NO_TITLE}");
}

#[cfg(test)]
mod tests {
    use super::{Clock, unix};
    use std::time::{Duration, Instant};

    #[test]
    fn the_exam_clock_ignores_a_clock_set_back_and_counts_the_sleep() {
        // Commencé il y a 5 s ; l'heure de l'ordinateur a reculé de 1 000 s depuis.
        let set_back = Clock {
            start: Instant::now() - Duration::from_secs(5),
            unix: unix() + 995,
        };
        assert!(set_back.now() >= unix() + 1000 - 1);
        // En veille, `Instant` s'arrête : seule l'heure de l'ordinateur a avancé.
        let slept = Clock {
            start: Instant::now(),
            unix: unix() - 1000,
        };
        assert!(slept.now() >= slept.unix + 1000);
    }
}
