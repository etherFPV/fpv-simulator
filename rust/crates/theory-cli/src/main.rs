//! Commande `theory-cli` : préparation à l'examen de télépilote dans un terminal.
mod mock;
mod student;

use drone_theory::{
    Bank, Date, Draw, Exam, Level, Meta, Pool, Question, Sheet, Status, Topic, draw,
};
use jiff::{Timestamp, tz::TimeZone};
use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, stdin};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use student::Student;

const HELP: &str = "\
theory-cli <commande>

  diagnostic         18 questions, 2 par thème, pour savoir par où commencer
  fiche THEME        affiche les fiches d'un thème, ou une seule par son nom
  reviser [THEME]    questions à revoir aujourd'hui, avec leur correction
  controler          contrôle les fiches et les questions, et les compte
  examen             examen blanc A1/A3 : 40 questions, 30 bonnes réponses pour réussir
  bilan              examens blancs passés, et ce qu'il reste à revoir

  a2                 présente le BAPD et ses conditions, à lire avant la partie A2
  a2 COMMANDE        les mêmes commandes pour l'examen A2 ; diagnostic de 12 questions
  a2 examen          examen blanc A2 : 30 questions en 1 h, 23 bonnes réponses pour réussir

  --contenu DOSSIER  fiches et questions ; theory-local/ au départ, theory-local/a2/ en A2
  --dossier DOSSIER  progression ; ~/.local/share/drone-simul/theory au départ, jamais dans un
                     dépôt git relié à un serveur
  --graine N         refait le même tirage

  Thèmes A1/A3, puis A2 :";

const COURSE: &str =
    "https://www.ecologie.gouv.fr/politiques-publiques/formation-categorie-ouverte-uas";

const GUIDE: &str =
    "https://www.ecologie.gouv.fr/sites/default/files/documents/Guide_candidats_OPEN_A2.pdf";

const NO_TITLE: &str = "Réussir ici ne donne ni titre ni autorisation de voler.";

/// Rappel de la conception, avant toute la partie A2.
const PRACTICE: &str = "\
Le BAPD demande un entraînement réel, que ce simulateur ne remplace pas.";

const A2: &str = "
BAPD, brevet d'aptitude de pilote à distance : voler en sous-catégorie A2 avec un drone C2.
En France, dans cet ordre :
  1. avoir 14 ans, un compte AlphaTango et l'attestation A1/A3 encore valide ;
  2. s'entraîner avec un vrai drone, dans les conditions de l'A3, puis le déclarer.
     Voler ici ne permet pas de faire cette déclaration ;
  3. s'inscrire sur AlphaTango, puis réussir l'examen A2, en ligne ou dans un centre d'examen :
     30 questions, dix par thème, 1 h, 23 bonnes réponses, 30 € par essai. Il se passe dans les
     deux mois après l'inscription, et avant la fin de validité de l'attestation A1/A3.
Le brevet est valable 5 ans. Pour le renouveler, le guide demande de refaire la formation et
l'examen A1/A3, puis l'examen A2 ; le règlement européen admet aussi une remise à niveau avant la
fin : à vérifier le moment venu. Format lu le 28/12/2026 dans le guide du candidat, version 1.4 :
l'examen réel peut avoir changé.

Avant le premier examen blanc, lisez toutes les fiches de chaque thème : a2 fiche THEME.

Pour commencer : a2 diagnostic, puis a2 fiche THEME, a2 reviser, a2 examen, a2 bilan.
Gardez l'examen blanc pour la fin : les questions jamais vues sont en nombre limité.";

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

fn topic(exam: Exam, name: &str) -> Result<Topic> {
    let found = exam.topics().iter().find(|t| t.name() == name);
    let unknown = || format!("thème inconnu : {name}. Thèmes : {}", topics(exam));
    found.copied().ok_or_else(unknown)
}

