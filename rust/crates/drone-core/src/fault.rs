//! Défauts mécaniques des rotors : ce qu'un dégât change aux forces, jamais aux capteurs ni
//! aux commandes de Betaflight.
use crate::state::{State, inertia};
use drone_params::DroneParams;
use glam::{DVec2, DVec3, dvec3};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RotorFault {
    /// Balourd, en kg·m, dans le repère qui tourne avec le rotor : force tournante de
    /// `m·r·Ω²` au moyeu.
    pub unbalance: DVec2,
    /// Centre de poussée vu du moyeu, en mètres, même repère : la portance inégale des pales.
    pub thrust_offset: DVec2,
    /// Inclinaison de l'axe de poussée, en radians, vers cette direction du corps.
    pub lean: DVec2,
    /// Moteur bloqué : régime nul. Le moment cinétique du rotor passe au châssis.
    pub seized: bool,
    /// ESC sans courant : le moteur ne pousse ni ne freine plus.
    pub cut: bool,
}

/// Défauts des quatre rotors, et angle de chaque hélice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Faults {
    pub rotors: [RotorFault; 4],
    /// Angle de l'hélice dans le corps, antihoraire vu de dessus, dans [0 ; 2π[.
    pub phase: [f64; 4],
    /// Quantité de mouvement du balourd au sous-pas précédent, dans le monde. Voir
    /// [`Faults::rebase`].
    pub carried: [DVec3; 4],
}

impl Faults {
    /// Angle au milieu d'un sous-pas, puis avance de tout le sous-pas.
    pub(crate) fn turn(&mut self, rotor: usize, speed: f64, dt: f64) -> f64 {
        let middle = self.phase[rotor] + 0.5 * speed * dt;
        self.phase[rotor] = (self.phase[rotor] + speed * dt).rem_euclid(TAU);
        middle
    }

    /// À appeler quand le balourd d'un rotor change : le morceau parti emporte sa quantité de
    /// mouvement, le drone ne reçoit aucun coup à cet instant.
    pub fn rebase(&mut self, rotor: usize) {
        self.carried[rotor] = DVec3::NAN;
    }

    /// Force du balourd sur le drone pendant ce sous-pas, dans le monde.
    ///
    /// La masse décalée tourne avec l'hélice : sa quantité de mouvement est `m·ω×r`, avec `ω`
    /// la rotation du rotor vue du monde. Le drone reçoit l'opposé de sa variation. La somme
    /// des impulsions reste donc bornée : un drone qui vibre ne dérive pas et ne gagne pas
    /// d'énergie, ce qu'une force `m·r·Ω²` posée dans le corps ne garantit pas.
    pub(crate) fn shake(&mut self, rotor: usize, now: DVec3, dt: f64) -> DVec3 {
        let before = std::mem::replace(&mut self.carried[rotor], now);
        if before.is_nan() {
            return DVec3::ZERO;
        }
        (before - now) / dt
    }
}

impl RotorFault {
    /// Balourd tourné de l'angle du rotor, dans le corps.
    pub(crate) fn heavy_side(&self, angle: f64) -> DVec3 {
        let (sin, cos) = angle.sin_cos();
        let v = self.unbalance;
        dvec3(cos * v.x - sin * v.y, sin * v.x + cos * v.y, 0.0)
    }

    /// Force de l'hélice et couple ajouté au moyeu, dans le corps. `angle` : celui du rotor.
    pub(crate) fn bend(&self, force: DVec3, angle: f64) -> (DVec3, DVec3) {
        let (sin, cos) = angle.sin_cos();
        let v = self.thrust_offset;
        let offset = dvec3(cos * v.x - sin * v.y, sin * v.x + cos * v.y, 0.0);
        let thrust = force.z;
        let tilt = self.lean.length();
        let mut bent = force;
        if tilt > 0.0 {
            let side = self.lean / tilt * (thrust * tilt.sin());
            bent = dvec3(force.x + side.x, force.y + side.y, thrust * tilt.cos());
        }
        (bent, offset.cross(DVec3::Z * thrust))
    }
}

/// Un obstacle arrête une pale : il prend `energy` joules à la rotation du rotor, au point
/// `point` du corps. La même impulsion, tangente au disque, pousse et fait tourner le drone.
/// Rend l'énergie vraiment prise.
///
/// L'obstacle est immobile : il arrête au plus la pale par rapport à lui, jamais il ne la
/// renvoie. Une pale lente dont le moyeu recule plus vite qu'elle n'avance ne reçoit donc rien,
/// et l'énergie totale ne monte jamais. C'est exact dans la convention du noyau, où le régime
/// d'un rotor est compté dans le monde ; compté par rapport au châssis, le bilan diffère de
/// `J·Ω·Δw_z`, 2 mJ au plus pour un lacet de 30 rad/s.
pub fn brake_rotor(s: &mut State, p: &DroneParams, rotor: usize, energy: f64, point: DVec3) -> f64 {
    let r = &p.rotors[rotor];
    let hub = DVec3::from_array(r.pos_m);
    let lever = (point - hub).with_z(0.0);
    let (radius, before) = (lever.length(), s.omega[rotor]);
    if radius < 1e-3 || before <= 0.0 || energy.is_nan() || energy <= 0.0 {
        return 0.0;
    }
    // Sens d'avance de la pale au point touché, et vitesse de la pale par rapport à l'obstacle.
    let along = DVec3::Z.cross(lever / radius) * r.spin;
    let hub_speed = s.attitude.inverse() * s.velocity + s.omega_body(p).cross(hub);
    let tip = before * radius + hub_speed.dot(along);
    if tip <= 0.0 {
        return 0.0;
    }
    // Le châssis reçoit la poussée au moyeu ; le rotor, le couple autour de son axe.
    let arm = hub.cross(along);
    let give = 1.0 / p.body.mass_kg + arm.dot(inertia(p).inverse() * arm);
    let stop = tip / (radius * radius / r.j_kg_m2 + give);
    let wanted = (before * before - 2.0 * energy / r.j_kg_m2).max(0.0).sqrt();
    let impulse = (r.j_kg_m2 * (before - wanted) / radius).min(stop);
    let after = before - impulse * radius / r.j_kg_m2;
    let push = along * -impulse;
    s.velocity += s.attitude * push / p.body.mass_kg;
    s.angular_momentum += s.attitude * point.cross(push);
    s.omega[rotor] = after;
    0.5 * r.j_kg_m2 * (before * before - after * after)
}
