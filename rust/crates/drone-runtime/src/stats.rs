//! Mesures de la boucle. Un seul thread écrit, sans attendre ; les autres lisent.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Cases de 1 µs ; la dernière regroupe tout ce qui dépasse.
const BINS: usize = 5_001;

struct Histogram(Box<[AtomicU32]>);

impl Histogram {
    fn new() -> Self {
        Self((0..BINS).map(|_| AtomicU32::new(0)).collect())
    }

    fn add(&self, d: Duration) {
        let bin = &self.0[(d.as_micros() as usize).min(BINS - 1)];
        bin.store(bin.load(Relaxed).wrapping_add(1), Relaxed);
    }

    /// Plus petite valeur, en µs, qui couvre la fraction `q` des mesures.
    fn percentile(&self, q: f64) -> f64 {
        let counts: Vec<u64> = self.0.iter().map(|b| b.load(Relaxed).into()).collect();
        let goal = ((counts.iter().sum::<u64>() as f64 * q).ceil() as u64).max(1);
        let mut sum = 0;
        let found = counts.iter().position(|n| {
            sum += n;
            sum >= goal
        });
        found.unwrap_or(0) as f64
    }

    fn clear(&self) {
        self.0.iter().for_each(|b| b.store(0, Relaxed));
    }
}

pub(crate) struct Meter {
    wake: Histogram,
    compute: Histogram,
    steps: AtomicU64,
    replies: AtomicU64,
    late: AtomicU64,
    slowed: AtomicU64,
    wake_max_us: AtomicU64,
    gap_max: AtomicU64,
    long_gaps: AtomicU64,
    /// Réponses de la plus mauvaise seconde.
    worst_second: AtomicU64,
    pub events_lost: AtomicU64,
}

/// Mesures depuis le départ ou la dernière remise à zéro, pauses exclues.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub steps: u64,
    /// Paquets moteur reçus ; un par pas est l'idéal.
    pub replies: u64,
    pub worst_second_replies: u64,
    /// Pas commencés avec plus de 1 ms de retard.
    pub late_steps: u64,
    /// Fois où la simulation a ralenti au lieu de rattraper.
    pub slowdowns: u64,
    pub wake_p50_us: f64,
    pub wake_p99_us: f64,
    pub wake_max_us: f64,
    pub compute_p50_us: f64,
    pub compute_p99_us: f64,
    /// Plus long silence de Betaflight, en pas de 1 ms.
    pub max_gap_steps: u64,
    /// Silences de plus de 20 ms.
    pub long_gaps: u64,
    pub events_lost: u64,
}

fn bump(a: &AtomicU64) {
    a.store(a.load(Relaxed) + 1, Relaxed);
}

fn raise(a: &AtomicU64, v: u64) {
    if v > a.load(Relaxed) {
        a.store(v, Relaxed);
    }
}

impl Meter {
    pub fn new() -> Self {
        let zero = || AtomicU64::new(0);
        Self {
            wake: Histogram::new(),
            compute: Histogram::new(),
            steps: zero(),
            replies: zero(),
            late: zero(),
            slowed: zero(),
            wake_max_us: zero(),
            gap_max: zero(),
            long_gaps: zero(),
            worst_second: AtomicU64::new(u64::MAX),
            events_lost: zero(),
        }
    }

    /// `gap` : pas écoulés depuis la dernière réponse, 0 si elle vient d'arriver.
    /// `replies` : réponses arrivées depuis le pas précédent.
    pub fn step(&self, wake: Duration, compute: Duration, gap: u64, replies: u64) {
        bump(&self.steps);
        self.replies
            .store(self.replies.load(Relaxed) + replies, Relaxed);
        raise(&self.gap_max, gap);
        if gap == 21 {
            bump(&self.long_gaps);
        }
        self.wake.add(wake);
        self.compute.add(compute);
        raise(&self.wake_max_us, wake.as_micros() as u64);
        if wake > Duration::from_millis(1) {
            bump(&self.late);
        }
    }

    pub fn second(&self, replies: u64) {
        if replies < self.worst_second.load(Relaxed) {
            self.worst_second.store(replies, Relaxed);
        }
    }

    pub fn slowed(&self) {
        bump(&self.slowed);
    }

    pub fn clear(&self) {
        self.wake.clear();
        self.compute.clear();
        for a in [
            &self.steps,
            &self.replies,
            &self.late,
            &self.slowed,
            &self.wake_max_us,
            &self.gap_max,
            &self.long_gaps,
        ] {
            a.store(0, Relaxed);
        }
        self.worst_second.store(u64::MAX, Relaxed);
    }

    pub fn read(&self) -> Stats {
        let n = |a: &AtomicU64| a.load(Relaxed);
        Stats {
            steps: n(&self.steps),
            replies: n(&self.replies),
            worst_second_replies: n(&self.worst_second).min(1000),
            late_steps: n(&self.late),
            slowdowns: n(&self.slowed),
            wake_p50_us: self.wake.percentile(0.5),
            wake_p99_us: self.wake.percentile(0.99),
            wake_max_us: n(&self.wake_max_us) as f64,
            compute_p50_us: self.compute.percentile(0.5),
            compute_p99_us: self.compute.percentile(0.99),
            max_gap_steps: n(&self.gap_max),
            long_gaps: n(&self.long_gaps),
            events_lost: n(&self.events_lost),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_percentiles() {
        let r = Meter::new();
        let us = Duration::from_micros;
        for k in 0..100 {
            let wake = us(if k < 98 { 10 } else { 1500 });
            let (gap, replies) = if k < 25 { (k, 0) } else { (0, 1) };
            r.step(wake, us(3), gap, replies);
        }
        let s = r.read();
        assert_eq!((s.steps, s.replies, s.late_steps), (100, 75, 2));
        assert_eq!(
            (s.wake_p50_us, s.wake_p99_us, s.wake_max_us),
            (10.0, 1500.0, 1500.0)
        );
        assert_eq!((s.max_gap_steps, s.long_gaps), (24, 1));
        r.clear();
        assert_eq!(r.read().steps, 0);
    }
}
