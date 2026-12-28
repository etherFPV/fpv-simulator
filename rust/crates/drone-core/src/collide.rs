//! Avance le drone d'un sous-pas dans un décor complet : contacts, impulsions, puis trajet
//! limité au premier obstacle, et de même pour le temps restant.
use crate::contact::{self, Impact, Listener, Motion, Touches};
use crate::nearby::{Nearby, Pieces};
use crate::part;
use crate::state::{State, inertia};
use crate::sweep::{Travel, free_fraction};
use crate::touch::{Known, SKIN, Stance, contacts};
use crate::world::Fixed;
use drone_params::DroneParams;
use glam::{DQuat, DVec3};
use parry3d_f64::bounding_volume::BoundingVolume;

/// Obstacles successifs traités dans un sous-pas. Au-delà, le temps restant est perdu :
/// le drone s'arrête devant l'obstacle au lieu de le traverser.
const MAX_STOPS: usize = 6;
/// Sorties successives d'un départ enfoncé, par exemple dans un coin.
const MAX_EXITS: usize = 8;

/// Rend `None` sans rien changer si aucun obstacle n'est à portée. `free` est le mouvement
/// moyen du sous-pas sans contact, dans le monde. Sinon, le choc le plus fort et la somme des
/// impulsions normales.
pub(crate) fn advance(
    s: &mut State,
    p: &DroneParams,
    world: &Fixed,
    free: Motion,
    dt: f64,
    mut touches: Option<&mut Touches>,
) -> Option<(Option<Impact>, f64)> {
    // Marge pour le trajet et pour l'arc décrit par le bout du drone.
    let swing = free.spin.length() * part::reach(p);
    let room = 2.0 * SKIN + (free.velocity.length() + swing) * dt;
    let stance = Stance::new(s.position, s.attitude);
    let area = part::parts(p)
        .map(|part| stance.bounds(&part, part.margin + room))
        .reduce(|a, b| a.merged(&b))?;
    let mut pieces = Pieces::new();
    let world = &Nearby::new(world, area, &mut pieces);
    if world.is_empty() {
        return None;
    }
    let inv_inertia = inertia(p).inverse();
    let mut strongest: Option<Impact> = None;
    let mut impulse = 0.0;
    let mut motion = free;
    let mut left = dt;
    let mut known = Known::default();
    for _ in 0..MAX_STOPS {
        let found = leave_walls(s, p, world, &mut known);
        let stance = Stance::new(s.position, s.attitude);
        let mut push = DVec3::ZERO;
        if !found.as_slice().is_empty() {
            motion = Motion {
                velocity: s.velocity,
                spin: s.attitude * s.omega_body(p),
            };
            let r = stance.rotation;
            let world_inertia = r * inv_inertia * r.transpose();
            let inv_mass = 1.0 / p.body.mass_kg;
            let impact;
            let listener = touches.as_deref_mut().map(|touches| Listener {
                touches,
                attitude: s.attitude,
            });
            (impact, push) =
                contact::solve(&mut motion, &found, inv_mass, world_inertia, left, listener);
            impulse += impact.map_or(0.0, |i| i.impulse);
            s.velocity = motion.velocity;
            s.set_omega_body(p, s.attitude.inverse() * motion.spin);
            motion.spin = middle_spin(s, p, motion.spin, left);
            if let Some(i) = impact.filter(|i| strongest.is_none_or(|b| i.impulse > b.impulse)) {
                strongest = Some(Impact {
                    point: s.position + i.point,
                    ..i
                });
            }
        }
        let travel = Travel {
            shift: motion.velocity * left + push,
            turn: motion.spin * left,
        };
        if travel.shift == DVec3::ZERO && travel.turn == DVec3::ZERO {
            break;
        }
        let t = free_fraction(&stance, p, world, &travel, &known);
        s.position += travel.shift * t;
        s.attitude = (DQuat::from_scaled_axis(travel.turn * t) * s.attitude).normalize();
        left *= 1.0 - t;
        if left <= 0.0 {
            break;
        }
    }
    Some((strongest, impulse))
}

/// Rotation au milieu du trajet, à moment cinétique constant : sans elle, un drone qui
/// tournoie après un choc gagnerait de l'énergie.
fn middle_spin(s: &State, p: &DroneParams, spin: DVec3, dt: f64) -> DVec3 {
    if spin == DVec3::ZERO {
        return spin;
    }
    let mut middle = *s;
    middle.attitude = DQuat::from_scaled_axis(spin * (0.5 * dt)) * s.attitude;
    middle.attitude * middle.omega_body(p)
}

/// Contacts, après avoir sorti le drone du décor s'il y est né.
fn leave_walls(
    s: &mut State,
    p: &DroneParams,
    world: &Nearby,
    known: &mut Known,
) -> contact::Contacts {
    for _ in 0..MAX_EXITS {
        match contacts(&Stance::new(s.position, s.attitude), p, world, known) {
            Ok(found) => return found,
            Err(stuck) => s.position += stuck.way_out,
        }
    }
    *known = Known::default(); // la pose a changé depuis
    contact::Contacts::new()
}
