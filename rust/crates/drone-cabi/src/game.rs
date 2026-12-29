//! Tableau du chronomètre, côté jeu : meilleurs temps de la session et écarts, tirés des
//! événements. Un événement perdu rend le tour sans écart, jamais faux.
use crate::types::*;
use drone_runtime::{Device, Flight, GameEvent, LessonEvent, Outcome, Reasons, Record, Timed};
use std::sync::Arc;

/// Deux temps ne se comparent que volés de la même façon.
pub type Style = (Flight, Device);

/// Un tour, et comment il est volé jusqu'ici.
#[derive(Clone, Copy, PartialEq)]
pub struct Aim {
    pub at_ns: u64,
    pub style: Style,
}

/// Meilleur tour de la session pour un pilotage.
struct Mine {
    style: Style,
    ns: u64,
    /// `None` : des événements manquaient.
    splits: Option<Vec<u64>>,
}

#[derive(Default)]
pub struct Board {
    /// Nombre de passages d'un tour, et rang de la ligne.
    passes: usize,
    finish: usize,
    /// Temps à chaque passage depuis la ligne, ligne comprise. `None` : tour incomplet.
    splits: Option<Vec<u64>>,
    mine: Vec<Mine>,
    /// Ce que la simulation et le profil savaient avant les derniers événements : peut-être déjà
    /// le tour suivant.
    now: Option<Aim>,
    record: Option<(Aim, Arc<Record>)>,
    /// Départ du tour suivi, et son pilotage vu en dernier.
    at_ns: u64,
    style: Option<Style>,
    /// Passages du tour auquel se compare celui en cours.
    goal: Option<Vec<u64>>,
    pub last_ns: u64,
    pub best_ns: u64,
    pub best_three_ns: u64,
    pub delta_ns: Option<i64>,
    /// Passage qui a le plus coûté au dernier tour, contre le même tour que `delta_ns`.
    pub worst: Option<u32>,
}

impl Board {
    pub fn new(passes: usize, finish: usize) -> Self {
        Self {
            passes,
            finish,
            ..Self::default()
        }
    }

    /// Autres conditions : les temps d'avant ne se comparent plus.
    pub fn clear(&mut self) {
        *self = Self::new(self.passes, self.finish);
    }

    /// À donner avant [`Self::see`]. Si le pilotage du tour en cours a changé, l'écart montré ne
    /// vaut plus rien jusqu'au portique suivant.
    pub fn known(&mut self, now: Option<Aim>, record: Option<(Aim, Arc<Record>)>) {
        self.now = now;
        self.record = record.filter(|(_, r)| r.splits_ns.len() == self.passes);
        if self.splits.as_ref().is_some_and(|s| !s.is_empty()) {
            self.choose();
        }
    }

    /// À l'arrivée, le record est peut-être déjà ce tour-ci : seul compte celui donné pour ce tour.
    fn choose(&mut self) {
        let Some(now) = self.now.filter(|n| n.at_ns == self.at_ns) else {
            return;
        };
        let mine = self.mine.iter().find(|m| m.style == now.style);
        let faster = |r: &&Arc<Record>| mine.is_none_or(|m| m.splits.is_none() || r.ns < m.ns);
        let record = self.record.as_ref().filter(|(aim, _)| *aim == now);
        let record = record.map(|(_, r)| r).filter(faster);
        let goal = record.map(|r| r.splits_ns.clone());
        let goal = goal.or_else(|| mine?.splits.clone());
        self.style = Some(now.style);
        if goal != self.goal {
            self.goal = goal;
            self.delta_ns = None;
        }
    }

    /// Des événements manquent.
    pub fn lost(&mut self) {
        self.splits = None;
        self.delta_ns = None;
    }

    pub fn see(&mut self, e: &GameEvent) {
        match e {
            GameEvent::LapStart { at_ns } => {
                self.splits = Some(vec![]);
                (self.at_ns, self.style, self.goal) = (*at_ns, None, None);
            }
            GameEvent::Respawn | GameEvent::LeftMap => self.lost(),
            GameEvent::Gate { lap_ns, .. } => self.gate(*lap_ns),
            GameEvent::Lap { lap, three, .. } => self.lap(lap, three.as_ref()),
            _ => {}
        }
    }

