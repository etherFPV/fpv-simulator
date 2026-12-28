//! Course à plusieurs : passages datés de chaque place, tours et classement. Les temps, en
//! nanosecondes, partent du signal commun ; l'ordre d'arrivée des nouvelles ne compte pas.
use std::cmp::Reverse;

/// Après la première arrivée, les autres ont ce temps pour finir ; ensuite, classés aux passages.
pub const LAST_CALL_NS: u64 = 60_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Racing,
    /// Temps de course.
    Finished(u64),
    Out,
}

#[derive(Clone, Debug, Default)]
struct Seat {
    laps: u32,
    /// Passages depuis la ligne, ligne comprise ; 0 : la ligne est attendue.
    into: u32,
    /// Date de chaque passage gardé, le premier étant la ligne de départ.
    times: Vec<u64>,
    finished: bool,
    out: bool,
    last: bool,
}

#[derive(Clone, Debug)]
pub struct Contest {
    /// Passages d'un tour.
    passes: u32,
    laps: u32,
    seats: Vec<Seat>,
}

impl Contest {
    /// `passes` : passages d'un tour ; `laps` : tours à finir. Au moins 1 chacun.
    pub fn new(seats: usize, passes: u32, laps: u32) -> Self {
        assert!(passes > 0 && laps > 0, "course vide");
        Self {
            passes,
            laps,
            seats: vec![Seat::default(); seats],
        }
    }

    /// Passage attendu franchi à `ns`. Ignoré après l'arrivée, l'abandon ou la fin de la course.
    pub fn pass(&mut self, seat: usize, ns: u64) {
        let late = self.deadline().is_some_and(|end| ns > end);
        let (passes, laps) = (self.passes, self.laps);
        let s = &mut self.seats[seat];
        if late || s.out || s.finished {
            return;
        }
        s.times.truncate((s.laps * passes + s.into) as usize);
        s.times.push(ns);
        if s.into == passes {
            s.laps += 1;
            s.into = 0;
        }
        s.into += 1;
        s.finished = s.laps == laps;
    }

    /// Réapparition ou sortie de la carte : le tour en cours est à refaire depuis la ligne.
    pub fn lose_lap(&mut self, seat: usize) {
        let s = &mut self.seats[seat];
        if !s.finished {
            s.into = 0;
        }
    }

    pub fn abandon(&mut self, seat: usize) {
        self.seats[seat].out = !self.seats[seat].finished;
    }

    /// Second faux départ : dernière place, quel que soit le temps.
    pub fn penalize(&mut self, seat: usize) {
        self.seats[seat].last = true;
    }

    pub fn standing(&self, seat: usize) -> Standing {
        let s = &self.seats[seat];
        match s.times.last() {
            Some(end) if s.finished => Standing::Finished(*end),
            _ if s.out => Standing::Out,
            _ => Standing::Racing,
        }
    }

    pub fn laps(&self, seat: usize) -> u32 {
        self.seats[seat].laps
    }

    fn deadline(&self) -> Option<u64> {
        let ended = self.seats.iter().filter(|s| s.finished);
        let first = ended.filter_map(|s| s.times.last()).min();
        first.map(|ns| ns + LAST_CALL_NS)
    }

    pub fn is_over(&self, ns: u64) -> bool {
        self.deadline().is_some_and(|end| ns > end)
            || self.seats.iter().all(|s| s.finished || s.out)
    }

    fn progress(&self, seat: usize) -> usize {
        let s = &self.seats[seat];
        (s.laps * self.passes + s.into) as usize
    }

    /// De 1 au nombre de places. Même arrivée, ou même passage à la même date : même rang.
    pub fn rank(&self, seat: usize) -> u32 {
        let key = |k: usize| {
            let s = &self.seats[k];
            let done = self.progress(k);
            let at = done.checked_sub(1).map_or(0, |i| s.times[i]);
            // Tous les arrivés ont franchi autant de passages : leur date les départage.
            (s.last, Reverse(done), at)
        };
        let mine = key(seat);
        1 + (0..self.seats.len()).filter(|k| key(*k) < mine).count() as u32
    }

