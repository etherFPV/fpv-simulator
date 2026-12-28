//! Pilote automatique simple, pour les vols scriptés : il ne fait que bouger les manches.
use crate::hover::{Hover, Throttle};
use crate::rates::Rates;
use crate::track::Track;
use drone_runtime::{ARM_CHANNEL, Device, Phase, RcSource, RcView};
use glam::{DVec3, dvec3};
use std::sync::{Arc, Mutex};

/// Voie du mode Angle dans les réglages livrés avec chaque drone.
const ANGLE_CHANNEL: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Order {
    /// Interrupteur en bas, gaz coupés.
    #[default]
    Disarmed,
    /// Interrupteur levé, gaz coupés.
    Armed,
    /// Tenir ce point, en mode Angle.
    Hold(DVec3),
    /// Comme `Hold`, et annule peu à peu un vent moyen. Sans vent, cela ferait dépasser le point.
    HoldInWind(DVec3),
    /// Comme `Hold`, pour un drone lent sous une autre gravité : l'accélération voulue donne
    /// l'inclinaison.
    HoldSoft(DVec3),
    /// Mode Angle : inclinaison tenue, à droite puis en avant, en degrés, à cette hauteur.
    Lean { degrees: [f64; 2], height: f64 },
    /// Suivre le tracé donné au départ, en mode Acro, sans tourner le nez.
    Follow,
    /// Mode Acro : manches de −1 à 1 (roulis à droite, tangage avant, lacet à droite), gaz de 0 à 1.
    Acro { sticks: [f64; 3], throttle: f64 },
    /// Radio débranchée.
    Unplugged,
}

/// Consigne partagée entre le scénario et la boucle.
#[derive(Clone, Default)]
pub struct Orders(Arc<Mutex<Order>>);

pub struct Pilot {
    orders: Orders,
    current: Order,
    /// Stationnaire sans vent, batterie pleine.
    steady: Hover,
    /// Ce que Betaflight fait du manche des gaz.
    range: Throttle,
    /// Gaz ajoutés peu à peu pour annuler l'erreur d'altitude, pour `Hold`.
    trim: f64,
    /// Même rôle pour `HoldSoft` et `Lean`, en m/s² : le même nombre de gaz ne pousse pas pareil d'un
    /// drone à l'autre.
    lift_trim: f64,
    /// Manches ajoutés peu à peu contre le vent, dans le repère du monde.
    against: DVec3,
    track: Track,
    rates: Rates,
    gravity: f64,
    device: Device,
}

impl Orders {
    pub fn set(&self, order: Order) {
        *self.0.lock().expect("consigne") = order;
    }

    /// `device` : `Other`, sauf pour essayer les records.
    pub fn pilot(
        &self,
        steady: Hover,
        range: Throttle,
        track: Track,
        rates: Rates,
        gravity: f64,
        device: Device,
    ) -> Pilot {
        Pilot {
            orders: self.clone(),
            current: Order::Disarmed,
            steady,
            range,
            trim: 0.0,
            lift_trim: 0.0,
            against: DVec3::ZERO,
            track,
            rates,
            gravity,
            device,
        }
    }
}

fn channel(x: f64) -> u16 {
    (1500.0 + 500.0 * x.clamp(-1.0, 1.0)).round() as u16
}

impl RcSource for Pilot {
    fn channels(&mut self, view: &RcView) -> Option<[u16; 16]> {
        // La boucle n'attend jamais : consigne occupée, on garde la précédente.
        if let Ok(order) = self.orders.0.try_lock() {
            self.current = *order;
        }
        let mut c = [1000; 16];
        c[..4].copy_from_slice(&[1500, 1500, 1000, 1500]);
        let (sticks, throttle) = match self.current {
            Order::Unplugged => return None,
            Order::Disarmed => {
                self.trim = 0.0;
                self.lift_trim = 0.0;
                self.against = DVec3::ZERO;
                return Some(c);
            }
            Order::Armed => ([0.0; 3], 0.0),
            Order::Acro { sticks, throttle } => (sticks, throttle),
            Order::Hold(target) | Order::HoldInWind(target) => {
                c[ANGLE_CHANNEL] = 2000;
                self.hold(view, target)
            }
            Order::HoldSoft(target) => {
                c[ANGLE_CHANNEL] = 2000;
                self.hold_soft(view, target)
            }
            Order::Lean { degrees, height } => {
                c[ANGLE_CHANNEL] = 2000;
                let error = height - view.state.position.z;
                (self.lean(degrees), self.lift(view, error))
            }
            Order::Follow => self.track.steer(view.state),
        };
        c[ARM_CHANNEL] = 2000;
        c[0] = channel(sticks[0]);
        c[1] = channel(sticks[1]);
        c[2] = channel(2.0 * throttle - 1.0);
        c[3] = channel(sticks[2]);
        Some(c)
    }

