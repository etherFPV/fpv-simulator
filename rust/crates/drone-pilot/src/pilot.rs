//! Pilote automatique simple, pour les vols scriptés : il ne fait que bouger les manches.
use crate::aim::Gaze;
use crate::hover::{Hover, Throttle};
use crate::rates::Rates;
use crate::sight::Seen;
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
    /// Comme `Hold`, avec ces manches à la place de ceux qui ne sont pas nuls (roulis, tangage,
    /// lacet).
    Nudge(DVec3, [f64; 3]),
    /// Comme `Hold`, et annule peu à peu un vent moyen. Sans vent, cela ferait dépasser le point.
    HoldInWind(DVec3),
    /// Comme `Hold`, pour un drone lent sous une autre gravité : l'accélération voulue donne
    /// l'inclinaison.
    HoldSoft(DVec3),
    /// Comme `HoldSoft`, dans le vent de n'importe quel monde : tout y est compté en m/s².
    HoldSoftInWind(DVec3),
    /// Mode Angle : inclinaison tenue, à droite puis en avant, en degrés, à cette hauteur.
    Lean { degrees: [f64; 2], height: f64 },
    /// Mode Angle, manches au centre, gaz en bas.
    Sink,
    /// Suivre le tracé donné au départ, en mode Acro, sans tourner le nez.
    Follow,
    /// Comme `Follow`, à côté du tracé.
    FollowAside(DVec3),
    /// Suivre le tracé à cette allure, depuis ce point quand la poursuite commence : distance
    /// depuis le début du tracé.
    Pursue { pace: f64, from_m: f64 },
    /// Viser cette cible en restant à cette distance, jamais plus bas que `floor_m`, en mode Acro.
    /// Voir [`Pilot::with_gaze`].
    Aim {
        seen: Seen,
        range_m: f64,
        floor_m: f64,
    },
    /// Aller à ce point en regardant ailleurs, en mode Acro. Voir [`Pilot::with_gaze`].
    Go {
        to: DVec3,
        pace_mps: f64,
        look: DVec3,
    },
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
    /// Même rôle pour `HoldSoftInWind`, en m/s².
    push_back: DVec3,
    track: Track,
    rates: Rates,
    gravity: f64,
    device: Device,
    gaze: Option<Gaze>,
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
            push_back: DVec3::ZERO,
            track,
            rates,
            gravity,
            device,
            gaze: None,
        }
    }
}

fn channel(x: f64) -> u16 {
    (1500.0 + 500.0 * x.clamp(-1.0, 1.0)).round() as u16
}

