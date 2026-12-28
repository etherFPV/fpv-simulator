//! Bilan d'énergie commun aux essais de choc et de vent.
use drone_runtime::Sim;
use glam::{DQuat, DVec3};

/// Une hélice au balourd `h` (kg·m) porte la quantité de mouvement `c = ω × h` en plus de celle
/// de son moyeu : son énergie compte le terme croisé `v_moyeu · c`. Sans lui, l'énergie du
/// drone seul monte et descend à chaque tour d'une hélice abîmée. `frame` : vitesse du repère.
pub fn unbalance_energy(sim: &Sim, frame: DVec3) -> f64 {
    let (s, p) = (sim.state(), sim.worn());
    let turn = s.attitude * s.omega_body(p);
    let rotors = p.rotors.iter().zip(&s.omega);
    rotors
        .zip(sim.damage().faults().carried)
        .filter(|(_, c)| c.is_finite())
        .map(|((r, o), c)| {
            // `c` date du milieu du dernier sous-pas : un huitième de milliseconde plus tôt.
            let axis = s.attitude * DVec3::Z;
            let ahead = DQuat::from_axis_angle(axis, (r.spin * o + turn.dot(axis)) * 1.25e-4);
            let hub = s.velocity - frame + turn.cross(s.attitude * DVec3::from_array(r.pos_m));
            hub.dot(ahead * c)
        })
        .sum()
}
