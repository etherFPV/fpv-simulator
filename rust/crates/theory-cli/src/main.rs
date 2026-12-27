//! Commande `theory-cli` : préparation à l'examen de télépilote dans un terminal.
mod student;

use drone_theory::{Bank, Date, Draw, Level, Meta, Question, Status, Topic, draw};
use std::collections::VecDeque;
use std::io::{BufRead, stdin};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use student::Student;

const HELP: &str = "\
theory-cli <commande>

  diagnostic         18 questions, 2 par thème, pour savoir par où commencer
  fiche THEME        affiche une fiche
  reviser [THEME]    questions à revoir aujourd'hui, avec leur correction
  controler          contrôle les fiches et les questions, et les compte

  --contenu DOSSIER  fiches et questions ; theory-local/ au départ
  --dossier DOSSIER  progression ; ~/.local/share/drone-simul/theory au départ, jamais dans un
                     dépôt git relié à un serveur
  --graine N         refait le même tirage

  Thèmes :";

const COURSE: &str =
    "https://www.ecologie.gouv.fr/politiques-publiques/formation-categorie-ouverte-uas";

type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Args {
    words: Vec<String>,
    content: Option<PathBuf>,
    folder: Option<PathBuf>,
    seed: Option<u64>,
}

fn args(mut list: impl Iterator<Item = String>) -> Result<Args> {
    let mut a = Args::default();
    while let Some(word) = list.next() {
        if word == "--help" || word == "-h" {
            a.words = vec!["help".into()];
            return Ok(a);
        }
        if !word.starts_with("--") {
            a.words.push(word);
            continue;
        }
        let mut value = || list.next().ok_or(format!("{word} : valeur absente"));
        match word.as_str() {
            "--contenu" => a.content = Some(value()?.into()),
            "--dossier" => a.folder = Some(value()?.into()),
            "--graine" => {
                let number = value()?.parse();
                a.seed = Some(number.map_err(|_| "--graine : nombre attendu")?);
            }
            _ => return Err(format!("option inconnue : {word}")),
        }
    }
    Ok(a)
}

fn topic(name: &str) -> Result<Topic> {
    let found = Topic::ALL.into_iter().find(|t| t.name() == name);
    found.ok_or_else(|| format!("thème inconnu : {name}. Thèmes : {}", topics()))
}

fn topics() -> String {
    Topic::ALL.map(Topic::name).join(", ")
}

/// Tous les fichiers `.toml` du dossier.
fn load(dir: &Path) -> Result<Bank> {
    let failed = |p: &Path, e| format!("{} : {e}", p.display());
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| failed(dir, e))? {
        let path = entry.map_err(|e| failed(dir, e))?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let text = std::fs::read_to_string(&path).map_err(|e| failed(&path, e))?;
            files.push((path.display().to_string(), text));
        }
    }
    files.sort();
    let files = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()));
    Bank::from_toml(files).map_err(|e| e.to_string())
}

/// Rappel affiché à chaque lancement.
fn welcome(bank: &Bank, today: Date) {
    let checked = bank.in_use().map(|m| m.checked_on).min();
    let expires = bank.in_use().map(|m| m.expires_on).min();
    let (Some(checked), Some(expires)) = (checked, expires) else {
        return;
    };
    println!(
        "Préparation non officielle, sans lien avec la DGAC ni l'EASA. Ne délivre aucun titre.\n\
         Contenu vérifié le {}, valable jusqu'au {}. Vérifiez les règles avant tout vol réel.",
        checked.french(),
        expires.french()
    );
    if today > expires {
        println!("DATE DÉPASSÉE : une partie du contenu est À VÉRIFIER.");
    }
    if today < checked {
        println!("La date de cet ordinateur est avant la vérification : horloge à contrôler.");
    }
    if bank.in_use().any(|m| m.status == Status::Draft) {
        println!("Brouillon non relu par un professionnel : il peut contenir des erreurs.");
    }
    println!("Formation officielle gratuite, à suivre de toute façon :\n{COURSE}");
}

fn source(m: &Meta, today: Date) {
    let late = if m.expired(today) {
        " — À VÉRIFIER"
    } else {
        ""
    };
    println!(
        "Source : {} ({})\n{}\nVérifié le {} — valable jusqu'au {}{late}",
        m.source_title,
        m.source_edition,
        m.source_url,
        m.checked_on.french(),
        m.expires_on.french()
    );
}

fn show_sheet(bank: &Bank, t: Topic, today: Date) {
    let sheet = bank.sheet(t);
    println!("\n{}\n\n{}\n", sheet.title, sheet.text.trim());
    source(&sheet.meta, today);
}

/// Une ligne tapée ; rien à la fin de l'entrée.
fn typed() -> Result<Option<String>> {
    let mut line = Vec::new();
    let n = stdin().lock().read_until(b'\n', &mut line);
    let n = n.map_err(|e| e.to_string())?;
    // Une frappe illisible reste une frappe : la question est reposée.
    Ok((n > 0).then(|| String::from_utf8_lossy(&line).trim().to_lowercase()))
}

