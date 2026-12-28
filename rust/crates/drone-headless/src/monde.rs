//! Essai décisif sur un autre monde, avec le vrai Betaflight. Critères écrits avant le premier vol.
use crate::scenario::Flight;
use drone_pilot::pilot::Order;
use drone_runtime::Phase;
use glam::DVec3;
use std::thread::sleep;
use std::time::{Duration, Instant};

const HEIGHT_M: f64 = 5.0;
const HOVER_S: f64 = 30.0;
/// Écarts permis en stationnaire, supposés par le plan.
const ASIDE_M: f64 = 1.0;
const HEIGHT_ERROR_M: f64 = 0.5;
const LEAN_DEG: f64 = 15.0;
const LEAN_ERROR_DEG: f64 = 3.0;
/// Supposé : au-delà, crête à crête sur les deux dernières secondes, l'oscillation est entretenue.
const SWING_DEG: f64 = 1.0;
/// La consigne est jugée de 3 à 6 s après avoir été donnée.
const LEAN_S: [f64; 3] = [3.0, 4.0, 6.0];
const SINK_MPS: f64 = 0.4;
/// Supposé : posé, c'est immobile au sol pendant ce temps, moteurs armés.
const STILL_S: f64 = 1.0;
/// Descente gaz en bas, écrite avant le premier vol sur Titan : de haut en bas, vitesse à la fin.
const FALL_M: [f64; 2] = [20.0, 5.0];
const FALL_MPS: [f64; 2] = [2.0, 4.0];
const FALL_TILT_DEG: f64 = 10.0;
const IDLE_S: f64 = 10.0;

fn secs(from: Instant) -> f64 {
    from.elapsed().as_secs_f64()
}

impl Flight {
    pub fn world_trial(&mut self) {
        let ground = self.last().poses[7].position;
        let home = self.start + DVec3::Z * HEIGHT_M;
        if !self.lift(HEIGHT_M, Order::HoldSoft) {
            let settled = self.wait(20.0, |s| {
                s.poses[7].position.distance(home) < 0.3 && s.poses[7].velocity.length() < 0.2
            });
            if settled.is_none() {
                let p = self.last().poses[7];
                let detail = format!("à {:.2}, vitesse {:.2}", p.position, p.velocity);
                return self.check("Décollage", false, detail);
            }
        }
        self.long_hover(home);
        for (name, side) in [("à droite", [1.0, 0.0]), ("en avant", [0.0, 1.0])] {
            self.lean(name, side);
            self.orders.set(Order::HoldSoft(home));
            self.wait(60.0, |s| {
                s.poses[7].position.distance(home) < 0.5 && s.poses[7].velocity.length() < 0.2
            });
        }
        self.land(ground, home);
        self.arm_again();
    }

    fn long_hover(&mut self, home: DVec3) {
        let (mut aside, mut height, mut tilt) = (0.0_f64, 0.0_f64, 0.0_f64);
        let start = Instant::now();
        while secs(start) < HOVER_S && self.session.is_running() {
            sleep(Duration::from_millis(5));
            let p = self.last().poses[7];
            let error = p.position - home;
            aside = aside.max(error.truncate().length());
            height = height.max(error.z.abs());
            tilt = tilt.max((p.attitude * DVec3::Z).angle_between(DVec3::Z).to_degrees());
        }
        let s = self.last();
        let omega = s.poses[7].omega.iter().sum::<f64>() / 4.0;
        self.check(
            "Stationnaire de 30 s",
            s.fc.armed && aside < ASIDE_M && height < HEIGHT_ERROR_M,
            format!(
                "écart {aside:.2} m de côté, {height:.2} m en hauteur, inclinaison {tilt:.1}° au plus, \
                 {omega:.0} rad/s pour {:.0} calculés, {:.1} A",
                self.steady.omega, s.current_a
            ),
        );
    }

    /// `side` : à droite, en avant.
    fn lean(&mut self, name: &str, side: [f64; 2]) {
        self.orders.set(Order::Lean {
            degrees: side.map(|x| x * LEAN_DEG),
            height: self.start.z + HEIGHT_M,
        });
        let (mut worst, mut low, mut high) = (0.0_f64, f64::MAX, f64::MIN);
        let start = Instant::now();
        while secs(start) < LEAN_S[2] && self.session.is_running() {
            sleep(Duration::from_millis(5));
            if secs(start) < LEAN_S[0] {
                continue;
            }
            let q = self.last().poses[7].attitude;
            let nose = (q * DVec3::X).with_z(0.0).normalize_or(DVec3::X);
            let toward = nose * side[1] - DVec3::Z.cross(nose) * side[0];
            let (sin, cos) = LEAN_DEG.to_radians().sin_cos();
            let up = q * DVec3::Z;
            worst = worst.max(up.angle_between(DVec3::Z * cos + toward * sin).to_degrees());
            if secs(start) > LEAN_S[1] {
                let now = up.dot(toward).asin().to_degrees();
                (low, high) = (low.min(now), high.max(now));
            }
        }
        let fc = self.last().fc;
        self.check(
            &format!("{LEAN_DEG}° {name}"),
            fc.armed && worst <= LEAN_ERROR_DEG && high - low <= SWING_DEG,
            format!(
                "écart {worst:.1}° au plus, de {low:.1} à {high:.1}° sur les deux dernières secondes, \
                 {:.1}° selon Betaflight",
                fc.estimated_tilt.to_degrees()
            ),
        );
    }