    fn gate(&mut self, lap_ns: u64) {
        if self.splits.as_ref().is_some_and(Vec::is_empty) {
            self.choose();
        }
        // Avant la ligne, ou tour incomplet : `delta_ns` est déjà vide.
        let Some(splits) = &mut self.splits else {
            return;
        };
        let best = self.goal.as_ref().and_then(|b| b.get(splits.len()));
        self.delta_ns = best.map(|b| lap_ns as i64 - *b as i64);
        splits.push(lap_ns);
    }

    fn lap(&mut self, lap: &Timed, three: Option<&Timed>) {
        self.last_ns = lap.ns;
        let style = (lap.flight, lap.device);
        if self.style != Some(style) {
            (self.goal, self.delta_ns) = (None, None);
        }
        let whole = |s: &Vec<u64>| s.len() == self.passes && s.last() == Some(&lap.ns);
        let splits = self.splits.take().filter(whole);
        self.worst = match (&splits, &self.goal) {
            (Some(mine), Some(best)) => self.worst(mine, best),
            _ => None,
        };
        if fair(lap) {
            if self.best_ns == 0 || lap.ns < self.best_ns {
                self.best_ns = lap.ns;
            }
            let known = self.mine.iter().position(|m| m.style == style);
            if known.is_none_or(|k| lap.ns < self.mine[k].ns) {
                known.map(|k| self.mine.swap_remove(k));
                let ns = lap.ns;
                self.mine.push(Mine { style, ns, splits });
            }
        }
        if let Some(t) = three.filter(|t| fair(t))
            && (self.best_three_ns == 0 || t.ns < self.best_three_ns)
        {
            self.best_three_ns = t.ns;
        }
    }

    /// Passage dont l'approche a perdu le plus de temps.
    fn worst(&self, mine: &[u64], best: &[u64]) -> Option<u32> {
        let costs = (0..mine.len()).map(|k| {
            let part = |s: &[u64]| (s[k] - if k > 0 { s[k - 1] } else { 0 }) as i64;
            (part(mine) - part(best), k)
        });
        let (lost, rank) = costs.max()?;
        (lost > 0).then(|| ((self.finish + 1 + rank) % self.passes) as u32)
    }
}

/// Une simulation ralentie ou gelée fausse le temps.
fn fair(t: &Timed) -> bool {
    !t.unranked.contains(Reasons::SLOWED) && !t.unranked.contains(Reasons::FROZEN)
}

