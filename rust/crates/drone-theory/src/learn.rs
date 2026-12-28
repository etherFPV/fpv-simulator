//! Tirage, correction, diagnostic et révisions espacées.
use crate::{Bank, Date, Exam, Pool, Question, Status, Topic};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Jours avant de revoir une question sue.
const INTERVALS: [i64; 5] = [1, 3, 7, 14, 30];
/// Bonnes réponses de suite demandées après une erreur.
const TO_CONFIRM: u8 = 2;
/// Questions par séance : dix minutes environ.
const SESSION: usize = 10;
/// Places gardées aux nouvelles : sinon les échues pourraient toujours tout prendre.
const NEW: usize = 3;

/// Rang tiré au sort : ne dépend que de la graine et du nom, pas de l'ordre des fichiers.
pub(crate) fn rank(seed: u64, id: &str, n: usize) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(&seed.to_le_bytes());
    hash.update(&(n as u64).to_le_bytes());
    hash.update(id.as_bytes());
    hash.finalize().into()
}

/// Question posée, choix mélangés.
#[derive(Debug)]
pub struct Draw<'a> {
    question: &'a Question,
    /// Rang d'origine de chaque choix affiché.
    order: Vec<usize>,
}

pub fn draw(question: &Question, seed: u64) -> Draw<'_> {
    let mut order: Vec<_> = (0..question.choices.len()).collect();
    order.sort_by_key(|&i| rank(seed, &question.meta.id, i));
    Draw { question, order }
}

impl Draw<'_> {
    pub fn choices(&self) -> Vec<&str> {
        let text = |&i: &usize| self.question.choices[i].as_str();
        self.order.iter().map(text).collect()
    }

    /// Rang affiché de la bonne réponse.
    pub fn right(&self) -> usize {
        let found = self.order.iter().position(|&i| i == self.question.answer);
        found.expect("réponse contrôlée à la lecture")
    }

    /// Pourquoi ce choix affiché est faux ; rien pour la bonne réponse.
    pub fn why_wrong(&self, shown: usize) -> Option<&str> {
        let i = *self.order.get(shown)?;
        (i != self.question.answer).then_some(&self.question.why_wrong[i])
    }
}

/// Classement d'un thème, du plus faible au mieux su.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    ToLearn,
    ToReview,
    Known,
}

impl Level {
    pub fn of(right: usize, asked: usize) -> Self {
        match right {
            0 => Self::ToLearn,
            n if n < asked => Self::ToReview,
            _ => Self::Known,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Memory {
    /// Version de la question : corrigée depuis, elle redevient nouvelle.
    version: u32,
    /// Rang du prochain délai.
    step: usize,
    due: Date,
    last: Date,
    right: bool,
    /// Bonnes réponses encore attendues après une erreur.
    to_confirm: u8,
}

impl Memory {
    /// Une réponse datée dans le futur vient d'une horloge fausse : son échéance ne vaut rien.
    fn is_due(&self, today: Date) -> bool {
        self.due <= today || self.last > today
    }
}

/// Progression de l'élève, par question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    schema: u32,
    questions: BTreeMap<String, Memory>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            schema: 1,
            questions: BTreeMap::new(),
        }
    }
}

impl Progress {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let p: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        p.check()?;
        Ok(p)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let steps = self.questions.values().all(|m| m.step < INTERVALS.len());
        let good = self.schema == 1 && steps;
        good.then_some(())
            .ok_or_else(|| "progression d'une autre version, ou abîmée".into())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("structure toujours représentable en JSON")
    }

    fn memory(&self, q: &Question) -> Option<&Memory> {
        let m = self.questions.get(&q.meta.id)?;
        (m.version == q.meta.version).then_some(m)
    }

    /// Jour où revoir cette question ; rien si elle est nouvelle.
    pub fn due(&self, q: &Question) -> Option<Date> {
        self.memory(q).map(|m| m.due)
    }

    /// Note une réponse suivie de sa correction.
    pub fn answer(&mut self, q: &Question, right: bool, today: Date) {
        let new = Memory {
            version: q.meta.version,
            step: 0,
            due: today,
            last: today,
            right,
            to_confirm: 0,
        };
        let mut m = self.memory(q).cloned().unwrap_or(new);
        if !right {
            m.step = 0;
            m.due = today.plus_days(INTERVALS[0]);
            m.to_confirm = TO_CONFIRM;
        } else {
            // Avant l'échéance, une bonne réponse ne l'éloigne pas.
            if m.is_due(today) {
                m.due = today.plus_days(INTERVALS[m.step]);
                m.step = (m.step + 1).min(INTERVALS.len() - 1);
            }
            m.to_confirm = m.to_confirm.saturating_sub(1);
        }
        (m.last, m.right) = (today, right);
        self.questions.insert(q.meta.id.clone(), m);
    }

    /// Note une réponse au diagnostic, sans correction montrée : ratée, elle revient aussitôt.
    pub fn diagnose(&mut self, q: &Question, right: bool, today: Date) {
        self.answer(q, right, today);
        if let Some(m) = self.questions.get_mut(&q.meta.id).filter(|_| !right) {
            m.due = m.last;
        }
    }
}

