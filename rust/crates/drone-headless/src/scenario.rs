//! Premier vol scripté : critères de la section 12 du document, avec le vrai Betaflight.
use crate::game;
use drone_pilot::hover::{Hover, Throttle};
use drone_pilot::pilot::{Order, Orders};
use drone_pilot::rates::Rates;
use drone_runtime::{Event, EventKind, GameEvent, Phase, Session, Snapshot, Stats};
use glam::DVec3;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub struct Flight {
    pub session: Session,
    pub orders: Orders,
    pub failures: usize,
    pub start: DVec3,
    /// Stationnaire attendu.
    pub steady: Hover,
    pub range: Throttle,
    pub rates: Rates,
    /// Événements du jeu déjà lus, avec leur pas.
    pub told: Vec<(u64, GameEvent)>,
}

/// Moyennes au début du plein gaz : moteurs lancés, drone encore lent.
#[derive(Clone, Copy, Default)]
pub struct Full {
    /// Moteur le plus rapide, rad/s.
    pub omega: f64,
    pub current_a: f64,
    pub voltage_v: f64,
    /// Vitesse de montée à la fin de la seconde, m/s.
    pub climb: f64,
    /// Pris à la batterie avant la mise des gaz.
    pub used_mah: f64,
}

/// Moyennes d'un stationnaire établi, juste avant le plein gaz.
#[derive(Clone, Copy, Default)]
pub struct Settled {
    pub omega: [f64; 4],
    pub command: [f64; 4],
    pub voltage_v: f64,
    /// mAh pris par seconde, en ampères.
    pub current_a: f64,
    /// Pris depuis le départ, au milieu de la mesure.
    pub used_mah: f64,
}

pub fn verdict(name: &str, ok: bool, detail: &str) {
    println!("{} {name} : {detail}", if ok { "✔" } else { "✘" });
}

impl Flight {
    pub fn check(&mut self, name: &str, ok: bool, detail: String) {
        verdict(name, ok, &detail);
        self.failures += usize::from(!ok);
    }

    /// Événements depuis le dernier appel ; ceux du jeu sont aussi écrits.
    pub fn events(&mut self) -> Vec<Event> {
        let all: Vec<_> = self.session.poll_events().into_iter().collect();
        for e in &all {
            if let EventKind::Game(g) = &e.kind {
                println!("{}", game::line(e.step, g));
                self.told.push((e.step, *g));
            }
        }
        all
    }

    /// Attend une condition ; rend le temps passé.
    pub fn wait(&mut self, limit_s: f64, ok: impl Fn(&Snapshot) -> bool) -> Option<f64> {
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < limit_s {
            for e in self.events() {
                if let EventKind::Failed(_)
                | EventKind::Settings(_)
                | EventKind::Unstable(_)
                | EventKind::FlightControllerSilent(_)
                | EventKind::ConfiguratorShut(_)
                | EventKind::FlightControllerCrashed(_) = &e.kind
                {
                    println!("  {:?}", e.kind);
                }
            }
            if ok(self.session.snapshot()) {
                return Some(start.elapsed().as_secs_f64());
            }
            if !self.session.is_running() {
                return None;
            }
            sleep(Duration::from_millis(2));
        }
        None
    }

    pub fn last(&mut self) -> Snapshot {
        *self.session.snapshot()
    }

    pub fn take_off(&mut self, height: f64) -> bool {
        self.lift(height, Order::Hold)
    }

    /// Attend que Betaflight soit prêt, puis arme.
    pub fn arm(&mut self) -> bool {
        self.orders.set(Order::Disarmed);
        let ready = self.wait(15.0, |s| {
            s.phase == Phase::Flying && s.fc.seq > 0 && s.fc.blocks.is_empty()
        });
        if ready.is_none() {
            let s = self.last();
            let why: Vec<_> = s.fc.blocks.reasons().collect();
            let detail = format!("{:?}, lecture {}, {}", s.phase, s.fc.seq, why.join(", "));
            self.check("Prêt à armer", false, detail);
            return false;
        }
        self.orders.set(Order::Armed);
        if self.wait(1.0, |s| s.fc.armed).is_none() {
            let fc = self.last().fc;
            self.check("Armement", false, format!("{fc:?}"));
            return false;
        }
        true
    }

