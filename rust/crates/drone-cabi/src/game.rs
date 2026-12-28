//! Tableau du chronomètre, côté jeu : meilleurs temps de la session et écarts, tirés des
//! événements. Un événement perdu rend le tour sans écart, jamais faux.
use crate::types::*;
use drone_runtime::{Flight, GameEvent, Reasons, Record, Timed};
use std::sync::Arc;

#[derive(Default)]
pub struct Board {
    /// Nombre de passages d'un tour, et rang de la ligne.
    passes: usize,
    finish: usize,
    /// Temps à chaque passage depuis la ligne, ligne comprise. `None` : tour incomplet.
    splits: Option<Vec<u64>>,
    best_splits: Option<Vec<u64>>,
    /// Record du profil pour les conditions du moment.
    record: Option<Arc<Record>>,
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

    /// À donner avant [`Self::see`].
    pub fn known(&mut self, record: Option<Arc<Record>>) {
        self.record = record.filter(|r| r.splits_ns.len() == self.passes);
    }

    /// Des événements manquent.
    pub fn lost(&mut self) {
        self.splits = None;
        self.delta_ns = None;
    }

    pub fn see(&mut self, e: &GameEvent) {
        match e {
            GameEvent::LapStart { .. } => self.splits = Some(vec![]),
            GameEvent::Respawn | GameEvent::LeftMap => self.lost(),
            GameEvent::Gate { lap_ns, .. } => self.gate(*lap_ns),
            GameEvent::Lap { lap, three, .. } => self.lap(lap, three.as_ref()),
            _ => {}
        }
    }

    fn gate(&mut self, lap_ns: u64) {
        // Avant la ligne, ou tour incomplet : `delta_ns` est déjà vide.
        let Some(splits) = &mut self.splits else {
            return;
        };
        // Choisi une fois par tour : à l'arrivée, le record est peut-être déjà ce tour-ci.
        if splits.is_empty() {
            let faster = |r: &&Arc<Record>| self.best_splits.is_none() || r.ns < self.best_ns;
            let record = self.record.as_ref().filter(faster);
            self.goal = record.map(|r| r.splits_ns.clone());
            self.goal = self.goal.take().or_else(|| self.best_splits.clone());
        }
        let best = self.goal.as_ref().and_then(|b| b.get(splits.len()));
        self.delta_ns = best.map(|b| lap_ns as i64 - *b as i64);
        splits.push(lap_ns);
    }

    fn lap(&mut self, lap: &Timed, three: Option<&Timed>) {
        self.last_ns = lap.ns;
        let whole = |s: &Vec<u64>| s.len() == self.passes && s.last() == Some(&lap.ns);
        let splits = self.splits.take().filter(whole);
        self.worst = match (&splits, &self.goal) {
            (Some(mine), Some(best)) => self.worst(mine, best),
            _ => None,
        };
        if fair(lap) && (self.best_ns == 0 || lap.ns < self.best_ns) {
            self.best_ns = lap.ns;
            self.best_splits = splits;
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
    };
    let mut data = [0.0; 8];
    data[..values.len()].copy_from_slice(&values);
    // Le jeu montre tout texte reçu. Même texte en course et en vol libre.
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
    use drone_runtime::{Device, Labels};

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
            all.push((GameEvent::LapStart { at_ns: 0 }, None));
        }
        all
    }

    #[test]
    fn best_times_and_deltas() {
        let mut b = Board::new(PASSES, FINISH);
        let (mut deltas, mut worst) = (vec![], vec![]);
        for (e, gate) in events() {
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

    fn record(splits: [u64; PASSES]) -> Option<Arc<Record>> {
        Some(Arc::new(Record {
            ns: splits[PASSES - 1],
            unix_s: 0,
            splits_ns: splits.to_vec(),
            unranked: vec![],
            ghost: None,
            labels: Labels::default(),
        }))
    }

    /// Le record battu change pendant que ses derniers événements arrivent.
    #[test]
    fn deltas_against_the_record_of_the_lap_start() {
        let deltas = |before, during: Option<_>| {
            let mut b = Board::new(PASSES, FINISH);
            let mut deltas = vec![];
            for (e, gate) in events() {
                // Un tour garde le record de son premier passage.
                match gate {
                    Some((lap, 0)) if lap == 0 || during.is_none() => b.known(record(before)),
                    Some((_, 0)) => {}
                    Some(_) => b.known(during.and_then(record)),
                    None => {}
                }
                b.see(&e);
                if gate.is_some() {
                    deltas.push(b.delta_ns.unwrap());
                }
            }
            deltas[..PASSES].to_vec()
        };
        let old = [101, 198, 301, 405];
        assert_eq!(deltas(old, None), [-1, 2, -1, -5]);
        assert_eq!(deltas(old, Some([1, 2, 3, 4])), [-1, 2, -1, -5]);

        // Le plus rapide des deux : ce record, puis le tour de 380 de la session.
        let mut b = Board::new(PASSES, FINISH);
        let mut last = vec![];
        for (e, gate) in events() {
            b.known(record([90, 170, 300, 385]));
            b.see(&e);
            if let Some((_, rank)) = gate
                && rank == PASSES - 1
            {
                last.push(b.delta_ns.unwrap());
            }
        }
        assert_eq!(last, [15, 5, -5, 15]);
        // Passages d'un autre parcours : rien à comparer.
        let mut b = Board::new(PASSES + 1, FINISH);
        b.known(record(old));
        b.see(&GameEvent::LapStart { at_ns: 0 });
        b.see(&events()[1].0);
        assert_eq!(b.delta_ns, None);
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
