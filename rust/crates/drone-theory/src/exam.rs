//! Examen blanc : tirage, temps, copie, réserve de questions neuves, critère « prêt ».
use crate::learn::rank;
use crate::{Bank, Date, Exam, Pool, Progress, Question, Status, Topic, draw};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Format des examens réels. A1/A3 : règlement (UE) 2019/947, UAS.OPEN.020(4)(b), qui demande des
/// questions « dûment réparties » sans donner leur nombre par thème. A2 : guide du candidat,
/// version 1.4.
impl Exam {
    const ALL: [Self; 2] = [Self::A1A3, Self::A2];

    /// Questions posées dans ce thème.
    pub fn quota(topic: Topic) -> usize {
        match topic {
            Topic::Meteorologie | Topic::Performances | Topic::RisqueSol => 10,
            Topic::Securite | Topic::EspaceAerien | Topic::Reglementation | Topic::Procedures => 5,
            _ => 4,
        }
    }

    pub fn size(self) -> usize {
        self.topics().iter().map(|&t| Self::quota(t)).sum()
    }

    /// Bonnes réponses demandées : 75 %, arrondi au-dessus.
    pub fn pass(self) -> usize {
        (self.size() * 3).div_ceil(4)
    }

    /// Durée ; rien si elle n'est pas limitée.
    pub fn seconds(self) -> Option<u64> {
        (self == Self::A2).then_some(3600)
    }
}

/// Conseil A1/A3 : l'examen officiel est gratuit, autant le passer dès ce résultat sur 40.
const READY_A1A3: usize = 34;
/// Critère « prêt » de l'A2 : deux des trois derniers examens à 26, sans question déjà vue, dont un
/// de moins de 14 jours.
const READY: usize = 26;
const READY_TOPIC: usize = 7;
const READY_DAYS: i64 = 14;
const LAST: usize = 3;

