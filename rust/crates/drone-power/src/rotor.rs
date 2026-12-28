use drone_params::{Motor, Prop, Rotor, Table};
use std::f64::consts::PI;

/// Pertes à grande vitesse de bout de pale, selon le nombre de Mach.
#[derive(Clone, Debug, PartialEq)]
pub struct MachCurve {
    pub thrust: Table,
    pub torque: Table,
}

/// L'air vu par une hélice.
#[derive(Clone, Copy, Debug)]
pub struct Air<'a> {
    /// ρ/ρ_ref, où ρ_ref est la densité du banc. Nul : pas d'air.
    pub density_ratio: f64,
    pub sound_speed: f64,
    /// Efficacité de poussée dans un air très fin ; 1 sur Terre.
    pub thin_air_factor: f64,
    pub mach_curve: Option<&'a MachCurve>,
}

impl Default for Air<'_> {
    fn default() -> Self {
        Self {
            density_ratio: 1.0,
            sound_speed: 340.0,
            thin_air_factor: 1.0,
            mach_curve: None,
        }
    }
}

/// Efforts d'une hélice, dans le repère du corps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loads {
    /// Selon l'axe z.
    pub thrust: f64,
    /// Couple résistant, positif ; appliqué au corps en `−spin·torque·ẑ`.
    pub torque: f64,
    /// Traînée dans le plan de l'hélice.
    pub drag: [f64; 2],
    /// Moment de translation, qui cabre le drone en avançant.
    pub moment: [f64; 2],
}

/// Part de la poussée statique que la portance de translation ne dépasse pas.
const LIFT_LIMIT: f64 = 0.7;
/// Part de la vitesse `Ω·D` que la vitesse de côté ne dépasse pas dans kh et kM.
const SIDE_LIMIT: f64 = 0.25;

fn advance_ratio(p: &Prop, omega: f64, axial: f64) -> f64 {
    // Sous 1 rad/s les efforts sont négligeables : la borne évite la division par zéro.
    2.0 * PI * axial / (omega.max(1.0) * p.diameter_m)
}

fn mach_factors(p: &Prop, air: &Air, omega: f64) -> (f64, f64) {
    air.mach_curve.map_or((1.0, 1.0), |c| {
        let mach = 0.5 * omega * p.diameter_m / air.sound_speed;
        (c.thrust.at(mach), c.torque.at(mach))
    })
}

/// Efforts au régime `omega`. `air_speed` : vitesse du moyeu par rapport à l'air, dans le corps.
pub fn loads(p: &Prop, air: &Air, omega: f64, air_speed: [f64; 3]) -> Loads {
    let s = air.density_ratio;
    let [vx, vy, vz] = air_speed;
    let j = advance_ratio(p, omega, vz);
    let (mt, mq) = mach_factors(p, air, omega);
    let square = omega * omega;
    let side = vx.hypot(vy);
    let limit = p.v_perp_max.min(SIDE_LIMIT * omega * p.diameter_m);
    let k = if side > limit { limit / side } else { 1.0 };
    let (bx, by) = (vx * k, vy * k);
    let ct = p.ct.at(j);
    // La portance s'éteint avec la poussée : sinon une hélice qui avance trop vite dans son axe
    // rendrait plus d'énergie qu'elle n'en reçoit.
    let lift = (p.kh * (bx * bx + by * by)).min(LIFT_LIMIT * p.kf * square) * ct.clamp(0.0, 1.0);
    let drag = -s * p.lambda * omega;
    let moment = s * p.km * omega;
    Loads {
        thrust: s * air.thin_air_factor * mt * (p.kf * square * ct + lift),
        torque: s * mq * p.kq * square * p.cq.at(j),
        drag: [drag * vx, drag * vy],
        moment: [moment * by, -moment * bx],
    }
}

/// Courant moteur imposé par l'ESC pour une commande de 0 à 1.
///
/// Commande nulle (désarmé, batterie vide) : aucun courant, l'hélice est en roue libre. Le frein
/// à l'arrêt des ESC (« Brake on stop ») est coupé par défaut [Supposé : réglage d'usine rapporté
/// pour BLHeli_S et BLHeli_32]. Au-dessus de zéro, l'ESC freine en baissant le régime.
pub fn esc_current(m: &Motor, cmd: f64, vb: f64, omega: f64) -> f64 {
    if cmd <= 0.0 {
        return 0.0;
    }
    ((cmd * vb - omega / m.kv_rad_s_v) / m.r_eff_ohm).clamp(-m.i_brake_max_a, m.i_drive_max_a)
}

/// Régime après `dt`, schéma semi-implicite stable. Jamais négatif.
/// `axial` : vitesse du moyeu par rapport à l'air, selon l'axe.
pub fn advance_omega(r: &Rotor, air: &Air, omega: f64, current: f64, axial: f64, dt: f64) -> f64 {
    let (m, p) = (&r.motor, &r.prop);
    let k = 1.0 / m.kv_rad_s_v;
    let (_, mq) = mach_factors(p, air, omega);
    let kq = air.density_ratio * mq * p.kq * p.cq.at(advance_ratio(p, omega, axial));
    let torque = k * (current - m.i0_a) - kq * omega * omega;
    // Hors limitation, le courant baisse quand le régime monte.
    // Un courant exactement nul est celui d'un ESC qui ne commande pas : roue libre.
    let free = current != 0.0 && current > -m.i_brake_max_a && current < m.i_drive_max_a;
    let slope = if free { k * k / m.r_eff_ohm } else { 0.0 } + 2.0 * kq.abs() * omega;
    (omega + dt * torque / (r.j_kg_m2 + dt * slope)).max(0.0)
}