    /// Monte en Acro, manches au centre, et tient cette hauteur 2 s : seuls les gaz corrigent.
    pub fn climb(&mut self, height: f64) -> bool {
        if !self.arm() {
            return false;
        }
        let wanted = self.start.z + height;
        let (begin, mut held) = (Instant::now(), Instant::now());
        while held.elapsed().as_secs_f64() < 2.0 {
            let p = self.last().poses[7];
            let error = wanted - p.position.z;
            if error.abs() > 0.3 {
                held = Instant::now();
            }
            if begin.elapsed().as_secs_f64() > 12.0 {
                return false;
            }
            let push = 0.06 * error.clamp(-4.0, 4.0) - 0.06 * p.velocity.z;
            self.orders.set(Order::Acro {
                sticks: [0.0; 3],
                throttle: self.steady.throttle + push,
            });
            sleep(Duration::from_millis(5));
        }
        true
    }

    pub fn lift(&mut self, height: f64, hold: fn(DVec3) -> Order) -> bool {
        if !self.arm() {
            return false;
        }
        let target = self.start + DVec3::Z * height;
        self.orders.set(hold(target));
        self.wait(12.0, |s| {
            s.poses[7].position.distance(target) < 0.3 && s.poses[7].velocity.length() < 0.2
        })
        .is_some()
    }

    pub fn hover(&mut self) {
        let ok = self.take_off(5.0);
        sleep(Duration::from_secs(3));
        let s = self.last();
        let p = s.poses[7];
        let error = p.position.distance(self.start + DVec3::Z * 5.0);
        let omega = p.omega.iter().sum::<f64>() / 4.0;
        self.check(
            "Stationnaire à 5 m",
            ok && error < 0.3 && (omega / self.steady.omega - 1.0).abs() < 0.06,
            format!(
                "écart {error:.2} m, {omega:.0} rad/s pour {:.0} calculés, {:.1} A",
                self.steady.omega, s.current_a
            ),
        );
    }

