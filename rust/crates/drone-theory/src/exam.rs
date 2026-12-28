//! Examen blanc A2 : tirage, temps, copie, réserve de questions neuves, critère « prêt ».
use crate::learn::rank;
use crate::{Bank, Date, Exam, Pool, Progress, Question, Status, Topic, draw};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Format de l'examen réel : guide du candidat A2, version 1.4.
pub const EXAM_SECONDS: u64 = 3600;
pub const TOPIC_QUESTIONS: usize = 10;
pub const PASS: usize = 23;
const TOPICS: usize = 3;
const QUESTIONS: usize = TOPICS * TOPIC_QUESTIONS;

/// Critère « prêt » : deux des trois derniers examens à 26, sans question déjà vue, dont un de moins
/// de 14 jours.
const READY: usize = 26;
const READY_TOPIC: usize = 7;
const READY_DAYS: i64 = 14;
const LAST: usize = 3;

/// Pourquoi l'examen blanc ne peut pas commencer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// Seul l'A2 a un examen blanc.
    WrongExam,
    /// Jour courant avant une vérification du contenu.
    WrongClock,
    /// Moins de dix questions à jour dans ce thème, deux variantes ne comptant qu'une fois.
    TooFew(Topic, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// Questions non relues : l'indicateur reste fermé.
    Unreviewed,
    /// Examens datés dans le futur ou dans le désordre.
    WrongClock,
    NotYet,
    /// Plus assez de questions neuves pour un examen de plus.
    Exhausted,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    id: String,
    version: u32,
    fresh: bool,
    /// Rang affiché du choix.
    answer: Option<usize>,
}

/// Examen commencé : enregistré à chaque réponse, repris après un arrêt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Running {
    seed: u64,
    day: Date,
    /// Secondes écoulées : ne diminuent jamais, même si l'horloge recule.
    used: u64,
    /// Dernière heure lue.
    clock: u64,
    questions: Vec<Asked>,
}

impl Running {
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Questions déjà posées ou ouvertes à la révision.
    pub fn seen(&self) -> usize {
        self.questions.iter().filter(|a| !a.fresh).count()
    }

    pub fn left(&self) -> u64 {
        EXAM_SECONDS.saturating_sub(self.used)
    }

    /// Rang affiché du choix donné à chaque question.
    pub fn answers(&self) -> impl ExactSizeIterator<Item = Option<usize>> {
        self.questions.iter().map(|a| a.answer)
    }

    /// Questions dans l'ordre de la copie ; rien si le contenu a changé depuis le départ.
    pub fn questions<'a>(&self, bank: &'a Bank) -> Option<Vec<&'a Question>> {
        let find = |a: &Asked| {
            let same = |q: &&Question| q.meta.id == a.id && q.meta.version == a.version;
            bank.questions().iter().find(same)
        };
        self.questions.iter().map(find).collect()
    }
}

/// Questions d'un thème qu'un examen peut poser ce jour.
fn usable(bank: &Bank, topic: Topic, today: Date) -> impl Iterator<Item = &Question> {
    let all = bank
        .questions()
        .iter()
        .filter(move |q| q.meta.topic == topic);
    all.filter(move |q| q.meta.status != Status::Withdrawn && !q.meta.expired(today))
}

/// Nom commun aux variantes ; une question seule est sa propre famille.
fn family(q: &Question) -> (bool, &str) {
    match &q.family {
        Some(name) => (true, name),
        None => (false, &q.meta.id),
    }
}

/// Questions de chaque famille : en réserve, puis en révision.
type Sizes<'a> = BTreeMap<(bool, &'a str), [usize; 2]>;

fn sizes<'a>(list: &[&'a Question]) -> Sizes<'a> {
    let mut all = Sizes::new();
    for q in list {
        all.entry(family(q)).or_default()[usize::from(q.pool == Pool::Revision)] += 1;
    }
    all
}