/// Pourquoi l'examen blanc ne peut pas commencer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// Jour courant avant une vérification du contenu.
    WrongClock,
    /// Pas assez de questions à jour dans ce thème : le nombre trouvé, deux variantes ne comptant
    /// qu'une fois.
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

    /// L'examen dont la copie a cette taille, contrôlée à la lecture.
    fn exam(&self) -> Option<Exam> {
        let mut all = Exam::ALL.into_iter();
        all.find(|e| e.size() == self.questions.len())
    }

    /// Questions déjà posées ; en A2, aussi celles ouvertes à la révision.
    pub fn seen(&self) -> usize {
        self.questions.iter().filter(|a| !a.fresh).count()
    }

    /// Secondes restantes ; rien si la durée n'est pas limitée.
    pub fn left(&self) -> Option<u64> {
        let all = self.exam()?.seconds()?;
        Some(all.saturating_sub(self.used))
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

/// Examens que ces questions d'un thème peuvent remplir, à `quota` par examen, sans répétition ni
/// deux variantes ensemble : ceux de la réserve seule, puis ceux qui restent possibles ensuite avec toutes les questions.
fn exams(sizes: &Sizes, quota: usize) -> [usize; 2] {
    let sum = |part: &dyn Fn(&[usize; 2]) -> usize| sizes.values().map(part).sum::<usize>();
    let most = |fits: &dyn Fn(usize) -> bool| (1..=sum(&|s| s[0] + s[1])).rev().find(|&n| fits(n));
    // Une famille sert au plus une fois par examen.
    let fresh = most(&|n| sum(&|s| s[0].min(n)) >= quota * n).unwrap_or(0);
    let rest = most(&|n| {
        // Les premiers examens prennent d'abord les variantes en trop pour les suivants.
        let spare = sum(&|s| s[0].min(fresh).min((s[0] + s[1]).saturating_sub(n)));
        let taken = (quota * fresh).saturating_sub(spare);
        sum(&|s| (s[0] + s[1]).min(n)) >= quota * n + taken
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
    /// Dans l'ordre des thèmes de l'examen : leur nombre dit lequel.
    marks: Vec<Mark>,
}

impl Attempt {
    fn exam(&self) -> Option<Exam> {
        let mut all = Exam::ALL.into_iter();
        all.find(|e| e.topics().len() == self.marks.len())
    }

    /// Chaque note tient dans le nombre de questions de son thème.
    fn possible(&self) -> bool {
        let fits = |(t, m): (&Topic, &Mark)| m.right.max(m.fresh) <= Exam::quota(*t);
        self.exam()
            .is_some_and(|e| e.topics().iter().zip(&self.marks).all(fits))
    }

    pub fn day(&self) -> Date {
        self.day
    }

    pub fn right(&self) -> usize {
        self.marks.iter().map(|m| m.right).sum()
    }

    /// Questions déjà posées ; en A2, aussi celles ouvertes à la révision. Une seule, et la note ne
    /// prouve plus rien : on peut les savoir par cœur.
    pub fn seen(&self) -> usize {
        let all = self.exam().map_or(0, Exam::size);
        all - self.marks.iter().map(|m| m.fresh).sum::<usize>()
    }

    /// Toutes les questions étaient relues.
    pub fn reviewed(&self) -> bool {
        self.reviewed
    }

    pub fn passed(&self) -> bool {
        self.exam().is_some_and(|e| self.right() >= e.pass())
    }

    /// Bonnes réponses par thème.
    pub fn topics(&self) -> impl Iterator<Item = (Topic, usize)> {
        let topics = self.exam().map_or(&[][..], Exam::topics).iter().copied();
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

/// Parcours d'un élève pour un examen : révisions, questions déjà posées, examens blancs.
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
        let full = c.running.iter().all(|r| r.exam().is_some());
        if c.schema != 1 || !full || !c.exams.iter().all(Attempt::possible) {
            return Err("parcours d'une autre version, ou abîmé".into());
        }
        Ok(c)
    }

    /// Progression A1/A3 écrite avant l'examen blanc : ses révisions sont gardées.
    pub fn from_old_json(text: &str) -> Result<Self, String> {
        Ok(Self {
            progress: Progress::from_json(text)?,
            ..Self::default()
        })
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
        let open = q.meta.exam == Exam::A2 && q.pool == Pool::Revision;
        !open && !self.asked.contains_key(&q.meta.id)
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

    /// Le nombre voulu par thème, sans deux variantes. D'abord les jamais posées, réserve en tête ;
    /// ensuite les plus anciennes.
    fn draw_exam<'a>(
        &self,
        bank: &'a Bank,
        seed: u64,
        today: Date,
    ) -> Result<Vec<&'a Question>, Closed> {
        if bank.in_use().any(|m| m.checked_on > today) {
            return Err(Closed::WrongClock);
        }
        let mut all = Vec::with_capacity(bank.exam().size());
        for &t in bank.exam().topics() {
            let quota = Exam::quota(t);
            let mut list = self.unasked(bank, t, today);
            // Une famille qui a encore une variante pour chaque examen possible passe devant, puis
            // celles qui en ont trop : sinon, un examen neuf promis serait perdu.
            let sizes = sizes(&list);
            let [fresh, rest] = exams(&sizes, quota);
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
            if list.len() < quota {
                return Err(Closed::TooFew(t, list.len()));
            }
            list.truncate(quota);
            all.append(&mut list);
        }
        // Thèmes mêlés.
        all.sort_by_cached_key(|q| rank(seed, &q.meta.id, 1));
        Ok(all)
    }

    /// Compte le temps jusqu'à `now` ; rend les secondes restantes, zéro sans examen, rien si la
    /// durée n'est pas limitée.
    pub fn tick(&mut self, now: u64) -> Option<u64> {
        let Some(r) = &mut self.running else {
            return Some(0);
        };
        r.used += now.saturating_sub(r.clock);
        r.clock = now;
        r.left()
    }

    /// Note le choix affiché `shown` à la question `n`. Refusé une fois le temps écoulé.
    pub fn choose(&mut self, n: usize, shown: usize, now: u64) -> bool {
        let left = self.tick(now);
        let asked = self.running.as_mut().and_then(|r| r.questions.get_mut(n));
        let Some(asked) = asked.filter(|_| left != Some(0)) else {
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
        let topics = bank.exam().topics();
        let mut marks = vec![Mark::default(); topics.len()];
        let mut missed = Vec::new();
        let mut reviewed = true;
        for (q, asked) in questions.into_iter().zip(&running.questions) {
            let right = asked.answer == Some(draw(q, running.seed).right());
            let topic = topics.iter().position(|t| *t == q.meta.topic);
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
    /// Aucun en A1/A3, qui n'a pas de réserve.
    pub fn fresh_exams(&self, bank: &Bank, today: Date) -> usize {
        let fresh = |[fresh, _]: [usize; 2]| fresh;
        self.left_by_topic(bank, today)
            .map(fresh)
            .min()
            .unwrap_or(0)
    }

    fn left_by_topic(&self, bank: &Bank, today: Date) -> impl Iterator<Item = [usize; 2]> {
        let left = move |&t| exams(&sizes(&self.unasked(bank, t, today)), Exam::quota(t));
        bank.exam().topics().iter().map(left)
    }

    /// Critère « prêt d'après nos questions ». Jamais une promesse de réussite. En A1/A3, l'examen
    /// officiel est gratuit et sans limite d'essais : un seul bon résultat suffit.
    pub fn readiness(&self, bank: &Bank, today: Date) -> Readiness {
        if bank.in_use().any(|m| m.status == Status::Draft) {
            return Readiness::Unreviewed;
        }
        let last = &self.exams[self.exams.len().saturating_sub(LAST)..];
        if !last.is_sorted_by_key(|a| a.day) || last.last().is_some_and(|a| a.day > today) {
            return Readiness::WrongClock;
        }
        if bank.exam() == Exam::A1A3 {
            let good = |a: &Attempt| a.reviewed && a.right() >= READY_A1A3;
            return match last.last() {
                Some(a) if good(a) => Readiness::Ready,
                _ => Readiness::NotYet,
            };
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
