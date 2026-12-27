//! Contacts par impulsions successives.
use drone_params::DroneParams;
use glam::{DMat3, DVec3, dvec3};
use std::f64::consts::TAU;

pub(crate) const RESTITUTION: f64 = 0.3;
pub(crate) const FRICTION: f64 = 0.5;
/// En dessous, un choc ne rebondit pas : le drone se pose au lieu de trembler.
const MIN_BOUNCE_SPEED: f64 = 0.1;
const ITERATIONS: usize = 8;
/// Pénétration tolérée, puis part corrigée à chaque sous-pas.
const SLOP: f64 = 1e-4;
const CORRECTION: f64 = 0.2;
/// Au repos sous ces vitesses : ce qui reste n'est que l'erreur du calcul des appuis.
/// Trop bas pour retenir un décollage ou une inclinaison voulue.
const REST_SPEED: f64 = 2e-5;
const REST_SPIN: f64 = 3e-4;
const RIM_POINTS: usize = 8;

/// Choc le plus fort d'un sous-pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub point: DVec3,
    pub normal: DVec3,
    /// Vitesse d'approche.
    pub speed: f64,
    /// Impulsion normale, N·s.
    pub impulse: f64,
}

/// Points du corps qui peuvent toucher un plan : coins des boîtes, bord des hélices.
pub fn contact_points(p: &DroneParams) -> impl Iterator<Item = DVec3> + '_ {
    let corners = p.boxes.iter().flat_map(|b| {
        (0..8).map(move |k| {
            let sign = |bit: u32| if k >> bit & 1 == 0 { 1.0 } else { -1.0 };
            let half = DVec3::from_array(b.half_m) * dvec3(sign(0), sign(1), sign(2));
            DVec3::from_array(b.pos_m) + half
        })
    });
    let rims = p.rotors.iter().flat_map(|r| {
        (0..RIM_POINTS).map(move |k| {
            let (s, c) = (TAU * k as f64 / RIM_POINTS as f64).sin_cos();
            DVec3::from_array(r.pos_m) + 0.5 * r.prop.diameter_m * dvec3(c, s, 0.0)
        })
    });
    corners.chain(rims)
}

/// Point proche du décor, à résoudre.
#[derive(Clone, Copy)]
pub(crate) struct Contact {
    /// Du centre de gravité au point.
    pub arm: DVec3,
    pub normal: DVec3,
    /// Distance au décor, négative si enfoncé.
    pub gap: f64,
    pub restitution: f64,
    pub friction: f64,
}

/// Vitesses du corps, dans le monde.
pub(crate) struct Motion {
    pub velocity: DVec3,
    pub spin: DVec3,
}

/// Corrige les vitesses pour qu'aucun point n'entre dans le décor pendant `dt`.
/// Rend le choc le plus fort et le déplacement qui réduit l'enfoncement restant.
pub(crate) fn solve(
    m: &mut Motion,
    contacts: &[Contact],
    inv_mass: f64,
    inv_inertia: DMat3,
    dt: f64,
) -> (Option<Impact>, DVec3) {
    let at = |m: &Motion, c: &Contact| m.velocity + m.spin.cross(c.arm);
    let mass_along = |c: &Contact, d: DVec3| {
        let lever = c.arm.cross(d);
        1.0 / (inv_mass + lever.dot(inv_inertia * lever))
    };
    let apply = |m: &mut Motion, c: &Contact, j: DVec3| {
        m.velocity += j * inv_mass;
        m.spin += inv_inertia * c.arm.cross(j);
    };
    // Vitesse normale visée : rebond si le point touche pendant ce sous-pas, sinon ne pas
    // aller plus loin que le décor.
    let approach: Vec<f64> = contacts.iter().map(|c| -at(m, c).dot(c.normal)).collect();
    let target: Vec<f64> = contacts
        .iter()
        .zip(&approach)
        .map(|(c, v)| {
            let touches = *v * dt >= c.gap;
            if touches && *v > MIN_BOUNCE_SPEED {
                c.restitution * v
            } else {
                -c.gap.max(0.0) / dt
            }
        })
        .collect();
    let mut normal = vec![0.0f64; contacts.len()];
    let mut tangent = vec![DVec3::ZERO; contacts.len()];
    for _ in 0..ITERATIONS {
        for (i, c) in contacts.iter().enumerate() {
            let missing = target[i] - at(m, c).dot(c.normal);
            let total = (normal[i] + missing * mass_along(c, c.normal)).max(0.0);
            apply(m, c, c.normal * (total - normal[i]));
            normal[i] = total;

            let v = at(m, c);
            let slide = v - c.normal * v.dot(c.normal);
            let speed = slide.length();
            if speed > 1e-12 {
                let wanted = tangent[i] - slide * mass_along(c, slide / speed);
                let limited = wanted.clamp_length_max(c.friction * normal[i]);
                apply(m, c, limited - tangent[i]);
                tangent[i] = limited;
            }
        }
    }
    let pressed = normal.iter().sum::<f64>() * inv_mass > 1e-3 * dt;
    if pressed && m.velocity.length() < REST_SPEED && m.spin.length() < REST_SPIN {
        (m.velocity, m.spin) = (DVec3::ZERO, DVec3::ZERO);
    }
    let strongest = (0..contacts.len())
        .filter(|i| normal[*i] > 0.0)
        .max_by(|a, b| normal[*a].total_cmp(&normal[*b]));
    let impact = strongest.map(|i| Impact {
        point: contacts[i].arm,
        normal: contacts[i].normal,
        speed: approach[i],
        impulse: normal.iter().sum(),
    });
    let deepest = contacts.iter().min_by(|a, b| a.gap.total_cmp(&b.gap));
    let push = deepest.map_or(DVec3::ZERO, |c| {
        c.normal * (CORRECTION * (-c.gap - SLOP).max(0.0))
    });
    (impact, push)
}
