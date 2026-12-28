//! Examen blanc A2 : tirage, temps, copie, réserve de questions neuves, critère « prêt ».
use crate::learn::rank;
use crate::{Bank, Date, Exam, Pool, Progress, Question, Status, Topic, draw};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Format de l'examen réel : guide du candidat A2, version 1.4.
pub const EXAM_SECONDS: u64 = 3600;
pub const TOPIC_QUESTIONS: usize = 10;
pub const PASS: usize = 23;
const TOPICS: usize = 3;
const QUESTIONS: usize = TOPICS * TOPIC_QUESTIONS;

/// Questions jamais vues, par thème et par examen.
const FRESH: usize = 3;
/// Critère « prêt » : deux des trois derniers examens à 26, dont un de moins de 14 jours.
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
    /// Moins de dix questions à jour dans ce thème.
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

    pub fn fresh(&self) -> usize {
        self.marks.iter().map(|m| m.fresh).sum()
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
        let topics = |m: &Mark| m.right >= READY_TOPIC && m.fresh >= FRESH;
        self.reviewed && self.right() >= READY && self.marks.iter().all(topics)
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

/// Parcours A2 d'un élève : révisions, réserve déjà vue, examens blancs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Course {
    schema: u32,
    pub progress: Progress,
    /// Questions de réserve déjà montrées.
    seen: BTreeSet<String>,
    running: Option<Running>,
    exams: Vec<Attempt>,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            schema: 1,
            progress: Progress::default(),
            seen: BTreeSet::new(),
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
        q.pool == Pool::Reserve && !self.seen.contains(&q.meta.id)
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
        let fresh = questions.iter().filter(|a| a.fresh).map(|a| a.id.clone());
        // Vues dès maintenant : un examen abandonné ne les rend pas neuves.
        self.seen.extend(fresh);
        self.running = Some(Running {
            seed,
            day,
            used: 0,
            clock: now,
            questions,
        });
        Ok(())
    }

    /// Dix questions par thème, dont trois neuves tant que la réserve en a.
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
            let mut list: Vec<_> = usable(bank, t, today).collect();
            if list.len() < TOPIC_QUESTIONS {
                return Err(Closed::TooFew(t, list.len()));
            }
            list.sort_by_cached_key(|q| rank(seed, &q.meta.id, 0));
            let (mut fresh, mut known): (Vec<_>, Vec<_>) =
                list.into_iter().partition(|q| self.is_fresh(q));
            known.truncate(TOPIC_QUESTIONS - fresh.len().min(FRESH));
            fresh.truncate(TOPIC_QUESTIONS - known.len());
            all.append(&mut known);
            all.append(&mut fresh);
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

    /// Examens qui peuvent encore avoir leurs neuf questions neuves.
    pub fn fresh_exams(&self, bank: &Bank, today: Date) -> usize {
        let fresh = |t| usable(bank, t, today).filter(|q| self.is_fresh(q)).count();
        let left = Exam::A2.topics().iter().map(|&t| fresh(t) / FRESH).min();
        left.unwrap_or(0)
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
