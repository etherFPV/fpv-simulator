use crate::contact::contact_points;
use drone_params::DroneParams;
use drone_power::{BatteryState, MachCurve};
use glam::{DMat3, DQuat, DVec3};

/// Bornes hautes. Gravité et densité : format des mondes ; le record prévu est Titan, 5,4 kg/m³.
const MAX_GRAVITY: f64 = 25.0;
const MAX_RHO: f64 = 10.0;
/// Supposé : le double du vent le plus fort de la météo.
const MAX_WIND: f64 = 50.0;

/// Le milieu où vole le drone. Rien de tout cela n'est constant dans le code.
#[derive(Clone, Debug, PartialEq)]
pub struct Environment {
    /// Gravité, vers le bas.
    pub gravity: f64,
    /// Densité de l'air ; nulle dans le vide.
    pub rho: f64,
    pub sound_speed: f64,
    /// Résistance de la batterie, plus forte au froid.
    pub battery_r_factor: f64,
    pub thin_air_factor: f64,
    pub mach_curve: Option<MachCurve>,
}

impl Environment {
    /// Valeurs finies et possibles, avec ce vent. L'air et la gravité peuvent être nuls.
    pub fn is_valid(&self, wind: DVec3) -> bool {
        let positive = |x: f64| x.is_finite() && x > 0.0;
        let not_negative = |x: f64| x.is_finite() && x >= 0.0;
        (0.0..=MAX_GRAVITY).contains(&self.gravity)
            && (0.0..=MAX_RHO).contains(&self.rho)
            && wind.length() <= MAX_WIND
            && not_negative(self.thin_air_factor)
            && positive(self.sound_speed)
            && positive(self.battery_r_factor)
    }
}

impl Default for Environment {
    /// Terre au niveau de la mer.
    fn default() -> Self {
        Self {
            gravity: 9.80665,
            rho: 1.225,
            sound_speed: 340.0,
            battery_r_factor: 1.0,
            thin_air_factor: 1.0,
            mach_curve: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    /// Commandes de 0 à 1, dans l'ordre Betaflight.
    pub motor_cmd: [f64; 4],
    /// Vent, dans le monde, à chaque moyeu puis au centre de poussée du châssis.
    pub wind: [DVec3; 5],
    pub env: Environment,
}

/// Commandes gardées pour le retard de l'ESC, 2 ms au plus : la nouvelle et les huit d'avant.
pub(crate) const DELAY_SLOTS: usize = 9;

/// Tout ce qui évolue. Copier l'état et le rejouer donne le même vol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Centre de gravité, dans le monde.
    pub position: DVec3,
    pub velocity: DVec3,
    /// Corps vers monde.
    pub attitude: DQuat,
    /// Moment cinétique total, rotors compris, dans le monde.
    pub angular_momentum: DVec3,
    /// Régimes moteur, rad/s par rapport au châssis.
    pub omega: [f64; 4],
    pub battery: BatteryState,
    /// Courant de la batterie au dernier sous-pas, négatif en recharge.
    pub current: f64,
    /// Force par unité de masse hors gravité, chocs compris, au centre de gravité, dans le corps.
    pub specific_force: DVec3,
    /// Accélération angulaire du dernier sous-pas, dans le corps.
    pub angular_accel: DVec3,
    /// Commandes en attente, la plus récente en premier.
    pub(crate) delayed_cmd: [[f64; 4]; DELAY_SLOTS],
}

impl State {
    /// Immobile, moteurs arrêtés, batterie pleine.
    pub fn new(p: &DroneParams, position: DVec3, attitude: DQuat) -> Self {
        Self {
            position,
            velocity: DVec3::ZERO,
            attitude: attitude.normalize(),
            angular_momentum: DVec3::ZERO,
            omega: [0.0; 4],
            battery: BatteryState::new(p, 1.0),
            current: 0.0,
            specific_force: DVec3::ZERO,
            angular_accel: DVec3::ZERO,
            delayed_cmd: [[0.0; 4]; DELAY_SLOTS],
        }
    }

    /// Posé à plat sur le point `ground`, tourné de `yaw` radians vers la gauche.
    pub fn on_ground(p: &DroneParams, ground: DVec3, yaw: f64) -> Self {
        let lowest = contact_points(p).map(|r| r.z).fold(f64::INFINITY, f64::min);
        let position = ground - DVec3::Z * lowest;
        Self::new(p, position, DQuat::from_rotation_z(yaw))
    }

    /// Vitesse de rotation du châssis, dans le corps.
    pub fn omega_body(&self, p: &DroneParams) -> DVec3 {
        let l = self.attitude.inverse() * self.angular_momentum;
        inertia(p).inverse() * (l - rotor_momentum(p, &self.omega))
    }

    /// Impose la rotation du châssis, à régimes moteur inchangés.
    pub fn set_omega_body(&mut self, p: &DroneParams, w: DVec3) {
        self.angular_momentum = self.attitude * (inertia(p) * w + rotor_momentum(p, &self.omega));
    }

    pub fn is_finite(&self) -> bool {
        self.position.is_finite()
            && self.velocity.is_finite()
            && self.attitude.is_finite()
            && self.angular_momentum.is_finite()
            && self.omega.iter().all(|w| w.is_finite())
            && self.battery.soc.is_finite()
            && self.battery.vb.is_finite()
            && self.battery.vp.is_finite()
            && self.current.is_finite()
            && self.specific_force.is_finite()
            && self.angular_accel.is_finite()
    }
}

pub(crate) fn inertia(p: &DroneParams) -> DMat3 {
    // Tenseur symétrique : lignes ou colonnes, c'est pareil.
    DMat3::from_cols_array_2d(&p.body.inertia_kg_m2)
}

pub(crate) fn rotor_momentum(p: &DroneParams, omega: &[f64; 4]) -> DVec3 {
    let z = p
        .rotors
        .iter()
        .zip(omega)
        .map(|(r, w)| r.spin * r.j_kg_m2 * w);
    DVec3::Z * z.sum::<f64>()
}