/// Pose la question ; rend le rang affiché du choix, ou rien pour arrêter.
fn ask(q: &Question, d: &Draw) -> Result<Option<usize>> {
    println!("\n[{}] {}", q.meta.topic.name(), q.text);
    let letters = ["A", "B", "C", "D"];
    let choices = d.choices();
    for (letter, choice) in letters.iter().zip(&choices) {
        println!("  {letter}) {choice}");
    }
    loop {
        println!(
            "Réponse, de A à {} (q pour arrêter) :",
            letters[choices.len() - 1]
        );
        let Some(line) = typed()?.filter(|l| l != "q") else {
            return Ok(None);
        };
        let mut shown = letters[..choices.len()].iter();
        if let Some(i) = shown.position(|l| l.eq_ignore_ascii_case(&line)) {
            return Ok(Some(i));
        }
    }
}

fn diagnostic(bank: &Bank, student: &mut Student, seed: u64, today: Date) -> Result<()> {
    let list = bank.diagnostic(seed);
    println!(
        "\n{} questions, sans correction. Ce n'est pas une note.",
        list.len()
    );
    let mut marks = [(0, 0); Topic::ALL.len()];
    for q in list {
        let d = draw(q, seed);
        let Some(i) = ask(q, &d)? else { break };
        let right = i == d.right();
        student.progress.diagnose(q, right, today);
        student.save()?;
        let (good, asked) = &mut marks[q.meta.topic as usize];
        *good += usize::from(right);
        *asked += 1;
    }
    println!("\nRésultat par thème");
    let asked = Topic::ALL.into_iter().zip(marks).filter(|(_, m)| m.1 > 0);
    for (t, (good, asked)) in asked {
        let name = t.name();
        match Level::of(good, asked) {
            Level::ToLearn => println!("  {name} — à apprendre : fiche {name}"),
            Level::ToReview => println!("  {name} — à revoir : reviser {name}"),
            Level::Known => println!("  {name} — su"),
        }
    }
    Ok(())
}

fn review(
    bank: &Bank,
    student: &mut Student,
    only: Option<Topic>,
    seed: u64,
    today: Date,
) -> Result<()> {
    let list = bank.session(&student.progress, today, seed, only);
    if list.is_empty() {
        println!("\nRien à revoir aujourd'hui.");
    }
    let mut queue: VecDeque<_> = list.into_iter().map(|q| (q, seed)).collect();
    while let Some((q, seed)) = queue.pop_front() {
        let d = draw(q, seed);
        let Some(i) = ask(q, &d)? else { break };
        let why = d.why_wrong(i);
        student.progress.answer(q, why.is_none(), today);
        student.save()?;
        match why {
            None => println!("Juste."),
            Some(why) => {
                println!("Faux. {why}\nBonne réponse : {}", d.choices()[d.right()]);
                // Reposée en fin de séance, choix mélangés à nouveau.
                queue.push_back((q, seed.wrapping_add(1)));
            }
        }
        println!("{}", q.explanation);
        source(&q.meta, today);
    }
    let left = bank.review(&student.progress, today, seed, only).len();
    if left > 0 {
        let s = if left > 1 { "s" } else { "" };
        println!("\nEncore {left} question{s} aujourd'hui : relancez la commande.");
    } else if let Some(next) = bank.next_review(&student.progress, only) {
        println!("\nProchaine révision : {}", next.french());
    }
    println!("Réussir ici ne donne ni titre ni autorisation de voler.");
    Ok(())
}

fn control(bank: &Bank, today: Date) {
    println!();
    for t in Topic::ALL {
        let of_topic = || bank.questions().iter().filter(|q| q.meta.topic == t);
        let valid = of_topic().filter(|q| q.meta.status == Status::Valid);
        let late = of_topic().filter(|q| q.meta.expired(today));
        println!(
            "{} : {} questions, {} relues, {} à vérifier",
            t.name(),
            of_topic().count(),
            valid.count(),
            late.count()
        );
    }
    println!(
        "Total : {} questions, 9 fiches. Fichiers corrects.",
        bank.questions().len()
    );
}

fn run(a: &Args) -> Result<()> {
    let words: Vec<_> = a.words.iter().map(String::as_str).collect();
    if words == ["help"] {
        println!("{HELP} {}", topics());
        return Ok(());
    }
    // Contrôlée avant d'afficher quoi que ce soit.
    let only = match words[..] {
        ["fiche", name] | ["reviser", name] => Some(topic(name)?),
        ["diagnostic" | "reviser" | "controler"] => None,
        _ => return Err("commande inconnue ou incomplète : voir theory-cli help".into()),
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_err(|_| "horloge avant 1970")?;
    let today = Date::from_unix_seconds(now.as_secs());
    let seed = a.seed.unwrap_or(u64::from(now.subsec_nanos()));
    let bank = load(a.content.as_deref().unwrap_or(Path::new("theory-local")))?;
    let student = || Student::open(a.folder.as_deref());
    welcome(&bank, today);
    match (words[0], only) {
        ("fiche", Some(t)) => show_sheet(&bank, t, today),
        ("diagnostic", _) => diagnostic(&bank, &mut student()?, seed, today)?,
        ("reviser", _) => review(&bank, &mut student()?, only, seed, today)?,
        _ => control(&bank, today),
    }
    Ok(())
}

fn main() -> ExitCode {
    match args(std::env::args().skip(1)).and_then(|a| run(&a)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
