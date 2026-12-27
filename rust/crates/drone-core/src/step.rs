use crate::collide;
use crate::contact::{
    self, Contact, Contacts, FRICTION, Impact, Listener, Motion, POINTS_PER_PART, RESTITUTION,
    Touches, contact_points,
};
use crate::fault::Faults;
use crate::part::reach;
use crate::state::{DELAY_SLOTS, Inputs, State, inertia, rotor_momentum};
use crate::world::{Ground, World};
use drone_params::DroneParams;
use drone_power::{Air, advance_omega, loads, solve_bus};
use glam::{DMat3, DQuat, DVec3, dvec3};

/// Ce qui s'est passé pendant un sous-pas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepReport {
    /// Choc ou appui le plus fort.
    pub impact: Option<Impact>,
    /// Somme des impulsions normales, N·s.
    pub impulse: f64,
    pub battery_collapsed: bool,
}

/// Avance d'un sous-pas `dt`, en secondes.
///
/// Point milieu en rotation, semi-implicite en translation. Le retard de l'ESC est
/// arrondi à un nombre entier de sous-pas.
pub fn step(s: &mut State, p: &DroneParams, input: &Inputs, world: &World, dt: f64) -> StepReport {
    advance(s, p, input, world, dt, None, None)
}

/// Comme [`step`], au bit près, et remplit `touches` avec les chocs de ce sous-pas.
pub fn step_touching(
    s: &mut State,
    p: &DroneParams,
    input: &Inputs,
    world: &World,
    dt: f64,
    touches: &mut Touches,
) -> StepReport {
    touches.clear();
    advance(s, p, input, world, dt, Some(touches), None)
}

/// Comme [`step_touching`], avec des rotors abîmés. Sans défaut, les forces sont les mêmes ;
/// seul l'angle des hélices avance.
pub fn step_faulty(
    s: &mut State,
    p: &DroneParams,
    input: &Inputs,
    world: &World,
    dt: f64,
    touches: &mut Touches,
    faults: &mut Faults,
) -> StepReport {
    touches.clear();
    advance(s, p, input, world, dt, Some(touches), Some(faults))
}