impl Bank {
    /// Questions en service dont la dernière réponse était fausse.
    pub fn missed(&self, progress: &Progress) -> impl Iterator<Item = &Question> {
        let wrong = |q: &&Question| progress.memory(q).is_some_and(|m| !m.right);
        self.asked(progress).filter(wrong)
    }

    /// Questions en service, sauf la réserve que l'élève n'a pas encore vue.
    fn asked(&self, progress: &Progress) -> impl Iterator<Item = &Question> {
        let all = self.questions().iter();
        all.filter(|q| q.meta.status != Status::Withdrawn)
            .filter(|q| q.pool == Pool::Revision || progress.questions.contains_key(&q.meta.id))
    }

    /// Deux questions par thème en A1/A3, quatre en A2, dans un ordre tiré au sort.
    pub fn diagnostic(&self, seed: u64) -> Vec<&Question> {
        let each = match self.exam() {
            Exam::A1A3 => 2,
            Exam::A2 => 4,
        };
        let mut all: Vec<_> = self.asked(&Progress::default()).collect();
        all.sort_by_key(|q| rank(seed, &q.meta.id, 0));
        let mut taken = [0; Topic::ALL.len()];
        all.retain(|q| {
            let n = &mut taken[q.meta.topic as usize];
            *n += 1;
            *n <= each
        });
        all
    }

    /// Questions à voir ce jour : ratées, puis échues, puis nouvelles des thèmes faibles.
    pub fn review(
        &self,
        progress: &Progress,
        today: Date,
        seed: u64,
        topic: Option<Topic>,
    ) -> Vec<&Question> {
        let level = |t: Topic| {
            let seen = self.asked(progress).filter(|q| q.meta.topic == t);
            let seen: Vec<_> = seen.filter_map(|q| progress.memory(q)).collect();
            Level::of(seen.iter().filter(|m| m.right).count(), seen.len())
        };
        let levels = Topic::ALL.map(level);
        let mut list: Vec<_> = self
            .asked(progress)
            .filter(|q| topic.is_none_or(|t| t == q.meta.topic))
            .filter(|q| progress.memory(q).is_none_or(|m| m.is_due(today)))
            .collect();
        list.sort_by_cached_key(|q| {
            let m = progress.memory(q);
            (
                Reverse(m.is_some_and(|m| m.to_confirm > 0)),
                // Les nouvelles, sans échéance, après les autres.
                m.is_none(),
                m.map(|m| m.due),
                levels[q.meta.topic as usize],
                rank(seed, &q.meta.id, 0),
            )
        });
        list
    }

    /// Début de `review`, avec quelques nouvelles à la fin.
    pub fn session(
        &self,
        progress: &Progress,
        today: Date,
        seed: u64,
        topic: Option<Topic>,
    ) -> Vec<&Question> {
        let list = self.review(progress, today, seed, topic);
        let (new, mut seen): (Vec<_>, Vec<_>) =
            list.into_iter().partition(|q| progress.memory(q).is_none());
        seen.truncate(SESSION - new.len().min(NEW));
        seen.extend(new);
        seen.truncate(SESSION);
        seen
    }

    /// Première échéance des questions déjà vues.
    pub fn next_review(&self, progress: &Progress, topic: Option<Topic>) -> Option<Date> {
        let list = self
            .asked(progress)
            .filter(|q| topic.is_none_or(|t| t == q.meta.topic));
        list.filter_map(|q| progress.due(q)).min()
    }
}
