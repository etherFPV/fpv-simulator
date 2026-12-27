//! Partie du drone que vise un choc sur une boîte.
use drone_core::Touch;
use drone_params::{DroneParams, ZoneKind};
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Propeller(usize),
    Zone(ZoneKind),
    Frame,
}

/// `point` d'une touche est déjà la moyenne des coins qui touchent la même surface.
pub fn place(p: &DroneParams, t: &Touch) -> Place {
    let Some(hull) = p.boxes.get(t.part) else {
        return Place::Propeller(t.part - p.boxes.len());
    };
    let zones = p.damage.iter().flat_map(|d| &d.zones);
    let distance = |z: &drone_params::Zone| {
        let away = (t.point - DVec3::from_array(z.pos_m)).abs() - DVec3::from_array(z.half_m);
        away.max(DVec3::ZERO).length()
    };
    // La normale va du décor vers le drone : la face touchée est à l'opposé.
    let axis = t.normal.abs().max_position();
    let side = -t.normal[axis].signum();
    zones
        .filter(|z| distance(z) == 0.0 || z.takes(hull, axis, side, t.point.to_array()))
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .map_or(Place::Frame, |z| Place::Zone(z.kind))
}
