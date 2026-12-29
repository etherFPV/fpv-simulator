//! Forme des pièces d'un drone, calculée depuis les mêmes fiches que le vol.
//!
//! Repère FLU du drone, mètres, triangles dans le sens direct vus du dehors. Chaque pièce remplit
//! exactement la boîte ou le cylindre de sa fiche ; les détails à l'intérieur ne sont que du
//! dessin. Non dessiné : l'anneau des châssis carénés. Ni E/S, ni horloge, ni thread.
mod parts;
mod solid;

use drone_spec::{Assembly, Kind, Part, Placed, Shape};
use parts::{Arm, Held, Prop};
use solid::{Mesh, P2, P3};

pub use solid::Role;

/// Rotation d'une hélice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spin {
    /// Point de l'axe, au milieu de l'hélice.
    pub center_m: [f32; 3],
    /// Unitaire, du moteur vers l'hélice.
    pub axis: [f32; 3],
    /// Sens direct autour de `axis` : antihoraire vu de dessus.
    pub direct: bool,
}

/// Volumes fermés d'un même emplacement, qui bougent ensemble.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Emplacement de la fiche, ou `arm.<coin>` pour un bras. Un châssis donne plusieurs morceaux.
    pub slot: String,
    /// Dessiné, mais absent des fiches : ni masse, ni traînée dans le calcul.
    pub uncounted: bool,
    /// Seulement pour une hélice.
    pub spin: Option<Spin>,
    /// Déplacement en vue éclatée.
    pub apart_m: [f32; 3],
    pub points_m: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Une matière par triangle ; la couleur vient du thème.
    pub roles: Vec<Role>,
}

/// Côtés de la boîte qui contient la pièce, sans sa rotation.
fn size_of(part: &Part) -> P3 {
    match part.shape {
        Shape::Box { size_m } => size_m,
        Shape::Cylinder { radius_m, height_m } => [2.0 * radius_m, 2.0 * radius_m, height_m],
    }
}

fn param(part: &Part, name: &str) -> Option<f64> {
    part.params.get(name).map(|q| q.v)
}

/// Même convention que le calcul : autour de x, puis y, puis z, axes fixes.
fn place(mesh: Mesh, at: &Placed) -> Mesh {
    mesh.map(|p| turn(p, at)).shift(at.pos_m)
}

fn turn([x, y, z]: P3, at: &Placed) -> P3 {
    let [(sx, cx), (sy, cy), (sz, cz)] = at.rot_deg.map(|d| d.to_radians().sin_cos());
    let (y, z) = (cx * y - sx * z, sx * y + cx * z);
    let (x, z) = (cy * x + sy * z, cy * z - sy * x);
    [cz * x - sz * y, sz * x + cz * y, z]
}

/// Le premier moteur de Betaflight, arrière droit, tourne dans le sens horaire.
fn direct(a: &Assembly, prop: &str) -> bool {
    let direct = prop.ends_with("front_right") || prop.ends_with("rear_left");
    direct != a.sheet().yaw_motors_reversed
}

/// Milieu vu du corps, et demi-côtés de la boîte droite qui contient la pièce tournée.
fn seen_from(body: &Placed, (at, part): (&Placed, &Part)) -> (P3, P3) {
    let turned = place(solid::block(size_of(part), Role::Chip), at);
    let (low, high) = turned.bounds();
    let half = std::array::from_fn(|k| (high[k] - low[k]) / 2.0);
    (std::array::from_fn(|k| at.pos_m[k] - body.pos_m[k]), half)
}

/// `None` sans bras dans la fiche, ou si le moteur est trop près : le calcul refuse alors ce drone.
fn arm(body: &Placed, frame: &Part, corner: &str, (at, motor): (&Placed, &Part)) -> Option<Mesh> {
    let get = |name| param(frame, name);
    let (thick, plate) = (get("arm_thickness_m")?, get("arm_plate_radius_m")?);
    let side = |plus: bool, v: f64| if plus { v } else { -v };
    let root = [
        body.pos_m[0] + side(corner.starts_with("front"), get("arm_root_x_m")?),
        body.pos_m[1] + side(corner.ends_with("left"), get("arm_root_y_m")?),
    ];
    let far = |p: P2| (p[0] - body.pos_m[0]).hypot(p[1] - body.pos_m[1]);
    let end = [at.pos_m[0], at.pos_m[1]];
    let gap = [end[0] - root[0], end[1] - root[1]];
    let length = gap[0].hypot(gap[1]);
    // Mêmes refus que `drone_calc::arms`.
    if length <= plate || far(end) <= far(root) {
        return None;
    }
    let mesh = parts::arm(&Arm {
        length,
        width: get("arm_width_m")?,
        thick,
        plate,
        mount: get("mount_mm").map(|mm| mm * 1e-3),
    });
    let [c, s] = gap.map(|g| g / length);
    // Le dessus du bras touche la base du moteur.
    let (_, half) = seen_from(body, (at, motor));
    let z = at.pos_m[2] - half[2] - thick / 2.0;
    let turned = mesh.map(|[x, y, z]| [c * x - s * y, s * x + c * y, z]);
    Some(turned.shift([root[0], root[1], z]))
}