/// Examens que ces questions d'un thème peuvent remplir, sans répétition ni deux variantes ensemble :
/// ceux de la réserve seule, puis ceux qui restent possibles ensuite avec toutes les questions.
fn exams(sizes: &Sizes) -> [usize; 2] {
    let sum = |part: &dyn Fn(&[usize; 2]) -> usize| sizes.values().map(part).sum::<usize>();
    let most = |fits: &dyn Fn(usize) -> bool| (1..=sum(&|s| s[0] + s[1])).rev().find(|&n| fits(n));
    // Une famille sert au plus une fois par examen.
    let fresh = most(&|n| sum(&|s| s[0].min(n)) >= TOPIC_QUESTIONS * n).unwrap_or(0);
    let rest = most(&|n| {
        // Les premiers examens prennent d'abord les variantes en trop pour les suivants.
        let spare = sum(&|s| s[0].min(fresh).min((s[0] + s[1]).saturating_sub(n)));
        let taken = (TOPIC_QUESTIONS * fresh).saturating_sub(spare);
        sum(&|s| (s[0] + s[1]).min(n)) >= TOPIC_QUESTIONS * n + taken
    });
    [fresh, rest.unwrap_or(0)]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    right: usize,
    fresh: usize,
}

/// Examen rendu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    day: Date,
    /// Toutes les questions étaient relues.
    reviewed: bool,
    /// Dans l'ordre des thèmes de l'A2.
    marks: [Mark; TOPICS],
}

impl Attempt {
    pub fn day(&self) -> Date {
        self.day
    }

    pub fn right(&self) -> usize {
        self.marks.iter().map(|m| m.right).sum()
    }

    /// Questions déjà posées ou ouvertes à la révision. Une seule, et la note ne prouve plus rien :
    /// on peut les savoir par cœur.
    pub fn seen(&self) -> usize {
        QUESTIONS - self.marks.iter().map(|m| m.fresh).sum::<usize>()
    }

    /// Toutes les questions étaient relues.
    pub fn reviewed(&self) -> bool {
        self.reviewed
    }

    pub fn passed(&self) -> bool {
        self.right() >= PASS
    }

    /// Bonnes réponses par thème, sur dix.
    pub fn topics(&self) -> impl Iterator<Item = (Topic, usize)> {
        let topics = Exam::A2.topics().iter().copied();
        topics.zip(self.marks.iter().map(|m| m.right))
    }

    fn counts(&self) -> bool {
        let topics = |m: &Mark| m.right >= READY_TOPIC;
        self.reviewed && self.seen() == 0 && self.right() >= READY && self.marks.iter().all(topics)
    }
}

/// Copie corrigée.
#[derive(Debug)]
pub struct Report<'a> {
    pub attempt: Attempt,
    pub seed: u64,
    /// Questions ratées, avec le rang affiché du choix donné.
    pub missed: Vec<(&'a Question, Option<usize>)>,
}

/// Parcours A2 d'un élève : révisions, questions déjà posées, examens blancs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    schema: u32,
    pub progress: Progress,
    /// Questions déjà posées à un examen, avec le numéro du dernier.
    asked: BTreeMap<String, u32>,
    running: Option<Running>,
    exams: Vec<Attempt>,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            schema: 1,
            progress: Progress::default(),
            asked: BTreeMap::new(),
            running: None,
            exams: Vec::new(),
        }
    }
}