    fn land(&mut self, ground: DVec3, home: DVec3) {
        let start = Instant::now();
        let down = |s: &drone_runtime::Snapshot| {
            s.poses[7].position.z < ground.z + 0.05 && s.poses[7].velocity.length() < 0.05
        };
        // Le haut d'un rebond est lent, lui aussi : le drone doit rester posé.
        let (mut landed, mut touched, mut since) = (false, false, None);
        while !landed && secs(start) < 30.0 && self.session.is_running() {
            // Le geste d'un pilote : au toucher, gaz en bas et manches au centre, jusqu'au bout.
            touched |= self.last().poses[7].position.z < ground.z + 0.01;
            self.orders.set(if touched {
                Order::Sink
            } else {
                Order::HoldSoft(home - DVec3::Z * SINK_MPS * secs(start))
            });
            sleep(Duration::from_millis(5));
            since = down(&self.last()).then(|| since.unwrap_or_else(Instant::now));
            landed = since.is_some_and(|t| secs(t) > STILL_S);
        }
        self.orders.set(Order::Disarmed);
        let disarmed = self.wait(2.0, |s| !s.fc.armed).is_some();
        sleep(Duration::from_secs(2));
        let p = self.last().poses[7];
        let tilt = (p.attitude * DVec3::Z).angle_between(DVec3::Z).to_degrees();
        self.check(
            "Posé et désarmé",
            landed && disarmed && tilt < 5.0 && p.velocity.length() < 0.05,
            format!("en {:.1} s, incliné de {tilt:.1}°", secs(start) - 2.0),
        );
    }

    fn arm_again(&mut self) {
        self.respawn();
        let ready = self.wait(5.0, |s| {
            s.phase == Phase::Flying && !s.fc.armed && s.fc.blocks.is_empty()
        });
        self.orders.set(Order::Armed);
        let armed = self.wait(1.0, |s| s.fc.armed).is_some();
        self.orders.set(Order::Disarmed);
        self.check(
            "Réapparition armable",
            ready.is_some() && armed,
            format!("prêt après {ready:.2?} s, armé : {armed}"),
        );
    }

    /// Gaz en bas : le drone redescend, droit et sans aller trop vite.
    pub fn sink(&mut self) {
        let low = self.start.z + FALL_M[1];
        if !self.lift(FALL_M[0], Order::HoldSoft) {
            // Le pilote monte lentement : la montée dépasse l'attente de `lift`.
            let high = self.start + DVec3::Z * FALL_M[0];
            self.wait(40.0, |s| {
                s.poses[7].position.distance(high) < 0.3 && s.poses[7].velocity.length() < 0.2
            });
        }
        let top = self.last().poses[7].position.z;
        self.orders.set(Order::Sink);
        let (mut tilt, start) = (0.0_f64, Instant::now());
        let mut p = self.last().poses[7];
        while p.position.z > low && secs(start) < 60.0 && self.session.is_running() {
            sleep(Duration::from_millis(5));
            p = self.last().poses[7];
            tilt = tilt.max((p.attitude * DVec3::Z).angle_between(DVec3::Z).to_degrees());
        }
        let speed = -p.velocity.z;
        self.check(
            "Descente gaz en bas",
            (top - self.start.z - FALL_M[0]).abs() < 1.0
                && p.position.z <= low
                && (FALL_MPS[0]..=FALL_MPS[1]).contains(&speed)
                && tilt <= FALL_TILT_DEG,
            format!(
                "de {top:.1} à {:.1} m en {:.1} s, {speed:.1} m/s à la fin, incliné de {tilt:.1}° au plus",
                p.position.z,
                secs(start)
            ),
        );
    }

    /// Contre-épreuve : au ralenti d'usine, gaz en bas, ce drone ne doit pas redescendre.
    pub fn stays_up(&mut self) {
        self.lift(HEIGHT_M, Order::HoldSoft);
        let before = self.last().poses[7].position.z;
        self.orders.set(Order::Sink);
        sleep(Duration::from_secs_f64(IDLE_S));
        let s = self.last();
        let after = s.poses[7].position.z;
        self.check(
            "Ne redescend pas",
            s.fc.armed && before > self.start.z + 1.0 && after >= before,
            format!("de {before:.1} à {after:.1} m en {IDLE_S} s, gaz en bas"),
        );
    }

    /// Contre-épreuve : armé, plein gaz pendant 5 s, ce drone doit rester au sol.
    pub fn stays_down(&mut self) {
        self.orders.set(Order::Disarmed);
        let ready = self.wait(15.0, |s| {
            s.phase == Phase::Flying && s.fc.seq > 0 && s.fc.blocks.is_empty()
        });
        let ground = self.last().poses[7].position.z;
        self.orders.set(Order::Armed);
        let armed = self.wait(1.0, |s| s.fc.armed).is_some();
        self.orders.set(Order::Acro {
            sticks: [0.0; 3],
            throttle: 1.0,
        });
        let (mut climbed, mut omega) = (0.0_f64, 0.0_f64);
        let start = Instant::now();
        while secs(start) < 5.0 && self.session.is_running() {
            sleep(Duration::from_millis(5));
            let p = self.last().poses[7];
            climbed = climbed.max(p.position.z - ground);
            omega = omega.max(p.omega.iter().sum::<f64>() / 4.0);
        }
        self.check(
            "Reste au sol",
            ready.is_some() && armed && omega > 1000.0 && climbed < 0.01,
            format!("plein gaz 5 s, {omega:.0} rad/s, monté de {climbed:.4} m"),
        );
    }
}