/// Pièces du drone à leur place. Une fiche étrange donne un dessin plus simple, jamais une panne.
pub fn pieces(a: &Assembly) -> Vec<Piece> {
    let find = |slot: &str| a.placed().find(|(p, _)| p.slot == slot);
    let must = |slot: &str| find(slot).expect("emplacement contrôlé par Assembly");
    let (body, frame) = must("frame");
    let mut out = vec![];
    let mut push = |slot: &str, mesh: Mesh, apart: P3, uncounted: bool| {
        out.push(Piece {
            slot: slot.to_owned(),
            uncounted,
            spin: None,
            apart_m: apart.map(|v| v as f32),
            points_m: (mesh.points.iter()).map(|p| p.map(|v| v as f32)).collect(),
            triangles: mesh.triangles.iter().map(|t| t.0).collect(),
            roles: mesh.triangles.iter().map(|t| t.1).collect(),
        });
    };
    for (at, part) in a.placed() {
        let (slot, size) = (at.slot.as_str(), size_of(part));
        let small = size[0].min(size[1]);
        let away = |z: f64| {
            let side = |k: usize| 0.050 * (at.pos_m[k] - body.pos_m[k]).signum();
            [side(0), side(1), z]
        };
        match part.kind {
            Kind::Frame => {
                let arms = || {
                    let get = |name| param(part, name);
                    let root = [get("arm_root_x_m")?, get("arm_root_y_m")?];
                    Some((root, get("arm_width_m")?))
                };
                let held = Held {
                    camera: seen_from(at, must("camera")),
                    fc: seen_from(at, must("fc")),
                    receiver: find("receiver").map(|r| seen_from(at, r)),
                    arms: arms(),
                };
                let made = parts::body(size, &held);
                push(slot, place(made.bottom, at), [0.0, 0.0, -0.075], false);
                push(slot, place(made.posts, at), [0.0, 0.0, -0.045], false);
                push(slot, place(made.top, at), [0.0, 0.0, 0.062], false);
            }
            Kind::Motor => {
                let corner = slot.trim_start_matches("motor.");
                if let Some(mesh) = arm(body, frame, corner, (at, part)) {
                    push(&format!("arm.{corner}"), mesh, away(-0.022), false);
                }
                push(
                    slot,
                    place(parts::motor(small / 2.0, size[2]), at),
                    away(0.012),
                    false,
                );
                // L'axe, entre le dessus du moteur et le dessous de l'hélice, dans l'axe du moteur.
                let (prop, prop_part) = must(&format!("prop.{corner}"));
                let gap: P3 = std::array::from_fn(|k| prop.pos_m[k] - at.pos_m[k]);
                let far = gap.iter().map(|g| g * g).sum::<f64>().sqrt();
                let (low, high) = (size[2] / 2.0, far - size_of(prop_part)[2] / 2.0);
                if high > low && gap[2] > 0.0 {
                    let shaft = parts::spacer(0.15 * small, low, high, Role::Metal);
                    push(slot, place(shaft, at), away(0.012), true);
                }
            }
            Kind::Prop => {
                let diameter = param(part, "diameter_m").unwrap_or(small);
                let mesh = parts::prop(&Prop {
                    diameter,
                    height: size[2],
                    // Le calcul refuse une hélice sans pas ; le dessin en garde un courant.
                    pitch: param(part, "pitch_m").unwrap_or(0.8 * diameter),
                    blades: param(part, "blades").map_or(3, |n| n as u32),
                    direct: direct(a, slot),
                });
                push(slot, place(mesh, at), away(0.050), false);
            }
            Kind::Battery => push(
                slot,
                place(parts::battery(size), at),
                [-0.030, 0.0, 0.100],
                false,
            ),
            Kind::Camera => push(
                slot,
                place(parts::camera(size), at),
                [0.085, 0.0, 0.0],
                false,
            ),
            Kind::Esc => push(slot, place(parts::board(size, true), at), [0.0; 3], false),
            Kind::Fc => push(
                slot,
                place(parts::board(size, false), at),
                [0.0, 0.0, 0.025],
                false,
            ),
            Kind::Receiver => push(
                slot,
                place(parts::receiver(size), at),
                [-0.035, 0.0, 0.012],
                false,
            ),
            Kind::Payload => {
                push(
                    slot,
                    place(parts::payload(size), at),
                    [0.060, 0.0, 0.110],
                    false,
                );
                // Le support, du dessus du corps à la charge.
                let (mid, half) = seen_from(body, (at, part));
                let (low, high) = (size_of(frame)[2] / 2.0, mid[2] - half[2]);
                if high > low {
                    let foot = [1.4 * half[0], 0.8 * half[1], high - low];
                    let z = body.pos_m[2] + (low + high) / 2.0;
                    let foot = solid::block(foot, Role::Chip);
                    push(
                        slot,
                        foot.shift([at.pos_m[0], at.pos_m[1], z]),
                        [0.045, 0.0, 0.080],
                        true,
                    );
                }
            }
        }
    }
    for piece in out.iter_mut().filter(|p| p.slot.starts_with("prop.")) {
        let (at, _) = must(&piece.slot);
        piece.spin = Some(Spin {
            center_m: at.pos_m.map(|v| v as f32),
            axis: turn([0.0, 0.0, 1.0], at).map(|v| v as f32),
            direct: direct(a, &piece.slot),
        });
    }
    out
}