fn topics(exam: Exam) -> String {
    let names: Vec<_> = exam.topics().iter().map(|t| t.name()).collect();
    names.join(", ")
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
    match bank.exam() {
        Exam::A1A3 => {
            println!("Formation officielle gratuite, à suivre de toute façon :\n{COURSE}")
        }
        Exam::A2 => println!("{PRACTICE}\nGuide officiel du candidat :\n{GUIDE}"),
    }
}

/// Ce qui précède une commande de cet examen.
fn prefix(exam: Exam) -> &'static str {
    match exam {
        Exam::A1A3 => "",
        Exam::A2 => "a2 ",
    }
}

/// Fuseau de l'ordinateur, lu une fois. Inconnu : le temps universel, en le disant.
static ZONE: LazyLock<TimeZone> = LazyLock::new(|| {
    TimeZone::try_system().unwrap_or_else(|_| {
        eprintln!("Fuseau horaire inconnu : les jours sont comptés en temps universel.");
        TimeZone::UTC
    })
});

/// Jour du calendrier là où se trouve l'ordinateur, pour une heure en secondes depuis 1970.
fn local_day(unix: u64) -> Result<Date> {
    let time = i64::try_from(unix).map_err(|e| e.to_string())?;
    let time = Timestamp::from_second(time).map_err(|e| e.to_string())?;
    let day = time.to_zoned_datetime(ZONE.clone()).date();
    day.to_string().parse()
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

/// Les fiches d'un thème, ou celle qui porte ce nom.
fn show_sheets(bank: &Bank, name: &str, today: Date) -> Result<()> {
    let all = bank.exam().topics().iter().flat_map(|&t| bank.sheets(t));
    let wanted = |s: &&Sheet| s.meta.id == name || s.meta.topic.name() == name;
    let mut found = all.filter(wanted).peekable();
    if found.peek().is_none() {
        return Err(format!(
            "fiche inconnue : {name}. Thèmes : {}",
            topics(bank.exam())
        ));
    }
    for sheet in found {
        println!("\n{}\n\n{}\n", sheet.title, sheet.text.trim());
        source(&sheet.meta, today);
    }
    Ok(())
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
        student.course.progress.diagnose(q, right, today);
        student.save()?;
        let (good, asked) = &mut marks[q.meta.topic as usize];
        *good += usize::from(right);
        *asked += 1;
    }
    println!("\nRésultat par thème");
    let a2 = prefix(bank.exam());
    let asked = Topic::ALL.into_iter().zip(marks).filter(|(_, m)| m.1 > 0);
    for (t, (good, asked)) in asked {
        let name = t.name();
        match Level::of(good, asked) {
            Level::ToLearn => println!("  {name} — à apprendre : {a2}fiche {name}"),
            Level::ToReview => println!("  {name} — à revoir : {a2}reviser {name}"),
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
    let list = bank.session(&student.course.progress, today, seed, only);
    if list.is_empty() {
        println!("\nRien à revoir aujourd'hui.");
    }
    let mut queue: VecDeque<_> = list.into_iter().map(|q| (q, seed)).collect();
    while let Some((q, seed)) = queue.pop_front() {
        let d = draw(q, seed);
        let Some(i) = ask(q, &d)? else { break };
        let why = d.why_wrong(i);
        student.course.progress.answer(q, why.is_none(), today);
        student.save()?;
        match why {
            None => println!("Juste."),
            Some(why) => {
                println!("Faux. {why}\nBonne réponse : {}", d.choices()[d.right()]);
                if let Some((sheet, text)) = bank.passage(q) {
                    println!("À relire, fiche « {} » :\n{text}\n", sheet.title);
                }
                // Reposée en fin de séance, choix mélangés à nouveau.
                queue.push_back((q, seed.wrapping_add(1)));
            }
        }
        println!("{}", q.explanation);
        source(&q.meta, today);
    }
    let left = bank
        .review(&student.course.progress, today, seed, only)
        .len();
    if left > 0 {
        let s = if left > 1 { "s" } else { "" };
        println!("\nEncore {left} question{s} aujourd'hui : relancez la commande.");
    } else if let Some(next) = bank.next_review(&student.course.progress, only) {
        println!("\nProchaine révision : {}", next.french());
    }
    println!("{NO_TITLE}");
    Ok(())
}

/// Refuse un texte changé sans hausse de version : un examen commencé noterait une autre question.
fn versions(bank: &Bank, dir: &Path) -> Result<()> {
    let path = dir.join("empreintes.txt");
    let failed = |e| format!("{} : {e}", path.display());
    let old = match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => read.map_err(failed)?,
    };
    let new = bank.record(&old).map_err(|ids| {
        format!(
            "{}, à corriger, texte changé sans hausse de version : {}",
            path.display(),
            ids.join(", ")
        )
    })?;
    if new != old {
        std::fs::write(&path, new).map_err(failed)?;
    }
    Ok(())
}

/// Compte le contenu. Échoue si une ligne du programme n'a aucune question à jour.
fn control(bank: &Bank, today: Date) -> Result<()> {
    println!();
    for &t in bank.exam().topics() {
        let of_topic = || bank.questions().iter().filter(|q| q.meta.topic == t);
        let valid = of_topic().filter(|q| q.meta.status == Status::Valid);
        let late = of_topic().filter(|q| q.meta.expired(today));
        let reserve = of_topic().filter(|q| q.pool == Pool::Reserve);
        println!(
            "{} : {} questions, dont {} de réserve, {} relues, {} à vérifier",
            t.name(),
            of_topic().count(),
            reserve.count(),
            valid.count(),
            late.count()
        );
    }
    let longest = bank.questions().iter().filter_map(|q| {
        let by = q.longest_by()?;
        Some((q.meta.id.as_str(), by))
    });
    let longest: Vec<_> = longest.collect();
    if !longest.is_empty() {
        let far = longest.iter().filter(|(_, by)| *by >= 25);
        let far: Vec<_> = far.map(|(id, _)| *id).collect();
        println!(
            "AVERTISSEMENT : la bonne réponse est la seule plus longue dans {} questions sur {}, \
             dont {} d'au moins 25 %. {}",
            longest.len(),
            bank.questions().len(),
            far.len(),
            far.join(", ")
        );
    }
    // Au hasard, une bonne réponse sur trois serait à l'écart quand deux des trois choix se ressemblent.
    let pairs = bank.questions().iter().filter(|q| q.choices.len() == 3);
    let pairs = pairs.filter_map(|q| Some((q.meta.id.as_str(), q.stands_alone()?)));
    let pairs: Vec<_> = pairs.collect();
    let alone: Vec<_> = pairs
        .iter()
        .filter(|(_, a)| *a)
        .map(|(id, _)| *id)
        .collect();
    if alone.len() * 3 > pairs.len() {
        println!(
            "AVERTISSEMENT : sur {} questions où deux choix commencent pareil, la bonne réponse est \
             l'autre {} fois, {} attendues. {}",
            pairs.len(),
            alone.len(),
            pairs.len() / 3,
            alone.join(", ")
        );
    }
    // Au hasard, un choix marqué sur trois serait le bon.
    let marked = bank.questions().iter().map(Question::absolutes);
    let (count, right) = marked.fold((0, 0), |(n, r), (c, good)| (n + c, r + usize::from(good)));
    if right * 4 < count || right * 2 > count {
        println!(
            "AVERTISSEMENT : {right} bonnes réponses sur {count} choix avec « toujours », « jamais », \
             « sauf », « seulement », « aucun », « rien » ou « si », {} attendues.",
            count / 3
        );
    }
    let no: Vec<_> = bank
        .questions()
        .iter()
        .filter_map(Question::says_no)
        .collect();
    let right = no.iter().filter(|n| **n).count();
    if right * 3 > no.len() * 2 || right * 3 < no.len() {
        println!(
            "AVERTISSEMENT : la bonne réponse est « non » {right} fois sur {} questions oui ou non.",
            no.len()
        );
    }
    let sheets = bank.exam().topics().iter().flat_map(|&t| bank.sheets(t));
    println!(
        "Total : {} questions, {} fiches. Fichiers corrects.",
        bank.questions().len(),
        sheets.count()
    );
    let missing = bank.uncovered(today);
    if missing.is_empty() {
        println!("Programme de l'EASA : une question à jour au moins pour chaque ligne.");
        return passages(bank);
    }
    let list: Vec<_> = missing.iter().map(|(c, n)| format!("{c} {n}")).collect();
    Err(format!(
        "Programme de l'EASA, sans question à jour : {}",
        list.join(" ; ")
    ))
}

/// Échoue si une question d'examen A2 n'a aucun passage de fiche à relire.
fn passages(bank: &Bank) -> Result<()> {
    if bank.exam() == Exam::A1A3 {
        return Ok(());
    }
    let used = bank.questions().iter();
    let used = used.filter(|q| q.meta.status != Status::Withdrawn);
    let lost = used.filter(|q| bank.passage(q).is_none());
    let lost: BTreeSet<_> = lost.map(Question::family).collect();
    if lost.is_empty() {
        println!("Chaque famille de questions renvoie à un passage de fiche.");
        return Ok(());
    }
    let lost: Vec<_> = lost.into_iter().collect();
    Err(format!("Sans passage de fiche : {}", lost.join(", ")))
}

fn run(a: &Args) -> Result<()> {
    let words: Vec<_> = a.words.iter().map(String::as_str).collect();
    if words == ["help"] {
        println!("{HELP}\n  {}\n  {}", topics(Exam::A1A3), topics(Exam::A2));
        return Ok(());
    }
    let (exam, words) = match &words[..] {
        ["a2", rest @ ..] => (Exam::A2, rest),
        all => (Exam::A1A3, all),
    };
    // Contrôlée avant d'afficher quoi que ce soit.
    let only = match (exam, words) {
        (_, ["fiche", name]) if name.starts_with("fiche-") => None,
        (_, ["fiche", name] | ["reviser", name]) => Some(topic(exam, name)?),
        (_, ["diagnostic" | "reviser" | "controler" | "examen" | "bilan"]) => None,
        (Exam::A2, []) => None,
        _ => return Err("commande inconnue ou incomplète : voir theory-cli help".into()),
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_err(|_| "horloge avant 1970")?;
    let today = local_day(now.as_secs())?;
    let seed = a.seed.unwrap_or(u64::from(now.subsec_nanos()));
    let folder = match exam {
        Exam::A1A3 => "theory-local",
        Exam::A2 => "theory-local/a2",
    };
    let folder = a.content.as_deref().unwrap_or(Path::new(folder));
    let bank = load(folder)?;
    if bank.exam() != exam {
        return Err("--contenu : ce dossier est celui de l'autre examen".into());
    }
    let student = || Student::open(a.folder.as_deref(), exam);
    // Réviser donnerait des réponses de la copie, et empêcherait l'examen de s'enregistrer.
    let free = || {
        let s = student()?;
        match s.course.running() {
            Some(_) => Err(format!(
                "Un examen blanc est en cours : finissez-le d'abord avec {}examen.",
                prefix(exam)
            )),
            None => Ok(s),
        }
    };
    welcome(&bank, today);
    match (words, only) {
        ([], _) => println!("{A2}"),
        (["fiche", name], _) => show_sheets(&bank, name, today)?,
        (["diagnostic"], _) => diagnostic(&bank, &mut free()?, seed, today)?,
        (["reviser", ..], _) => review(&bank, &mut free()?, only, seed, today)?,
        (["examen"], _) => mock::exam(&bank, &mut student()?, seed)?,
        (["bilan"], _) => mock::summary(&bank, &student()?, today),
        _ => {
            versions(&bank, folder)?;
            control(&bank, today)?;
        }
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