fn advance(
    s: &mut State,
    p: &DroneParams,
    input: &Inputs,
    world: &World,
    dt: f64,
    mut touches: Option<&mut Touches>,
    mut faults: Option<&mut Faults>,
) -> StepReport {
    let env = &input.env;
    let air = Air {
        density_ratio: env.rho / p.rho_ref,
        sound_speed: env.sound_speed,
        thin_air_factor: env.thin_air_factor,
        mach_curve: env.mach_curve.as_ref(),
    };
    let inv_inertia = inertia(p).inverse();

    // Attitude au milieu du sous-pas.
    let start = s.omega;
    let w0 = inv_inertia * (s.attitude.inverse() * s.angular_momentum - rotor_momentum(p, &start));
    let mid = s.attitude * DQuat::from_scaled_axis(w0 * (0.5 * dt));
    let to_body = mid.inverse();

    let velocity = s.velocity;
    let air_speed = |r: DVec3, wind: DVec3| to_body * (velocity - wind) + w0.cross(r);
    let hub: [DVec3; 4] =
        std::array::from_fn(|i| air_speed(DVec3::from_array(p.rotors[i].pos_m), input.wind[i]));

    // Moteurs et batterie.
    let mut cmd = delayed_command(s, p, &input.motor_cmd, dt);
    // Un ESC sans courant ne compte pas pour la batterie.
    let mut driven = start;
    if let Some(faults) = &faults {
        for (i, f) in faults.rotors.iter().enumerate() {
            if f.cut || f.seized {
                (cmd[i], driven[i]) = (0.0, 0.0);
            }
        }
    }
    let bus = solve_bus(p, &s.battery, &cmd, &driven, env.battery_r_factor);
    for (i, r) in p.rotors.iter().enumerate() {
        let current = bus.motor_current[i];
        s.omega[i] = advance_omega(r, &air, start[i], current, hub[i].z, dt);
        if faults.as_ref().is_some_and(|f| f.rotors[i].seized) {
            s.omega[i] = 0.0;
        }
    }
    s.current = bus.current;
    s.battery.advance(p, &bus, env.battery_r_factor, dt);
    let omega_mid = std::array::from_fn(|i| 0.5 * (start[i] + s.omega[i]));

    // Efforts extérieurs, dans le corps. Le couple du moteur, lui, est interne :
    // il passe par le moment cinétique des rotors.
    let (mut force, mut torque) = (DVec3::ZERO, DVec3::ZERO);
    for (i, r) in p.rotors.iter().enumerate() {
        let l = loads(&r.prop, &air, omega_mid[i], hub[i].to_array());
        let mut f = dvec3(l.drag[0], l.drag[1], l.thrust);
        if let Some(faults) = faults.as_deref_mut() {
            let angle = faults.turn(i, r.spin * omega_mid[i], dt);
            let fault = faults.rotors[i];
            let (bent, twist) = fault.bend(f, angle);
            f = bent;
            torque += twist;
            // Rotation du rotor vue du monde, et quantité de mouvement de son balourd.
            let turning = w0 + DVec3::Z * (r.spin * omega_mid[i]);
            let carried = mid * turning.cross(fault.heavy_side(angle));
            f += to_body * faults.shake(i, carried, dt);
        }
        force += f;
        torque += DVec3::from_array(r.pos_m).cross(f);
        torque += dvec3(l.moment[0], l.moment[1], -r.spin * l.torque);
    }
    let cop = DVec3::from_array(p.body.cop_m);
    let va = air_speed(cop, input.wind[4]);
    let drag = -0.5 * env.rho * va.length() * DVec3::from_array(p.body.cda_m2) * va;
    force += drag;
    torque += cop.cross(drag);
    torque -= air.density_ratio * p.body.c2_n_m_s2 * w0.length() * w0;

    // Vitesses sans contact.
    let torque = mid * torque;
    let l_mid = s.angular_momentum + torque * (0.5 * dt);
    s.angular_momentum += torque * dt;
    s.velocity += (mid * force / p.body.mass_kg - DVec3::Z * env.gravity) * dt;
    s.specific_force = force / p.body.mass_kg;

    let mut report = StepReport {
        impact: None,
        impulse: 0.0,
        battery_collapsed: bus.collapsed,
    };
    let w = inv_inertia * (to_body * l_mid - rotor_momentum(p, &omega_mid));
    if let Ground::Scene(fixed) = &world.ground {
        let free = Motion {
            velocity: 0.5 * (velocity + s.velocity),
            spin: s.attitude * w,
        };
        let before = s.velocity;
        if let Some((impact, impulse)) =
            collide::advance(s, p, fixed, free, dt, touches.as_deref_mut())
        {
            (report.impact, report.impulse) = (impact, impulse);
            s.specific_force += to_body * (s.velocity - before) / dt;
            s.angular_accel = (s.omega_body(p) - w0) / dt;
            return report;
        }
    }
    let contacts = match world.ground {
        Ground::Flat(z) => near_ground(s, p, z, dt),
        _ => Contacts::new(),
    };
    if contacts.as_slice().is_empty() {
        s.attitude = (s.attitude * DQuat::from_scaled_axis(w * dt)).normalize();
        // Position exacte quand l'accélération est constante.
        s.position += 0.5 * dt * (velocity + s.velocity);
    } else {
        let r = DMat3::from_quat(s.attitude);
        let spin = s.attitude * s.omega_body(p);
        let mut m = Motion {
            velocity: s.velocity,
            spin,
        };
        let listener = touches.map(|touches| Listener {
            touches,
            attitude: s.attitude,
        });
        let (impact, push) = contact::solve(
            &mut m,
            &contacts,
            1.0 / p.body.mass_kg,
            r * inv_inertia * r.transpose(),
            dt,
            listener,
        );
        report.impulse = impact.map_or(0.0, |i| i.impulse);
        report.impact = impact.map(|i| Impact {
            point: s.position + i.point,
            ..i
        });
        s.specific_force += to_body * (m.velocity - s.velocity) / dt;
        s.velocity = m.velocity;
        s.set_omega_body(p, s.attitude.inverse() * m.spin);
        s.attitude = (DQuat::from_scaled_axis(m.spin * dt) * s.attitude).normalize();
        s.position += m.velocity * dt + push;
    }
    s.angular_accel = (s.omega_body(p) - w0) / dt;
    report
}

/// Points du drone qui peuvent atteindre le sol pendant ce sous-pas.
fn near_ground(s: &State, p: &DroneParams, ground: f64, dt: f64) -> Contacts {
    let mut near = Contacts::new();
    let height = s.position.z - ground;
    if height > reach(p) + s.velocity.length() * dt {
        return near;
    }
    let spin = s.attitude * s.omega_body(p);
    for (k, r) in contact_points(p).enumerate() {
        let arm = s.attitude * r;
        let gap = height + arm.z;
        if gap < (s.velocity + spin.cross(arm)).length() * dt + 1e-3 {
            near.push(Contact {
                arm,
                normal: DVec3::Z,
                gap,
                restitution: RESTITUTION,
                friction: FRICTION,
                object_id: 0,
                part: k / POINTS_PER_PART,
            });
        }
    }
    near
}

fn delayed_command(s: &mut State, p: &DroneParams, cmd: &[f64; 4], dt: f64) -> [f64; 4] {
    s.delayed_cmd.rotate_right(1);
    // Une commande illisible vaut zéro ; `clamp` laisserait passer un NaN.
    s.delayed_cmd[0] = cmd.map(|c| if c.is_nan() { 0.0 } else { c.clamp(0.0, 1.0) });
    if s.battery.empty {
        return [0.0; 4];
    }
    let slots = (p.battery.esc_delay_s / dt).round() as usize;
    s.delayed_cmd[slots.min(DELAY_SLOTS - 1)]
}