    /// Manche des gaz, de 0 à 1, moyenné sur 2 s.
    pub fn mean_throttle(&mut self) -> f64 {
        let (mut sum, mut count) = (0.0, 0.0);
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            sleep(Duration::from_millis(5));
            if let Some(c) = self.last().channels {
                sum += (f64::from(c[2]) - 1000.0) / 1000.0;
                count += 1.0;
            }
        }
        sum / count
    }

    /// Trois secondes sur place à 5 m, une fois `least_mah` pris à la batterie.
    pub fn settled(&mut self, least_mah: f64) -> Settled {
        let low = self.start + DVec3::Z * 5.0;
        self.orders.set(Order::Hold(low));
        self.wait(30.0, |s| {
            s.poses[7].position.distance(low) < 0.3 && s.poses[7].velocity.length() < 0.2
        });
        // Deux constantes de temps de la chute lente.
        sleep(Duration::from_secs(5));
        self.wait(60.0, |s| s.used_mah >= least_mah);
        let first = self.last();
        let (mut sum, mut count) = (Settled::default(), 0.0);
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            sleep(Duration::from_millis(2));
            let s = self.last();
            for k in 0..4 {
                sum.omega[k] += s.poses[7].omega[k];
                sum.command[k] += s.motor_cmd[k];
            }
            sum.voltage_v += s.battery_v;
            count += 1.0;
        }
        let last = self.last();
        let seconds = (last.poses[7].step - first.poses[7].step) as f64 * 1e-3;
        Settled {
            omega: sum.omega.map(|v| v / count),
            command: sum.command.map(|v| v / count),
            voltage_v: sum.voltage_v / count,
            current_a: (last.used_mah - first.used_mah) * 3.6 / seconds,
            used_mah: 0.5 * (first.used_mah + last.used_mah),
        }
    }

    /// Une seconde de plein gaz, manches au centre, puis arrêt en stationnaire.
    pub fn full_throttle(&mut self) -> Full {
        let low = self.start + DVec3::Z * 5.0;
        self.orders.set(Order::Hold(low));
        self.wait(30.0, |s| {
            s.poses[7].position.distance(low) < 0.3 && s.poses[7].velocity.length() < 0.2
        });
        let used_mah = self.last().used_mah;
        self.orders.set(Order::Acro {
            sticks: [0.0; 3],
            throttle: 1.0,
        });
        let mut tilt: f64 = 0.0;
        let (mut omega, mut current_a, mut voltage_v, mut count) = ([0.0; 4], 0.0, 0.0, 0.0);
        let first = self.last().poses[7].step;
        let end = Instant::now() + Duration::from_secs(1);
        while Instant::now() < end {
            sleep(Duration::from_millis(1));
            let s = self.last();
            let up = s.poses[7].attitude * DVec3::Z;
            tilt = tilt.max(up.z.clamp(-1.0, 1.0).acos().to_degrees());
            if (150..250).contains(&(s.poses[7].step - first)) {
                for (sum, w) in omega.iter_mut().zip(s.poses[7].omega) {
                    *sum += w;
                }
                current_a += s.current_a;
                voltage_v += s.battery_v;
                count += 1.0;
            }
        }
        let climb = self.last().poses[7].velocity.z;
        let released = Instant::now();
        // Lancé vers le haut, il monte encore : le point à tenir est celui où il cesse de monter.
        self.orders.set(Order::Acro {
            sticks: [0.0; 3],
            throttle: 0.0,
        });
        let stopped = self.wait(10.0, |s| s.poses[7].velocity.z < 0.5);
        let target = self.last().poses[7].position;
        self.orders.set(Order::Hold(target));
        let left = 10.0 - released.elapsed().as_secs_f64();
        let held = self.wait(left, |s| {
            s.poses[7].position.distance(target) < 0.3 && s.poses[7].velocity.length() < 0.2
        });
        let climbed = target.z - low.z;
        let aside = (target - low).truncate().length();
        self.check(
            "Plein gaz, 1 s",
            tilt < 15.0 && stopped.is_some() && held.is_some(),
            format!(
                "inclinaison {tilt:.1}° au plus, monté de {climbed:.0} m, tenu {:.1} s après, \
                 dérive de côté {aside:.1} m (non jugée)",
                released.elapsed().as_secs_f64()
            ),
        );
        Full {
            omega: omega.into_iter().fold(0.0, f64::max) / count,
            current_a: current_a / count,
            voltage_v: voltage_v / count,
            climb,
            used_mah,
        }
    }

    /// Stationnaire de 5 s, batterie entamée.
    pub fn hold_on_low_battery(&mut self) {
        let ok = self.take_off(5.0);
        // Comme batterie pleine : l'arrivée au point finit d'osciller avant la mesure.
        sleep(Duration::from_secs(3));
        let target = self.start + DVec3::Z * 5.0;
        let mut worst: f64 = 0.0;
        let end = Instant::now() + Duration::from_secs(5);
        while ok && Instant::now() < end {
            sleep(Duration::from_millis(5));
            worst = worst.max(self.last().poses[7].position.distance(target));
        }
        self.check(
            "Stationnaire de 5 s, batterie à 25 %",
            ok && worst < 0.3,
            format!("écart {worst:.2} m au plus"),
        );
    }

    /// Sur place dans la météo du vol : Betaflight compense, le pilote tient le point.
    pub fn hold_in_wind(&mut self, seconds: u64, hold: fn(DVec3) -> Order) {
        let home = self.start + DVec3::Z * 5.0;
        self.orders.set(Order::Disarmed);
        // Le vent bouscule : pas d'attente d'un point exact, seulement de la hauteur.
        self.lift(5.0, hold);
        self.orders.set(hold(home));
        let end = Instant::now() + Duration::from_secs(seconds);
        let (mut rates, mut far, mut tilt) = (Vec::new(), 0.0_f64, 0.0_f64);
        let mut last = self.last().poses[7];
        while Instant::now() < end && self.session.is_running() {
            sleep(Duration::from_millis(5));
            let now = self.last().poses[7];
            if now.step == last.step {
                continue;
            }
            let turned = (last.attitude.inverse() * now.attitude).to_scaled_axis();
            let seconds = (now.step - last.step) as f64 * 1e-3;
            rates.push((turned.length() / seconds).to_degrees());
            far = far.max(now.position.distance(home));
            let up = now.attitude * DVec3::Z;
            tilt = tilt.max(up.angle_between(DVec3::Z).to_degrees());
            last = now;
        }
        rates.sort_by(f64::total_cmp);
        let part = |q: f64| rates[((rates.len() - 1) as f64 * q) as usize];
        let armed = self.last().fc.armed;
        let detail = if rates.is_empty() {
            "aucune mesure".into()
        } else {
            format!(
                "armé : {armed}, écart {far:.2} m et inclinaison {tilt:.0}° au plus ; rotation médiane {:.1}, p95 {:.1}, max {:.1} °/s",
                part(0.5),
                part(0.95),
                part(1.0)
            )
        };
        // Supposé : assez loin pour les rafales, assez près pour voir un drone emporté.
        self.check(
            &format!("{seconds} s dans le vent"),
            armed && far < 3.0,
            detail,
        );
    }

    /// Taux de rotation obtenu, en Acro, sur chaque axe et dans chaque sens.
    pub fn rates(&mut self, tolerance: f64) {
        let high = self.start + DVec3::Z * 40.0;
        self.orders.set(Order::Hold(high));
        self.wait(20.0, |s| s.poses[7].position.distance(high) < 1.0);
        // Repère FLU : roulis à droite +x, nez vers le bas +y, lacet à droite −z.
        let axes = [
            ("Roulis", DVec3::X),
            ("Tangage", DVec3::Y),
            ("Lacet", -DVec3::Z),
        ];
        for (k, (name, axis)) in axes.into_iter().enumerate() {
            for stick in [0.6, -0.6] {
                let mut sticks = [0.0; 3];
                sticks[k] = stick;
                self.orders.set(Order::Acro {
                    sticks,
                    throttle: self.steady.throttle + 0.05,
                });
                sleep(Duration::from_millis(300));
                let rate = self.mean_rate(axis, 0.2);
                let wanted = self.rates.requested(k, stick);
                self.check(
                    &format!("{name} {stick:+}"),
                    (rate / wanted - 1.0).abs() < tolerance,
                    format!("{rate:.0} °/s pour {wanted:.0} demandés"),
                );
                self.orders.set(Order::Hold(high));
                self.wait(10.0, |s| {
                    s.poses[7].position.distance(high) < 2.0 && s.poses[7].velocity.length() < 1.0
                });
            }
        }
    }

    /// Rotation moyenne autour d'un axe du corps, d'après les attitudes affichées.
    fn mean_rate(&mut self, axis: DVec3, seconds: f64) -> f64 {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        let mut turned = DVec3::ZERO;
        let first = self.last().poses[7];
        let mut last = first;
        while Instant::now() < end {
            sleep(Duration::from_millis(1));
            let now = self.last().poses[7];
            turned += (last.attitude.inverse() * now.attitude).to_scaled_axis();
            last = now;
        }
        let elapsed = (last.step - first.step) as f64 * 1e-3;
        (turned.dot(axis) / elapsed).to_degrees()
    }

    pub fn pause(&mut self) {
        let home = self.start + DVec3::Z * 5.0;
        self.orders.set(Order::Hold(home));
        self.wait(20.0, |s| {
            s.poses[7].position.distance(home) < 0.3 && s.poses[7].velocity.length() < 0.2
        });
        let before = self.last().poses[7];
        self.session.set_paused(true);
        self.wait(1.0, |s| s.phase == Phase::Paused);
        let held = self.last().poses[7];
        sleep(Duration::from_secs(10));
        let after = self.last().poses[7];
        self.session.set_paused(false);
        sleep(Duration::from_secs(1));
        let s = self.last();
        let drift = s.poses[7].position.distance(before.position);
        self.check(
            "Pause de 10 s",
            s.fc.armed && held.position == after.position && drift < 0.5,
            format!("armé : {}, écart après reprise {drift:.2} m", s.fc.armed),
        );
    }

    pub fn radio_loss(&mut self) {
        self.orders.set(Order::Unplugged);
        // Moteurs coupés : le régime baisse sous tout ce que Betaflight demande armé.
        let stopped = self.wait(4.0, |s| s.current_a < 0.6 && !s.fc.armed);
        self.check(
            "Radio perdue",
            stopped.is_some_and(|t| t < 2.5),
            format!("moteurs coupés après {stopped:.2?} s"),
        );
    }

    /// Demande la réapparition et attend qu'elle ait commencé.
    pub fn respawn(&mut self) {
        self.session.reset();
        self.wait(1.0, |s| s.phase == Phase::Respawning);
    }

    /// Réapparitions depuis des attitudes variées, en vol ou au sol.
    pub fn respawns(&mut self, series: usize) {
        let count = 4;
        let mut times = Vec::new();
        for k in 0..count {
            self.orders.set(Order::Disarmed);
            self.respawn();
            if !self.take_off(3.0) {
                self.check(
                    "Réapparition",
                    false,
                    format!("essai {k} : pas de décollage"),
                );
                return;
            }
            let k = 5 * k + series;
            let a = k as f64;
            self.orders.set(Order::Acro {
                sticks: [(1.7 * a).sin(), (2.3 * a).cos(), (0.9 * a).sin()],
                throttle: self.steady.throttle + 0.1,
            });
            sleep(Duration::from_millis(150 + 20 * k as u64));
            // Interrupteur laissé en haut : la réapparition doit désarmer elle-même.
            self.respawn();
            self.orders.set(Order::Disarmed);
            let ready = self.wait(5.0, |s| {
                s.phase == Phase::Flying && !s.fc.armed && s.fc.blocks.is_empty()
            });
            times.push(ready.unwrap_or(f64::INFINITY));
        }
        let worst = times.iter().copied().fold(0.0, f64::max);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        self.check(
            &format!("{count} réapparitions"),
            worst < 2.0,
            format!("armable après {mean:.2} s en moyenne, {worst:.2} s au pire"),
        );
    }

    pub fn timing(&mut self, name: &str) {
        print_stats(name, &self.session.stats());
        let [sim, fc] = self.session.priorities();
        println!("  priorités : simulation {sim:?}, Betaflight {fc:?}");
    }

    /// Même sous charge, Betaflight ne se tait jamais plus de 20 ms.
    pub fn no_long_gap(&mut self) {
        let s = self.session.stats();
        self.check(
            "Silences",
            s.long_gaps == 0,
            format!("{} de plus de 20 ms", s.long_gaps),
        );
    }

    /// Juge la cadence. À lancer seul : d'autres vols en même temps la faussent.
    pub fn cadence(&mut self) {
        self.timing("Mesure");
        let s = self.session.stats();
        let ratio = s.replies as f64 / s.steps.max(1) as f64;
        self.check(
            "Cadence",
            ratio >= 0.99 && s.long_gaps == 0 && s.wake_p99_us < 200.0,
            format!("{ratio:.4} réponse par paquet"),
        );
    }
}

pub fn print_stats(name: &str, s: &Stats) {
    println!(
        "{name} : {} pas, {} réponses, pire seconde {}, retards {} ({:.3} %), ralentissements {}",
        s.steps,
        s.replies,
        s.worst_second_replies,
        s.late_steps,
        100.0 * s.late_steps as f64 / s.steps.max(1) as f64,
        s.slowdowns
    );
    println!(
        "  réveil p50 {:.0} p99 {:.0} max {:.0} µs ; calcul p50 {:.0} p99 {:.0} µs ; plus long silence {} ms",
        s.wake_p50_us,
        s.wake_p99_us,
        s.wake_max_us,
        s.compute_p50_us,
        s.compute_p99_us,
        s.max_gap_steps
    );
}