    /// Retard sur `other` au dernier passage franchi par les deux ; négatif : avance.
    pub fn gap(&self, seat: usize, other: usize) -> Option<i64> {
        let last = self
            .progress(seat)
            .min(self.progress(other))
            .checked_sub(1)?;
        let at = |k: usize| self.seats[k].times[last] as i64;
        Some(at(seat) - at(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000_000;

    /// Deux passages par tour, trois tours : sept passages, un toutes les `pace` ns.
    fn fly(c: &mut Contest, seat: usize, passes: std::ops::Range<u64>, pace: u64) {
        passes.for_each(|k| c.pass(seat, (k + 1) * pace));
    }

    fn ranks(c: &Contest) -> Vec<u32> {
        (0..c.seats.len()).map(|k| c.rank(k)).collect()
    }

    #[test]
    fn late_news_do_not_change_the_order() {
        let mut c = Contest::new(3, 2, 3);
        fly(&mut c, 2, 0..7, 3 * S);
        fly(&mut c, 0, 0..7, 2 * S);
        fly(&mut c, 1, 0..7, S);
        assert_eq!(ranks(&c), [2, 1, 3]);
        assert_eq!(c.standing(0), Standing::Finished(14 * S));
        assert!(c.is_over(0));
    }

    #[test]
    fn a_frozen_drone_alone_pays_for_the_freeze() {
        let mut c = Contest::new(2, 2, 3);
        for k in 0..7 {
            c.pass(0, (k + 1) * S + if k > 3 { S / 2 } else { 0 });
            c.pass(1, (k + 1) * S);
        }
        assert_eq!(c.gap(0, 1), Some(S as i64 / 2));
        assert_eq!(c.standing(1), Standing::Finished(7 * S));
        assert_eq!(ranks(&c), [2, 1]);
    }

    #[test]
    fn a_respawn_costs_the_lap_and_no_other() {
        let mut c = Contest::new(2, 2, 3);
        fly(&mut c, 0, 0..6, S);
        c.lose_lap(0);
        // Deux retours de suite n'en coûtent pas plus.
        c.lose_lap(0);
        assert_eq!((c.laps(0), c.standing(0)), (2, Standing::Racing));
        // Un autre, au même tour mais dont la ligne est franchie, passe devant.
        fly(&mut c, 1, 0..5, 2 * S);
        assert_eq!(ranks(&c), [2, 1]);
        c.pass(0, 20 * S);
        c.pass(0, 21 * S);
        assert_eq!(c.standing(0), Standing::Racing);
        c.pass(0, 22 * S);
        assert_eq!(c.standing(0), Standing::Finished(22 * S));
        c.lose_lap(0);
        c.abandon(0);
        assert_eq!(c.standing(0), Standing::Finished(22 * S), "l'arrivée reste");
    }

    #[test]
    fn same_time_same_rank() {
        let mut c = Contest::new(3, 2, 3);
        fly(&mut c, 0, 0..7, 2 * S);
        fly(&mut c, 1, 0..7, S);
        fly(&mut c, 2, 0..7, S);
        assert_eq!(ranks(&c), [3, 1, 1]);
    }

    #[test]
    fn a_minute_after_the_first_the_others_stay_where_they_are() {
        let mut c = Contest::new(4, 2, 3);
        fly(&mut c, 0, 0..7, S);
        fly(&mut c, 1, 0..4, 2 * S);
        fly(&mut c, 2, 0..5, 2 * S);
        c.abandon(3);
        assert!(!c.is_over(67 * S));
        assert!(c.is_over(67 * S + 1));
        // Daté d'avant la fin, mais appris après : il compte. L'autre, non.
        c.pass(1, 67 * S);
        c.pass(2, 67 * S + 1);
        assert_eq!((c.progress(1), c.progress(2)), (5, 5));
        assert_eq!(ranks(&c), [1, 3, 2, 4]);
    }

    #[test]
    fn a_second_false_start_is_last_even_when_faster() {
        let mut c = Contest::new(3, 2, 3);
        c.penalize(0);
        fly(&mut c, 0, 0..7, S);
        fly(&mut c, 1, 0..7, 2 * S);
        assert_eq!(ranks(&c), [3, 1, 2]);
    }
}
