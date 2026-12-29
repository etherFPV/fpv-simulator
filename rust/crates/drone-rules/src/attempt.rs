//! Essais d'une leçon : du décollage à la réussite ou à l'échec, puis un conseil.
use crate::Reasons;
use crate::lesson::{Condition, FlightMode, Lesson, Measure, Text};
use crate::measure::{Crossed, Meter, Rule, Sight};
use std::sync::Arc;

/// Pas désarmés de suite permis pendant un essai [Supposé] : 5 s pour réarmer.
const OFF_STEPS: u32 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Crash,
    /// La personne de la leçon, touchée même doucement.
    Person,
    TimeUp,
    /// Une condition d'échec de l'étape.
    Failed,
    LeftMap,
    Respawned,
    ModeChanged,
    /// Désarmé plus de 5 s, sauf pendant une étape qui demande de se poser.
    Disarmed,
    /// Météo ou dégâts changés pendant l'essai.
    Refused,
    /// Betaflight arrêté ou muet.
    Betaflight,
    /// Calcul du vol impossible.
    Unstable,
}

/// Pourquoi le drone revient au départ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Return {
    /// Par le joueur, ou par les règles.
    Asked,
    Betaflight,
    Unstable,
}

impl Outcome {
    /// Faux : l'élève n'y est pour rien, l'essai n'est ni gardé, ni compté dans un conseil.
    pub fn counts(self) -> bool {
        !matches!(self, Self::Refused | Self::Betaflight | Self::Unstable)
    }

    /// Le fait seul, quand aucun conseil ne va. `None` : réussite.
    fn fact(self) -> Option<[&'static str; 2]> {
        Some(match self {
            Self::Success => return None,
            Self::Crash => [
                "Choc trop fort : ralentis avant de toucher quelque chose.",
                "Hard hit: slow down before you touch anything.",
            ],
            Self::Person => [
                "Tu as touché la personne : c'est une faute. Garde tes distances.",
                "You hit the person: this is a fault. Keep your distance.",
            ],
            Self::TimeUp => [
                "Le temps est fini avant la fin de la consigne : recommence.",
                "Time ran out before the task was done: try again.",
            ],
            Self::Failed => [
                "Consigne manquée : relis-la, puis recommence.",
                "Task missed: read it again, then retry.",
            ],
            Self::LeftMap => [
                "Tu es sorti du terrain : fais demi-tour plus tôt.",
                "You left the field: turn back sooner.",
            ],
            Self::Respawned => [
                "Retour au départ avant la fin : l'essai s'arrête là.",
                "Back to the start before the end: this try stops there.",
            ],
            Self::ModeChanged => [
                "Le mode de vol a changé : garde le même jusqu'à la fin.",
                "The flight mode changed: keep the same one to the end.",
            ],
            Self::Disarmed => [
                "Les moteurs sont coupés : arme et recommence.",
                "The motors are off: arm and try again.",
            ],
            Self::Refused => [
                "La météo ou les dégâts ont changé : cet essai ne compte pas.",
                "Weather or damage changed: this try does not count.",
            ],
            Self::Betaflight => [
                "Betaflight s'est arrêté : cet essai ne compte pas.",
                "Betaflight stopped: this try does not count.",
            ],
            Self::Unstable => [
                "Le calcul du vol a échoué : cet essai ne compte pas.",
                "The flight could not be computed: this try does not count.",
            ],
        })
    }
}

