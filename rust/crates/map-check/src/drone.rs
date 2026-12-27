//! Ce que la fiche d'un drone permet : taille, poussée, vitesse.
use crate::rules::Class;
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, contact_points, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3};
use std::fmt;

/// Part de la poussée gardée pour se diriger [supposé].
const RESERVE: f64 = 0.2;
/// Durée d'un essai : les moteurs sont lancés, la batterie n'a presque pas baissé.
const SETTLE_STEPS: u32 = 800;
/// Au-delà, aucun drone connu ici.
const SPEED_LIMIT: f64 = 80.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Drone {
    pub id: String,
    pub params_blake3: String,
    pub class: Class,
    /// Du centre de gravité au point le plus éloigné, hélices comprises.
    pub radius_m: f64,
    /// Accélération ressentie possible à l'arrêt, réserve déduite.
    pub thrust_mps2: f64,
    /// Vitesse de palier la plus forte, réserve déduite.
    pub top_speed_mps: f64,
    pub(crate) gravity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DroneRefused {
    /// Rayon en mètres.
    TooBig(f64),
    /// Poussée utilisable, en g.
    TooWeak(f64),
}

impl fmt::Display for DroneRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig(r) => write!(f, "rayon de {r:.3} m : aucun seuil connu au-delà de 0,18 m"),
            Self::TooWeak(g) => write!(f, "poussée utilisable de {g:.2} g : trop faible"),
        }
    }
}

impl std::error::Error for DroneRefused {}

impl Drone {
    pub fn new(p: &DroneParams) -> Result<Self, DroneRefused> {
        let disc =
            |r: &drone_params::Rotor| DVec3::from_array(r.pos_m).length() + 0.5 * r.prop.diameter_m;
        let radius_m = contact_points(p)
            .map(DVec3::length)
            .chain(p.rotors.iter().map(disc))
            .fold(0.0, f64::max);
        let class = Class::of(radius_m).ok_or(DroneRefused::TooBig(radius_m))?;
        let gravity = Environment::default().gravity;

        let still = |command| settled(p, command, 0.0, 1.0).z;
        let thrust_mps2 = (1.0 - RESERVE) * still(1.0);
        if thrust_mps2 < 1.1 * gravity {
            return Err(DroneRefused::TooWeak(thrust_mps2 / gravity));
        }
        let command = bisect(0.0, 1.0, |c| still(c) < thrust_mps2);
        // Penché juste assez pour garder l'altitude : avance-t-il encore plus vite ?
        let pushed = |speed| {
            let lean = bisect(0.0, 1.0, |c| settled(p, command, speed, c).z < gravity);
            settled(p, command, speed, lean).x > 0.0
        };
        Ok(Self {
            id: p.identity.drone_id.clone(),
            params_blake3: p.identity.params_blake3.clone(),
            class,
            radius_m,
            thrust_mps2,
            top_speed_mps: bisect(0.0, SPEED_LIMIT, pushed),
            gravity,
        })
    }

    /// Accélération ressentie possible à cette vitesse : toute la réserve à l'arrêt, juste de quoi
    /// se porter à la vitesse la plus forte. Forme en carré de la vitesse [supposé].
    pub(crate) fn felt_at(&self, speed: f64) -> f64 {
        let share = (speed / self.top_speed_mps).min(1.0);
        self.gravity + (self.thrust_mps2 - self.gravity) * (1.0 - share * share)
    }
}

/// Dernière valeur où `low_side` est vrai.
fn bisect(mut low: f64, mut high: f64, low_side: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..12 {
        let middle = 0.5 * (low + high);
        if low_side(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Force par kilo sans la pesanteur, dans le monde, à vitesse horizontale imposée vers x, le nez
/// baissé d'un angle de cosinus `lean`.
fn settled(p: &DroneParams, command: f64, speed: f64, lean: f64) -> DVec3 {
    let half = |sign: f64| (0.5 * (1.0 + sign * lean)).max(0.0).sqrt();
    let attitude = DQuat::from_xyzw(0.0, half(-1.0), 0.0, half(1.0));
    let world = World::empty();
    let input = Inputs {
        motor_cmd: [command; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment::default(),
    };
    let mut s = State::new(p, DVec3::ZERO, attitude);
    for _ in 0..SETTLE_STEPS {
        s.velocity = DVec3::X * speed;
        s.attitude = attitude;
        s.angular_momentum = DVec3::ZERO;
        step(&mut s, p, &input, &world, SUBSTEP_S);
    }
    attitude * s.specific_force
}