impl RcSource for Pilot {
    fn channels(&mut self, view: &RcView) -> Option<[u16; 16]> {
        // La boucle n'attend jamais : consigne occupée, on garde la précédente.
        let before = self.current;
        if let Ok(order) = self.orders.0.try_lock() {
            self.current = *order;
        }
        let mut c = [1000; 16];
        c[..4].copy_from_slice(&[1500, 1500, 1000, 1500]);
        let (sticks, throttle) = match self.current {
            Order::Unplugged => return None,
            Order::Disarmed => {
                self.trim = 0.0;
                if let Some(gaze) = &mut self.gaze {
                    gaze.rest();
                }
                self.lift_trim = 0.0;
                self.against = DVec3::ZERO;
                self.push_back = DVec3::ZERO;
                self.track.restart();
                return Some(c);
            }
            Order::Armed => ([0.0; 3], 0.0),
            Order::Acro { sticks, throttle } => (sticks, throttle),
            Order::Hold(target) | Order::HoldInWind(target) => {
                c[ANGLE_CHANNEL] = 2000;
                self.hold(view, target)
            }
            Order::HoldSoft(target) | Order::HoldSoftInWind(target) => {
                c[ANGLE_CHANNEL] = 2000;
                self.hold_soft(view, target)
            }
            Order::Lean { degrees, height } => {
                c[ANGLE_CHANNEL] = 2000;
                let error = height - view.state.position.z;
                (self.lean(degrees), self.lift(view, error))
            }
            Order::Sink => {
                c[ANGLE_CHANNEL] = 2000;
                ([0.0; 3], 0.0)
            }
            Order::Nudge(target, asked) => {
                c[ANGLE_CHANNEL] = 2000;
                let (held, throttle) = self.hold(view, target);
                let pick = |k: usize| if asked[k] == 0.0 { held[k] } else { asked[k] };
                (std::array::from_fn(pick), throttle)
            }
            Order::Follow => self.track.steer(view.state),
            Order::Aim { .. } | Order::Go { .. } if self.gaze.is_none() => ([0.0; 3], 0.0),
            Order::Aim {
                seen,
                range_m,
                floor_m,
            } => {
                let gaze = self.gaze.as_mut().expect("contrôlé au-dessus");
                if !matches!(before, Order::Aim { .. }) {
                    gaze.look_again();
                }
                gaze.steer(view.state, view.time_s, &seen, range_m, floor_m)
            }
            Order::Go { to, pace_mps, look } => {
                let gaze = self.gaze.as_mut().expect("contrôlé au-dessus");
                gaze.go(view.state, to, pace_mps, look)
            }
            Order::FollowAside(shift) => {
                let mut state = *view.state;
                state.position -= shift;
                self.track.steer(&state)
            }
            Order::Pursue { pace, from_m } => {
                if !matches!(before, Order::Pursue { .. }) {
                    self.track.seek(from_m);
                }
                self.track.set_pace(pace);
                self.track.steer(view.state)
            }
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
    /// Sait aussi viser.
    pub fn with_gaze(mut self, gaze: Gaze) -> Self {
        self.gaze = Some(gaze);
        self
    }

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
        let wanted = if matches!(self.current, Order::HoldSoftInWind(_)) {
            if view.phase == Phase::Flying {
                // Un reste d'inclinaison pour freiner et revenir.
                let most = self.gravity * (0.8 * self.rates.angle_limit).to_radians().tan();
                self.push_back = (self.push_back + 1e-4 * flat).clamp_length_max(most);
            }
            0.5 * flat - 1.2 * s.velocity + self.push_back
        } else {
            0.25 * flat - 0.8 * s.velocity
        };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hover::hover;
    use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
    use drone_params::DroneParams;
    use drone_runtime::FcReport;
    use glam::DQuat;

    /// Plus grand écart, en m, dans les 10 dernières secondes de 60 s de vent régulier. Noyau seul :
    /// Betaflight est remplacé par une attitude qui suit la consigne en 0,3 s.
    fn drift(order: fn(DVec3) -> Order, wind: DVec3) -> f64 {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let settings = include_str!("../../drone-headless/essais/titan-5inch/betaflight.txt");
        let p = DroneParams::from_toml(text).unwrap();
        let env = Environment {
            gravity: 1.35,
            rho: 5.4,
            sound_speed: 195.0,
            ..Environment::default()
        };
        let range = Throttle::read(settings).unwrap();
        let rates = Rates::read(settings).unwrap();
        let steady = hover(&p, &env, range).unwrap();
        let orders = Orders::default();
        let (track, device) = (Track::default(), Device::Other);
        let mut pilot = orders.pilot(steady, range, track, rates.clone(), env.gravity, device);
        let home = DVec3::Z * 5.0;
        orders.set(order(home));
        let world = World::flat(-1e6);
        let mut s = State::new(&p, home, DQuat::IDENTITY);
        let (mut lean, mut worst) = (DVec3::ZERO, 0.0_f64);
        for ms in 0..60_000_u32 {
            let c = pilot
                .channels(&RcView {
                    step: u64::from(ms),
                    time_s: f64::from(ms) * 1e-3,
                    phase: Phase::Flying,
                    state: &s,
                    fc: &FcReport::default(),
                })
                .unwrap();
            // Inclinaison demandée par ces manches, en radians, à droite puis en avant.
            let asked = |axis: usize| {
                let stick = (f64::from(c[axis]) - 1500.0) / 500.0;
                let share = rates.requested(axis, stick) / rates.requested(axis, 1.0);
                (share * rates.angle_limit).to_radians()
            };
            lean += (DVec3::new(asked(0), asked(1), 0.0) - lean) * (1e-3 / 0.3);
            let input = Inputs {
                motor_cmd: [range.command((f64::from(c[2]) - 1000.0) / 1000.0); 4],
                wind: [wind; 5],
                env: env.clone(),
            };
            for _ in 0..(1e-3 / SUBSTEP_S).round() as u32 {
                s.attitude = DQuat::from_scaled_axis(lean);
                s.angular_momentum = DVec3::ZERO;
                step(&mut s, &p, &input, &world, SUBSTEP_S);
            }
            if ms > 50_000 {
                worst = worst.max(s.position.distance(home));
            }
        }
        worst
    }

    #[test]
    fn soft_pilot_holds_in_wind() {
        // Vent moyen de `titan-vent.toml` à 5 m de haut.
        let wind = DVec3::new(1.5, 1.0, 0.0);
        let held = drift(Order::HoldSoftInWind, wind);
        assert!(held < 0.5, "{held}");
        // Sans apprendre le vent, il reste loin du point.
        let left = drift(Order::HoldSoft, wind);
        assert!(left > 1.0, "{left}");
        println!("{held:.2} m, {left:.2} m sans apprendre le vent");
    }

    /// La correction de hauteur ne s'accumule qu'à moins de 1 m du but : plus loin, elle ferait dépasser.
    #[test]
    fn height_is_learned_near_the_target_only() {
        let settings = include_str!("../../drone-headless/essais/titan-5inch/betaflight.txt");
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let p = DroneParams::from_toml(text).unwrap();
        let range = Throttle::read(settings).unwrap();
        let rates = Rates::read(settings).unwrap();
        let steady = hover(&p, &Environment::default(), range).unwrap();
        let state = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        for (height, learns) in [(-1.1, false), (-0.9, true), (0.9, true), (1.1, false)] {
            let orders = Orders::default();
            let track = Track::default();
            let mut pilot = orders.pilot(steady, range, track, rates.clone(), 9.8, Device::Other);
            orders.set(Order::HoldSoft(DVec3::Z * height));
            let view = RcView {
                step: 0,
                time_s: 0.0,
                phase: Phase::Flying,
                state: &state,
                fc: &FcReport::default(),
            };
            pilot.channels(&view).unwrap();
            assert_eq!(pilot.lift_trim != 0.0, learns, "{height} m");
        }
    }
}