impl Course {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        c.progress.check()?;
        let full = |r: &Running| r.questions.len() == QUESTIONS;
        let possible = |a: &Attempt| {
            a.marks
                .iter()
                .all(|m| m.right.max(m.fresh) <= TOPIC_QUESTIONS)
        };
        if c.schema != 1 || !c.running.iter().all(full) || !c.exams.iter().all(possible) {
            return Err("parcours d'une autre version, ou abîmé".into());
        }
        Ok(c)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("structure toujours représentable en JSON")
    }

    pub fn running(&self) -> Option<&Running> {
        self.running.as_ref()
    }

    /// Du plus ancien au plus récent.
    pub fn exams(&self) -> &[Attempt] {
        &self.exams
    }

    fn is_fresh(&self, q: &Question) -> bool {
        q.pool == Pool::Reserve && !self.asked.contains_key(&q.meta.id)
    }

    /// Commence un examen à l'heure `now`, en secondes depuis 1970, et au jour local `day`.
    /// Celui déjà commencé continue.
    pub fn start(&mut self, bank: &Bank, seed: u64, now: u64, day: Date) -> Result<(), Closed> {
        if self.running.is_some() {
            return Ok(());
        }
        let list = self.draw_exam(bank, seed, day)?;
        let asked = |q: &&Question| Asked {
            id: q.meta.id.clone(),
            version: q.meta.version,
            fresh: self.is_fresh(q),
            answer: None,
        };
        let questions: Vec<_> = list.iter().map(asked).collect();
        let number = 1 + self.asked.values().max().copied().unwrap_or(0);
        // Posées dès maintenant : un examen abandonné ne les rend pas neuves.
        let shown = questions.iter().map(|a| (a.id.clone(), number));
        self.asked.extend(shown);
        self.running = Some(Running {
            seed,
            day,
            used: 0,
            clock: now,
            questions,
        });
        Ok(())
    }

    /// Questions du thème jamais posées à un examen.
    fn unasked<'a>(&self, bank: &'a Bank, topic: Topic, today: Date) -> Vec<&'a Question> {
        let new = |q: &&Question| !self.asked.contains_key(&q.meta.id);
        usable(bank, topic, today).filter(new).collect()
    }

    /// Dix questions par thème, sans deux variantes. D'abord les jamais posées, réserve en tête ;
    /// ensuite les plus anciennes.
    fn draw_exam<'a>(
        &self,
        bank: &'a Bank,
        seed: u64,
        today: Date,
    ) -> Result<Vec<&'a Question>, Closed> {
        if bank.exam() != Exam::A2 {
            return Err(Closed::WrongExam);
        }
        if bank.in_use().any(|m| m.checked_on > today) {
            return Err(Closed::WrongClock);
        }
        let mut all = Vec::with_capacity(QUESTIONS);
        for &t in Exam::A2.topics() {
            let mut list = self.unasked(bank, t, today);
            // Une famille qui a encore une variante pour chaque examen possible passe devant, puis
            // celles qui en ont trop : sinon, un examen neuf promis serait perdu.
            let sizes = sizes(&list);
            let [fresh, rest] = exams(&sizes);
            list.sort_by_cached_key(|q| {
                let [reserve, revision] = sizes[&family(q)];
                let (open, all) = (q.pool == Pool::Revision, reserve + revision);
                let order = if fresh > 0 {
                    [open, reserve < fresh, all <= rest]
                } else {
                    [all < rest, open, false]
                };
                (order, rank(seed, &q.meta.id, 0))
            });
            let last = |q: &Question| self.asked.get(&q.meta.id).copied();
            let mut old: Vec<_> = usable(bank, t, today)
                .filter(|q| last(q).is_some())
                .collect();
            old.sort_by_cached_key(|q| (last(q), rank(seed, &q.meta.id, 0)));
            list.append(&mut old);
            let mut used = BTreeSet::new();
            list.retain(|q| used.insert(family(q)));
            if list.len() < TOPIC_QUESTIONS {
                return Err(Closed::TooFew(t, list.len()));
            }
            list.truncate(TOPIC_QUESTIONS);
            all.append(&mut list);
        }
        // Thèmes mêlés.
        all.sort_by_cached_key(|q| rank(seed, &q.meta.id, 1));
        Ok(all)
    }

    /// Compte le temps jusqu'à `now` ; rend les secondes restantes, zéro sans examen.
    pub fn tick(&mut self, now: u64) -> u64 {
        let Some(r) = &mut self.running else { return 0 };
        r.used += now.saturating_sub(r.clock);
        r.clock = now;
        r.left()
    }

    /// Note le choix affiché `shown` à la question `n`. Refusé une fois le temps écoulé.
    pub fn choose(&mut self, n: usize, shown: usize, now: u64) -> bool {
        let left = self.tick(now);
        let asked = self.running.as_mut().and_then(|r| r.questions.get_mut(n));
        let Some(asked) = asked.filter(|_| left > 0) else {
            return false;
        };
        asked.answer = Some(shown);
        true
    }

    /// Rend la copie et la corrige. Une question sans réponse est fausse ; toutes passent en révision.
    /// Rien sans examen en cours, ou si le contenu a changé depuis : l'examen est alors annulé, et
    /// ses questions neuves passent en révision.
    pub fn submit<'a>(&mut self, bank: &'a Bank, today: Date) -> Option<Report<'a>> {
        let running = self.running.take()?;
        let Some(questions) = running.questions(bank) else {
            let shown = |q: &&Question| {
                let mut fresh = running.questions.iter().filter(|a| a.fresh);
                fresh.any(|a| a.id == q.meta.id)
            };
            for q in bank.questions().iter().filter(shown) {
                self.progress.diagnose(q, false, today);
            }
            return None;
        };
        let mut marks = [Mark::default(); TOPICS];
        let mut missed = Vec::new();
        let mut reviewed = true;
        for (q, asked) in questions.into_iter().zip(&running.questions) {
            let right = asked.answer == Some(draw(q, running.seed).right());
            let topic = Exam::A2.topics().iter().position(|t| *t == q.meta.topic);
            let mark = &mut marks[topic.expect("thème contrôlé à la lecture")];
            mark.right += usize::from(right);
            mark.fresh += usize::from(asked.fresh);
            reviewed &= q.meta.status == Status::Valid;
            self.progress.answer(q, right, today);
            if !right {
                missed.push((q, asked.answer));
            }
        }
        let attempt = Attempt {
            day: running.day,
            reviewed,
            marks,
        };
        self.exams.push(attempt.clone());
        Some(Report {
            attempt,
            seed: running.seed,
            missed,
        })
    }

    /// Examens encore possibles sans aucune question déjà posée à un examen.
    pub fn new_exams(&self, bank: &Bank, today: Date) -> usize {
        let left = |[fresh, rest]: [usize; 2]| fresh + rest;
        self.left_by_topic(bank, today).map(left).min().unwrap_or(0)
    }

    /// Parmi eux, ceux sans aucune question ouverte à la révision : les seuls qui prouvent un niveau.
    pub fn fresh_exams(&self, bank: &Bank, today: Date) -> usize {
        let fresh = |[fresh, _]: [usize; 2]| fresh;
        self.left_by_topic(bank, today)
            .map(fresh)
            .min()
            .unwrap_or(0)
    }

    fn left_by_topic(&self, bank: &Bank, today: Date) -> impl Iterator<Item = [usize; 2]> {
        let topics = Exam::A2.topics().iter();
        topics.map(move |&t| exams(&sizes(&self.unasked(bank, t, today))))
    }

    /// Critère « prêt d'après nos questions ». Jamais une promesse de réussite.
    pub fn readiness(&self, bank: &Bank, today: Date) -> Readiness {
        if bank.in_use().any(|m| m.status == Status::Draft) {
            return Readiness::Unreviewed;
        }
        let last = &self.exams[self.exams.len().saturating_sub(LAST)..];
        if !last.is_sorted_by_key(|a| a.day) || last.last().is_some_and(|a| a.day > today) {
            return Readiness::WrongClock;
        }
        let good: Vec<_> = last.iter().filter(|a| a.counts()).map(|a| a.day).collect();
        let recent = |d: Date| today < d.plus_days(READY_DAYS);
        match good[..] {
            [first, .., end] if first < end && recent(end) => Readiness::Ready,
            _ if self.fresh_exams(bank, today) == 0 => Readiness::Exhausted,
            _ => Readiness::NotYet,
        }
    }
}