/// `object`, `data` et texte d'un événement. `board` l'a déjà vu.
pub fn describe(e: &GameEvent, board: &Board) -> (u64, [f64; 8], &'static str) {
    let s = |ns: u64| ns as f64 * 1e-9;
    let flag = |on: bool| f64::from(u8::from(on));
    let state = |t: &Timed| {
        let assisted = flag(t.flight == Flight::Assisted);
        [s(t.ns), f64::from(t.unranked.0), assisted]
    };
    let (object, values): (u64, Vec<f64>) = match e {
        GameEvent::Armed => (DS_GAME_ARMED, vec![]),
        GameEvent::ArmBlocked(bits) => (DS_GAME_ARM_BLOCKED, vec![f64::from(*bits)]),
        GameEvent::Disarmed => (DS_GAME_DISARMED, vec![]),
        GameEvent::Takeoff => (DS_GAME_TAKEOFF, vec![]),
        GameEvent::Crash { speed_mps } => (DS_GAME_CRASH, vec![*speed_mps]),
        GameEvent::Respawn => (DS_GAME_RESPAWN, vec![]),
        GameEvent::LapStart { .. } => (DS_GAME_LAP_START, vec![]),
        GameEvent::Gate {
            pass,
            lap_ns,
            margin_m,
        } => {
            let delta = board.delta_ns;
            let values = vec![
                f64::from(*pass),
                s(*lap_ns),
                flag(delta.is_some()),
                delta.unwrap_or(0) as f64 * 1e-9,
                flag(margin_m.is_some()),
                margin_m.unwrap_or(0.0),
            ];
            (DS_GAME_GATE, values)
        }
        GameEvent::GateMissed { pass, left_m, up_m } => {
            (DS_GAME_GATE_MISSED, vec![f64::from(*pass), *left_m, *up_m])
        }
        GameEvent::Lap { number, lap, three } => {
            let mut values = vec![f64::from(*number)];
            values.extend(state(lap));
            values.extend(three.as_ref().map_or([0.0; 3], state));
            (DS_GAME_LAP, values)
        }
        GameEvent::LeftMap => (DS_GAME_LEFT_MAP, vec![]),
        GameEvent::Upright { added_ns } => (DS_GAME_UPRIGHT, vec![s(*added_ns)]),
        GameEvent::NoRoom { home } => (DS_GAME_NO_ROOM, vec![flag(*home)]),
        GameEvent::OnBack => (DS_GAME_ON_BACK, vec![]),
        GameEvent::Lesson(LessonEvent::Step { index }) => {
            (DS_GAME_LESSON_STEP, vec![f64::from(*index)])
        }
        GameEvent::Lesson(LessonEvent::TryEnd {
            outcome,
            advice,
            seen,
            of,
        }) => {
            let outcome = match outcome {
                Outcome::Success => DS_OUTCOME_SUCCESS,
                Outcome::Crash => DS_OUTCOME_CRASH,
                Outcome::Person => DS_OUTCOME_PERSON,
                Outcome::TimeUp => DS_OUTCOME_TIME_UP,
                Outcome::Failed => DS_OUTCOME_FAILED,
                Outcome::LeftMap => DS_OUTCOME_LEFT_MAP,
                Outcome::Respawned => DS_OUTCOME_RESPAWNED,
                Outcome::ModeChanged => DS_OUTCOME_MODE_CHANGED,
                Outcome::Disarmed => DS_OUTCOME_DISARMED,
                Outcome::Refused => DS_OUTCOME_REFUSED,
                Outcome::Betaflight => DS_OUTCOME_BETAFLIGHT,
                Outcome::Unstable => DS_OUTCOME_UNSTABLE,
            };
            let values = vec![
                f64::from(outcome),
                flag(advice.is_some()),
                f64::from(*seen),
                f64::from(*of),
            ];
            (DS_GAME_LESSON_END, values)
        }
        GameEvent::Lesson(LessonEvent::Person) => (DS_GAME_LESSON_PERSON, vec![]),
    };
    let mut data = [0.0; 8];
    data[..values.len()].copy_from_slice(&values);
    // Le jeu montre tout texte reçu. Même texte en course et en vol libre. Sans texte : l'écran
    // écrit le sien, dans la langue du joueur, d'après `object` et `data`.
    let text = match e {
        GameEvent::LeftMap => {
            "Sorti de la carte : baisser l'interrupteur d'armement pour revenir au départ"
        }
        _ => "",
    };
    (object, data, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use drone_runtime::Labels;

    /// L'écran écrit sa phrase dans la langue du joueur : un texte d'ici s'y ajouterait.
    #[test]
    fn being_on_its_back_is_a_reason_without_text() {
        let upright = GameEvent::Upright {
            added_ns: 2_000_000_000,
        };
        for (event, reason, added_s) in [
            (upright, DS_GAME_UPRIGHT, 2.0),
            (GameEvent::NoRoom { home: true }, DS_GAME_NO_ROOM, 1.0),
            (GameEvent::NoRoom { home: false }, DS_GAME_NO_ROOM, 0.0),
            (GameEvent::OnBack, DS_GAME_ON_BACK, 0.0),
        ] {
            let (object, data, text) = describe(&event, &Board::default());
            assert_eq!((object, data[0], text), (reason, added_s, ""));
        }
    }

    const PASSES: usize = 4;
    const FINISH: usize = 1;
    /// Temps à chaque passage, par tour.
    const LAPS: [[u64; PASSES]; 4] = [
        [100, 200, 300, 400],
        [90, 170, 300, 390],
        [95, 210, 290, 380],
        [100, 180, 280, 395],
    ];

    fn timed(ns: u64) -> Timed {
        Timed {
            ns,
            flight: Flight::Acro,
            device: Device::Radio,
            unranked: Reasons::default(),
        }
    }

    /// Quatre tours, avec le tour et le rang de chaque portique.
    fn events() -> Vec<(GameEvent, Option<(usize, usize)>)> {
        let mut all = vec![(GameEvent::LapStart { at_ns: 0 }, None)];
        for (n, lap) in LAPS.iter().enumerate() {
            for (rank, lap_ns) in lap.iter().enumerate() {
                let gate = GameEvent::Gate {
                    pass: ((FINISH + 1 + rank) % PASSES) as u32,
                    lap_ns: *lap_ns,
                    margin_m: None,
                };
                all.push((gate, Some((n, rank))));
            }
            let sum = |from: usize| LAPS[from..=n].iter().map(|l| l[PASSES - 1]).sum();
            let three = (n >= 2).then(|| timed(sum(n - 2)));
            let number = n as u32 + 1;
            let lap = timed(lap[PASSES - 1]);
            all.push((GameEvent::Lap { number, lap, three }, None));
            all.push((
                GameEvent::LapStart {
                    at_ns: number.into(),
                },
                None,
            ));
        }
        all
    }

    fn tell(b: &mut Board, gate: Option<(usize, usize)>) {
        if let Some((lap, _)) = gate {
            let at_ns = lap as u64;
            b.known(Some(Aim { at_ns, style: ACRO }), None);
        }
    }

    #[test]
    fn best_times_and_deltas() {
        let mut b = Board::new(PASSES, FINISH);
        let (mut deltas, mut worst) = (vec![], vec![]);
        for (e, gate) in events() {
            tell(&mut b, gate);
            b.see(&e);
            if gate.is_some() {
                deltas.push(b.delta_ns);
            }
            if matches!(e, GameEvent::Lap { .. }) {
                worst.push(b.worst);
            }
        }
        let some = |d: [i64; 4]| d.map(Some);
        let expected = [
            [None; 4],
            some([-10, -30, 0, -10]),
            some([5, 40, -10, -10]),
            some([5, -30, -10, 15]),
        ];
        assert_eq!(deltas, expected.concat());
        // Rang du passage, pas rang depuis la ligne.
        assert_eq!(worst, [None, Some(0), Some(3), Some(1)]);
        assert_eq!((b.last_ns, b.best_ns, b.best_three_ns), (395, 380, 1165));
        b.clear();
        assert_eq!((b.last_ns, b.best_ns, b.best_three_ns), (0, 0, 0));
    }

    /// Chaque suite d'événements perdue, une à une : un écart montré est toujours juste.
    #[test]
    fn lost_event_gives_no_delta() {
        let all = events();
        let mut shown = 0;
        for from in 0..all.len() {
            for to in from + 1..=all.len() {
                let mut b = Board::new(PASSES, FINISH);
                for (k, (e, gate)) in all.iter().enumerate() {
                    if k == from {
                        b.lost();
                    }
                    if (from..to).contains(&k) {
                        continue;
                    }
                    tell(&mut b, *gate);
                    b.see(e);
                    let (Some((lap, rank)), Some(delta)) = (gate, b.delta_ns) else {
                        continue;
                    };
                    let best = LAPS.iter().find(|l| l[PASSES - 1] == b.best_ns).unwrap();
                    let right = LAPS[*lap][*rank] as i64 - best[*rank] as i64;
                    assert_eq!(delta, right, "perdus : {from} à {to}");
                    shown += 1;
                }
            }
        }
        assert!(shown > 500, "{shown}");
    }

    fn record(splits: [u64; PASSES]) -> Arc<Record> {
        Arc::new(Record {
            ns: splits[PASSES - 1],
            unix_s: 0,
            splits_ns: splits.to_vec(),
            unranked: vec![],
            ghost: None,
            labels: Labels::default(),
        })
    }

    const ACRO: Style = (Flight::Acro, Device::Radio);
    const HELPED: Style = (Flight::Assisted, Device::Radio);

    /// Record à battre dans le tour parti à `at_ns`.
    fn beat(at_ns: u64, style: Style, splits: [u64; PASSES]) -> Option<(Aim, Arc<Record>)> {
        Some((Aim { at_ns, style }, record(splits)))
    }

    /// Écart à chaque portique de `lap`, parti à 7 en Acro. `tell` : ce que la session sait avant
    /// ce portique.
    fn deltas(
        b: &mut Board,
        lap: [u64; PASSES],
        tell: impl Fn(&mut Board, usize),
    ) -> [Option<i64>; PASSES] {
        b.see(&GameEvent::LapStart { at_ns: 7 });
        std::array::from_fn(|k| {
            tell(b, k);
            let pass = ((FINISH + 1 + k) % PASSES) as u32;
            b.see(&GameEvent::Gate {
                pass,
                lap_ns: lap[k],
                margin_m: None,
            });
            b.delta_ns
        })
    }

    fn lap(b: &mut Board, ns: u64, style: Style) {
        let lap = Timed {
            flight: style.0,
            device: style.1,
            ..timed(ns)
        };
        b.see(&GameEvent::Lap {
            number: 1,
            lap,
            three: None,
        });
    }

    const RECORD: [u64; PASSES] = [101, 198, 301, 405];
    const FLOWN: [u64; PASSES] = [100, 200, 300, 400];

    #[test]
    fn deltas_against_the_record_of_the_lap() {
        let now = |at_ns| Some(Aim { at_ns, style: ACRO });
        let mut b = Board::new(PASSES, FINISH);
        let seen = deltas(&mut b, FLOWN, |b, _| b.known(now(7), beat(7, ACRO, RECORD)));
        assert_eq!(seen, [-1, 2, -1, -5].map(Some));
        // À l'arrivée, la session en est déjà au tour suivant : le record battu est ce tour-ci.
        let mut b = Board::new(PASSES, FINISH);
        let seen = deltas(&mut b, FLOWN, |b, k| match k {
            0..3 => b.known(now(7), beat(7, ACRO, RECORD)),
            _ => b.known(now(8), beat(8, ACRO, FLOWN)),
        });
        assert_eq!(seen, [-1, 2, -1, -5].map(Some));
        // Record d'un autre parcours, ou d'un autre tour.
        let mut b = Board::new(PASSES + 1, FINISH);
        let seen = deltas(&mut b, FLOWN, |b, _| b.known(now(7), beat(7, ACRO, RECORD)));
        assert_eq!(seen, [None; PASSES]);
        let mut b = Board::new(PASSES, FINISH);
        let seen = deltas(&mut b, FLOWN, |b, _| b.known(now(7), beat(6, ACRO, RECORD)));
        assert_eq!(seen, [None; PASSES]);
        // Le plus rapide des deux : ce record, ou le tour de la session.
        for (session, last) in [(410, -5), (390, 10)] {
            let mut b = Board::new(PASSES, FINISH);
            deltas(&mut b, [90, 170, 300, session], |b, _| {
                b.known(now(7), None)
            });
            lap(&mut b, session, ACRO);
            let seen = deltas(&mut b, FLOWN, |b, _| b.known(now(7), beat(7, ACRO, RECORD)));
            assert_eq!(seen[3], Some(last));
        }
    }

    /// Une aide activée en plein tour : l'écart vise le record assisté, ou rien.
    #[test]
    fn a_new_flight_mode_changes_the_goal() {
        let slow = [180, 230, 340, 440];
        let now = |style| Some(Aim { at_ns: 7, style });
        let acro = |b: &mut Board| b.known(now(ACRO), beat(7, ACRO, RECORD));
        let mut b = Board::new(PASSES, FINISH);
        // Un tour Acro de la session, plus rapide que tout : il ne compte plus non plus.
        deltas(&mut b, [50, 100, 150, 200], |b, _| b.known(now(ACRO), None));
        lap(&mut b, 200, ACRO);
        let mut b2 = Board::new(PASSES, FINISH);
        for b in [&mut b, &mut b2] {
            let seen = deltas(b, FLOWN, |b, k| {
                if k < 2 {
                    return acro(b);
                }
                if k == 2 {
                    assert!(b.delta_ns.is_some());
                    // Le jeu voit l'aide avant que le profil ait relu ses records.
                    b.known(now(HELPED), beat(7, ACRO, RECORD));
                    assert_eq!(b.delta_ns, None, "écart d'avant le changement");
                    b.known(now(HELPED), beat(7, HELPED, slow));
                    assert_eq!(b.delta_ns, None);
                }
                b.known(now(HELPED), beat(7, HELPED, slow));
            });
            assert_eq!(seen[2..], [Some(-40), Some(-40)]);
            lap(b, 400, HELPED);
            // Contre tout le record assisté : 100 au lieu de 50 vers le deuxième portique.
            assert_eq!((b.delta_ns, b.worst), (Some(-40), Some(3)));
        }
        // Sans record assisté : aucun écart.
        let seen = deltas(&mut Board::new(PASSES, FINISH), FLOWN, |b, k| match k {
            0 | 1 => acro(b),
            _ => b.known(now(HELPED), None),
        });
        assert_eq!(seen, [Some(-1), Some(2), None, None]);
        // Changement appris seulement par la fin du tour.
        let mut b = Board::new(PASSES, FINISH);
        assert_eq!(deltas(&mut b, FLOWN, |b, _| acro(b))[3], Some(-5));
        lap(&mut b, 400, HELPED);
        assert_eq!((b.delta_ns, b.worst), (None, None));
    }

    #[test]
    fn a_slowed_lap_is_not_a_best() {
        let mut b = Board::new(PASSES, FINISH);
        let slowed = Timed {
            unranked: Reasons::SLOWED,
            ..timed(5)
        };
        b.see(&GameEvent::Lap {
            number: 1,
            lap: slowed,
            three: Some(slowed),
        });
        assert_eq!((b.last_ns, b.best_ns, b.best_three_ns), (5, 0, 0));
    }
}