impl Lesson {
    /// Ce qu'il faut dire à l'élève après un échec : le conseil, sinon ce qui a arrêté l'essai.
    pub fn explain(&self, outcome: Outcome, advice: Option<u32>) -> Option<Text> {
        let [fr, en] = outcome.fact()?.map(String::from);
        let advice = advice.and_then(|k| self.advice.get(k as usize));
        Some(advice.map_or(Text { fr, en }, |a| a.text.clone()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonEvent {
    /// Cette étape commence ; la première commence au décollage.
    Step { index: u32 },
    TryEnd {
        outcome: Outcome,
        /// Rang du conseil, seulement après un échec.
        advice: Option<u32>,
        /// Vu dans `seen` des `of` derniers essais.
        seen: u8,
        of: u8,
    },
    /// Personne touchée hors d'un essai, souvent juste après sa fin : le drone vole encore. Dit une
    /// fois par essai.
    Person,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LessonView {
    /// Étape de l'essai en cours. `None` : pas décollé, ou essai fini.
    pub step: Option<u32>,
    /// Interrupteur de mode de vol à changer : aucun essai ne partira.
    pub wrong_flight: bool,
    /// Conditions refusées en leçon, dégâts compris : aucun essai ne partira.
    pub refused: Reasons,
    /// Tout est bon maintenant, mais pas au décollage : se poser et désarmer d'abord.
    pub land_first: bool,
}

/// Ce que les règles communes ont vu pendant ce pas.
pub(crate) struct Facts {
    pub sight: Sight,
    pub takeoff: bool,
    pub crashed: bool,
    pub person: bool,
    pub left_map: bool,
    pub armed: bool,
    pub assisted: bool,
}

enum State {
    /// Posé, ou décollé dans de mauvaises conditions.
    Waiting,
    Running {
        step: usize,
        steps: u32,
        /// Pas désarmés de suite.
        off_steps: u32,
        assisted: bool,
    },
    Done,
}

struct Stage {
    success: Vec<Rule>,
    fail: Vec<Rule>,
    /// Demande de se poser : couper les moteurs y est normal.
    landing: bool,
}

struct Tip {
    /// Seule étape où il est regardé.
    step: Option<usize>,
    when: Rule,
    /// Vrai à un moment de cet essai.
    seen: bool,
    /// Un bit par essai, le dernier en bas.
    past: u32,
}

pub(crate) struct Class {
    lesson: Arc<Lesson>,
    stages: Vec<Stage>,
    tips: Vec<Tip>,
    tries: u32,
    limit_steps: u32,
    refused: Reasons,
    assisted: bool,
    state: State,
    /// En vol, décollé sans pouvoir démarrer l'essai.
    missed: bool,
    /// Personne déjà dite touchée depuis le début de l'essai ou le retour au départ.
    touched: bool,
    meter: Meter,
    event: Option<LessonEvent>,
}

impl Class {
    pub fn new(lesson: Arc<Lesson>) -> Self {
        let rules = |all: &[Condition]| all.iter().map(|c| Rule::new(c, &lesson.zones)).collect();
        let stages = lesson.steps.iter().map(|s| Stage {
            success: rules(&s.success),
            fail: rules(&s.fail),
            landing: s.success.iter().any(|c| c.measure == Measure::Landed),
        });
        let tips = lesson.advice.iter().map(|a| Tip {
            step: a.step.map(|n| n as usize - 1),
            when: Rule::new(&a.when, &lesson.zones),
            seen: false,
            past: 0,
        });
        Self {
            stages: stages.collect(),
            tips: tips.collect(),
            tries: 0,
            limit_steps: (lesson.time_limit_s * 1e3).round() as u32,
            refused: Reasons::default(),
            assisted: false,
            state: State::Waiting,
            missed: false,
            touched: false,
            meter: Meter::new(Sight::default()),
            event: None,
            lesson,
        }
    }

    pub fn refuse(&mut self, why: Reasons) {
        self.refused = why;
        if self.is_running() && why != Reasons::default() {
            self.end(Outcome::Refused);
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    /// Aucun essai compté.
    pub fn is_new(&self) -> bool {
        self.tries == 0
    }

    pub fn take_event(&mut self) -> Option<LessonEvent> {
        self.event.take()
    }

    pub fn view(&self) -> LessonView {
        LessonView {
            step: match self.state {
                State::Running { step, .. } => Some(step as u32),
                _ => None,
            },
            wrong_flight: !self.is_running() && !self.right_flight(),
            refused: self.refused,
            land_first: self.missed && self.is_ready(),
        }
    }

    /// Un décollage maintenant démarrerait l'essai.
    fn is_ready(&self) -> bool {
        matches!(self.state, State::Waiting)
            && self.right_flight()
            && self.refused == Reasons::default()
    }

    fn right_flight(&self) -> bool {
        match self.lesson.flight {
            FlightMode::Any => true,
            FlightMode::Angle => self.assisted,
            FlightMode::Acro => !self.assisted,
        }
    }

    /// Après chaque pas en vol. `gates` : plans coupés pendant ce pas.
    pub fn step(&mut self, f: &Facts, gates: &[Crossed]) {
        self.assisted = f.assisted;
        let State::Running {
            step,
            steps,
            off_steps,
            assisted,
        } = &mut self.state
        else {
            self.missed &= f.armed;
            if f.person && !self.touched {
                self.touched = true;
                self.event = Some(LessonEvent::Person);
            }
            if f.takeoff && self.is_ready() {
                self.begin(f.sight);
            } else if f.takeoff {
                self.missed = true;
            }
            return;
        };
        *steps += 1;
        *off_steps = if f.armed { 0 } else { *off_steps + 1 };
        let off = *off_steps > OFF_STEPS;
        let (index, late, changed) = (*step, *steps >= self.limit_steps, *assisted != f.assisted);
        let zones = &self.lesson.zones;
        self.meter.see(f.sight, gates);
        for t in &mut self.tips {
            if t.step.is_none_or(|n| n == index) {
                t.seen |= t.when.see(&self.meter, zones);
            }
        }
        // Toutes suivies à chaque pas : leur durée en dépend.
        let count = |rules: &mut [Rule]| {
            let on = rules.iter_mut().map(|r| r.see(&self.meter, zones));
            on.filter(|on| *on).count()
        };
        let stage = &mut self.stages[index];
        let failed = count(&mut stage.fail) > 0;
        let done = count(&mut stage.success) == stage.success.len();
        let landing = stage.landing;
        let last = index + 1 == self.stages.len();
        let cut = !f.armed && !landing;
        // Moteurs coupés : la chute qui suit n'est pas une faute de pilotage.
        let fallen = f.crashed || f.left_map || failed || late;
        if f.person {
            self.touched = true;
            self.end(Outcome::Person);
        } else if changed {
            self.end(Outcome::ModeChanged);
        } else if cut && (off || fallen) {
            self.end(Outcome::Disarmed);
        } else if f.crashed {
            self.end(Outcome::Crash);
        } else if f.left_map {
            self.end(Outcome::LeftMap);
        } else if failed {
            self.end(Outcome::Failed);
        } else if done && last {
            self.end(Outcome::Success);
        } else if late {
            self.end(Outcome::TimeUp);
        } else if done {
            self.enter(index + 1);
        }
    }

    pub fn respawned(&mut self, why: Return) {
        if self.is_running() {
            self.end(match why {
                Return::Asked => Outcome::Respawned,
                Return::Betaflight => Outcome::Betaflight,
                Return::Unstable => Outcome::Unstable,
            });
        }
        self.state = State::Waiting;
        self.missed = false;
        self.touched = false;
    }

    fn begin(&mut self, now: Sight) {
        self.state = State::Running {
            step: 0,
            steps: 0,
            off_steps: 0,
            assisted: self.assisted,
        };
        self.touched = false;
        self.meter = Meter::new(now);
        for t in &mut self.tips {
            t.seen = false;
        }
        self.enter(0);
    }

    /// Compteurs et mesures repartent de zéro ; un conseil déjà vrai le reste.
    fn enter(&mut self, index: usize) {
        if let State::Running { step, .. } = &mut self.state {
            *step = index;
        }
        self.meter.restart();
        let stage = &mut self.stages[index];
        let rules = stage.success.iter_mut().chain(&mut stage.fail);
        rules
            .chain(self.tips.iter_mut().map(|t| &mut t.when))
            .for_each(Rule::restart);
        self.event = Some(LessonEvent::Step {
            index: index as u32,
        });
    }

    /// Une seule raison est donnée, la plus sûre d'abord :
    /// 0. la personne touchée : aucune autre faute ne compte autant, seul le fait est dit ;
    /// 1. une cause hors pilotage (moteurs coupés, mode de vol, réapparition, conditions) ;
    /// 2. sinon une faute vue dans cet essai, dans l'ordre du fichier ; une habitude (`count` de
    ///    plus d'un essai) ne parle que si sa faute est encore dans cet essai ;
    /// 3. sinon le fait seul (voir [`Lesson::explain`]).
    fn end(&mut self, outcome: Outcome) {
        self.state = State::Done;
        let (mut advice, mut seen, mut of) = (None, 0, 0);
        let counted = outcome.counts();
        self.tries = self.tries.saturating_add(counted.into());
        let advised = matches!(
            outcome,
            Outcome::Crash | Outcome::TimeUp | Outcome::Failed | Outcome::LeftMap
        );
        let tips = self.tips.iter_mut().zip(&self.lesson.advice);
        for (k, (t, a)) in tips.enumerate().filter(|_| counted) {
            t.past = t.past << 1 | u32::from(t.seen);
            let times = (t.past & ((1 << a.last) - 1)).count_ones() as u8;
            if advised && advice.is_none() && t.seen && times >= a.count {
                (advice, seen) = (Some(k as u32), times);
                of = self.tries.min(a.last.into()) as u8;
            }
        }
        self.event = Some(LessonEvent::TryEnd {
            outcome,
            advice,
            seen,
            of,
        });
    }
}
