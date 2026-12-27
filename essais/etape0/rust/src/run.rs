//! Boucle à 1 kHz et statistiques. Dans la boucle : ni verrou, ni allocation, ni disque.
use crate::packets::{decode_motors, encode_fdm, encode_rc};
use crate::sitl::{Paths, Sitl, check_file};
use crate::{E0Stats, rt};
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(1);
const SPIN: Duration = Duration::from_micros(100);
/// Délai maximal avant la première commande moteur.
const FIRST_REPLY: Duration = Duration::from_secs(5);
const BINS: usize = 10_001;

pub const STARTING: u32 = 1;
pub const RUNNING: u32 = 2;
pub const FAILED: u32 = 3;

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    state: AtomicU32,
    priority: AtomicU32,
    /// steps, replies, late_steps, puis p50, p99, max et trou en bits de f64.
    v: [AtomicU64; 7],
    error: Mutex<String>,
}

pub struct Session {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(paths: Paths) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        shared.state.store(STARTING, Relaxed);
        let s = shared.clone();
        let body = move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&s, &paths)));
            let e = match r {
                Ok(Ok(())) => return,
                Ok(Err(e)) => e,
                Err(_) => "Erreur interne de l'essai".into(),
            };
            *s.error.lock().unwrap() = e;
            s.state.store(FAILED, Relaxed);
        };
        let thread = std::thread::Builder::new().name("etape0-sim".into());
        Ok(Self {
            shared,
            thread: Some(thread.spawn(body)?),
        })
    }

    pub fn stats(&self) -> E0Stats {
        let s = &self.shared;
        let n = |i: usize| s.v[i].load(Relaxed);
        let f = |i: usize| f64::from_bits(n(i));
        E0Stats {
            state: s.state.load(Relaxed),
            priority: s.priority.load(Relaxed),
            steps: n(0),
            replies: n(1),
            late_steps: n(2),
            wake_p50_us: f(3),
            wake_p99_us: f(4),
            wake_max_us: f(5),
            max_gap_ms: f(6),
        }
    }

    pub fn error(&self) -> String {
        self.shared.error.lock().unwrap().clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Plus petite case contenant la fraction `q` des mesures, en µs.
fn percentile(h: &[u32], total: u64, q: f64) -> f64 {
    let goal = (total as f64 * q).ceil() as u64;
    let mut sum = 0;
    for (i, n) in h.iter().enumerate() {
        sum += u64::from(*n);
        if sum >= goal.max(1) {
            return i as f64;
        }
    }
    0.0
}

fn run(s: &Shared, paths: &Paths) -> Result<(), String> {
    check_file(&paths.elf)?;
    check_file(&paths.config)?;
    let stop = || s.stop.load(Relaxed);
    let mut sitl = Sitl::launch(paths, &stop)?;
    let local = |port| UdpSocket::bind((Ipv4Addr::LOCALHOST, port));
    let motors = local(9002).map_err(|e| format!("Port 9002 : {e}"))?;
    let out = local(0).map_err(|e| e.to_string())?;
    for k in [&motors, &out] {
        k.set_nonblocking(true).map_err(|e| e.to_string())?;
    }
    s.priority.store(rt::raise(0), Relaxed);

    let mut hist = vec![0u32; BINS];
    let (mut steps, mut replies, mut late) = (0u64, 0u64, 0u64);
    let (mut wake_max, mut gap) = (0f64, Duration::ZERO);
    let mut last: Option<Instant> = None;
    let mut t = 0f64;
    let mut rc = false;
    let deadline = Instant::now() + FIRST_REPLY;
    let mut buf = [0u8; 64];
    let mut next = Instant::now() + STEP;

    while !stop() {
        if let Some(d) = next.checked_duration_since(Instant::now() + SPIN) {
            std::thread::sleep(d);
        }
        while Instant::now() < next {
            std::hint::spin_loop();
        }
        let now = Instant::now();
        let delay = now - next;
        let us = delay.as_secs_f64() * 1e6;
        hist[(us as usize).min(BINS - 1)] += 1;
        wake_max = wake_max.max(us);
        late += u64::from(delay > STEP);
        // Trop en retard : la simulation ralentit, sans rattraper en rafale.
        next = if delay > 5 * STEP { now } else { next } + STEP;

        while let Ok(n) = motors.recv(&mut buf) {
            if decode_motors(&buf[..n]).is_some() {
                replies += 1;
                // Un trou va d'une réponse à la suivante.
                gap = gap.max(last.map_or(Duration::ZERO, |l| now - l));
                last = Some(now);
            }
        }
        // Le trou en cours compte aussi : Betaflight peut ne jamais revenir.
        if let Some(l) = last {
            gap = gap.max(now - l);
        }
        t += 1e-3;
        let _ = out.send_to(&encode_fdm(t), (Ipv4Addr::LOCALHOST, 9003));
        rc = !rc;
        if rc {
            let _ = out.send_to(&encode_rc(t), (Ipv4Addr::LOCALHOST, 9004));
        }

        // Prêt au premier paquet moteur : les mesures commencent là.
        if last.is_none() {
            if now > deadline || !sitl.alive() {
                return Err("Betaflight n'envoie aucune commande moteur".into());
            }
            (hist[(us as usize).min(BINS - 1)], wake_max, late) = (0, 0.0, 0);
            continue;
        }
        if steps == 0 {
            s.state.store(RUNNING, Relaxed);
        }
        steps += 1;

        for (o, v) in s.v.iter().zip([steps, replies, late]) {
            o.store(v, Relaxed);
        }
        if steps.is_multiple_of(100) {
            let p = |q| percentile(&hist, steps, q);
            let f = [p(0.5), p(0.99), wake_max, gap.as_secs_f64() * 1e3];
            for (o, v) in s.v[3..].iter().zip(f) {
                o.store(v.to_bits(), Relaxed);
            }
            if !sitl.alive() {
                return Err("Betaflight s'est arrêté pendant le vol".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentile_of_known_values() {
        let mut h = vec![0; 200];
        h[10] = 98;
        h[150] = 2;
        assert_eq!(percentile(&h, 100, 0.5), 10.0);
        assert_eq!(percentile(&h, 100, 0.98), 10.0);
        assert_eq!(percentile(&h, 100, 0.99), 150.0);
    }
}