    fn device(&self) -> Device {
        self.device
    }
}

impl Pilot {
    /// Manches qui donnent cette inclinaison, à droite puis en avant, en degrés.
    fn lean(&self, degrees: [f64; 2]) -> [f64; 3] {
        let stick = |axis: usize| {
            let share = (degrees[axis] / self.rates.angle_limit).clamp(-0.9, 0.9);
            if share == 0.0 {
                0.0
            } else {
                self.rates.stick(axis, share)
            }
        };
        [stick(0), stick(1), 0.0]
    }

    /// Gaz pour rejoindre une hauteur. La poussée suit le carré du régime.
    fn lift(&mut self, view: &RcView, error: f64) -> f64 {
        let s = view.state;
        let climb = error.clamp(-2.0, 2.0);
        // Près du but seulement : en montée, elle s'accumulerait et ferait dépasser.
        if view.phase == Phase::Flying && error.abs() < 1.0 {
            let most = 0.3 * self.gravity;
            self.lift_trim = (self.lift_trim + 2e-4 * error).clamp(-most, most);
        }
        let wanted = (0.5 * climb - 1.2 * s.velocity.z).clamp(-1.0, 1.0);
        let up = (s.attitude * DVec3::Z).z.max(0.5);
        let push = (1.0 + (wanted + self.lift_trim) / self.gravity).max(0.0) / up;
        let command = self.steady.command * push.sqrt();
        self.range.stick(command).clamp(0.02, 0.95)
    }

    fn hold_soft(&mut self, view: &RcView, target: DVec3) -> ([f64; 3], f64) {
        let s = view.state;
        let error = target - s.position;
        let ahead = (s.attitude * DVec3::X).with_z(0.0).normalize_or(DVec3::X);
        let left = DVec3::Z.cross(ahead);
        let flat = error.with_z(0.0).clamp_length_max(3.0);
        let wanted = 0.25 * flat - 0.8 * s.velocity;
        let degrees = |axis: DVec3| (wanted.dot(axis) / self.gravity).atan().to_degrees();
        let sticks = self.lean([-degrees(left), degrees(ahead)]);
        (sticks, self.lift(view, error.z))
    }

    fn hold(&mut self, view: &RcView, target: DVec3) -> ([f64; 3], f64) {
        let s = view.state;
        let error = target - s.position;
        let forward = s.attitude * DVec3::X;
        let ahead = dvec3(forward.x, forward.y, 0.0).normalize_or(DVec3::X);
        let left = DVec3::Z.cross(ahead);
        let flat = dvec3(error.x, error.y, 0.0).clamp_length_max(3.0);
        if view.phase == Phase::Flying && matches!(self.current, Order::HoldInWind(_)) {
            self.against = (self.against + 5e-5 * flat).clamp_length_max(0.4);
        }
        let against = self.against;
        let lean = |axis: DVec3| {
            let e = error.dot(axis).clamp(-3.0, 3.0);
            (0.12 * e + against.dot(axis) - 0.14 * s.velocity.dot(axis)).clamp(-0.5, 0.5)
        };
        let climb = error.z.clamp(-4.0, 4.0);
        if view.phase == Phase::Flying {
            self.trim = (self.trim + 5e-5 * climb).clamp(-0.1, 0.1);
        }
        let up = (s.attitude * DVec3::Z).z.max(0.5);
        let throttle = self.steady.throttle + self.trim + 0.06 * climb - 0.06 * s.velocity.z;
        (
            [-lean(left), lean(ahead), 0.0],
            (throttle / up).clamp(0.02, 0.9),
        )
    }
}
