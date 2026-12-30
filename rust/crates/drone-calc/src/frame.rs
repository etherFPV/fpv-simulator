//! Bras du châssis. Ils se déduisent de la place des moteurs : disposition et longueurs ne sont
//! écrites qu'une fois, dans la fiche de drone.
use crate::drive::param;
use crate::physics::at;
use crate::{CalcError, Piece, part_mass};
use drone_spec::{Assembly, CORNERS, Kind, Part, Quantity, Shape, Sheet};
use std::f64::consts::PI;

/// Bras : une barre, de l'attache sur le corps à l'axe du moteur, et au bout une platine ronde de
/// même épaisseur. Leur dessus touche la base du moteur.
///
/// Matière commune : elle appartient à la platine, entière. La barre s'arrête donc avant l'axe, là
/// où son aire vaut celle qui dépasse de la platine. Surface et masse sont exactes ; seul le
/// contour de la coupe, un arc, devient un trait droit.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub bar: Piece,
    pub plate: Piece,
    /// Barre puis platine : milieu de ce qui prend l'air, et aire vue le long de chaque axe du
    /// drone. Ni ce que cache le corps, ni ce que le moteur couvre vu de dessus.
    pub free: [([f64; 3], [f64; 3]); 2],
}

/// Aire commune à une barre qui finit au centre d'un disque, et à ce disque.
fn shared(width: f64, radius: f64) -> f64 {
    let h = (width / 2.0).min(radius);
    h * (radius * radius - h * h).sqrt() + radius * radius * (h / radius).asin()
}

/// Dans l'ordre de `CORNERS` ; vide si la fiche du châssis ne décrit pas de bras.
pub fn arms(a: &Assembly) -> Result<Vec<Arm>, CalcError> {
    let (body, frame) = at(a, "frame");
    if !frame.params.contains_key("arm_kg_m") {
        return Ok(vec![]);
    }
    let get = |name| param(frame, name).map(|q| q.v);
    let (width, thick) = (get("arm_width_m")?, get("arm_thickness_m")?);
    let kg_m2 = get("arm_kg_m")? / width;
    let root = [get("arm_root_x_m")?, get("arm_root_y_m")?];
    let radius = get("arm_plate_radius_m")?;
    let half = Piece::new(body, frame, 0.0).half_extent();
    let cut = shared(width, radius) / width;

    let one = |corner: &str| {
        let slot = format!("motor.{corner}");
        let (placed, motor) = at(a, &slot);
        let motor_half = Piece::new(placed, motor, 0.0).half_extent();
        let end = [0, 1].map(|k| placed.pos_m[k] - body.pos_m[k]);
        let sides = [corner.starts_with("front"), corner.ends_with("left")];
        let foot = [0, 1].map(|k| if sides[k] { root[k] } else { -root[k] });
        let gap = [end[0] - foot[0], end[1] - foot[1]];
        let length = gap[0].hypot(gap[1]);
        let (near, attach) = (end[0].hypot(end[1]), foot[0].hypot(foot[1]));
        if near <= attach || length <= radius {
            return Err(CalcError {
                code: "ARM",
                what: slot,
                reason: format!(
                    "à {:.1} mm du centre, trop près de l'attache de son bras, à {:.1} mm",
                    near * 1e3,
                    attach * 1e3
                ),
                suggest: None,
            });
        }
        let u = gap.map(|g| g / length);
        let along = |d: f64| {
            let z = placed.pos_m[2] - motor_half[2] - thick / 2.0;
            let [x, y] = [0, 1].map(|k| body.pos_m[k] + foot[k] + d * u[k]);
            [x, y, z]
        };
        // Longueur hors du corps, vue de dessus.
        let edge = |k: usize| (half[k] - foot[k] * u[k].signum()) / u[k].abs();
        let out = edge(0).min(edge(1)).min(length);
        let open = length - out;
        // Rond du moteur ou de la platine, le plus grand : la barre n'y prend plus l'air de dessus.
        let round = radius.max(motor_half[0]);
        let side = |k: usize| thick * (open * u[k].abs() - radius).max(0.0);
        let top = (open * width - shared(width, round)).max(0.0);
        let rim = thick * 2.0 * radius;
        Ok(Arm {
            bar: Piece {
                mass_kg: kg_m2 * width * (length - cut),
                shape: Shape::Box {
                    size_m: [length - cut, width, thick],
                },
                pos_m: along((length - cut) / 2.0),
                rot_deg: [0.0, 0.0, u[1].atan2(u[0]).to_degrees()],
            },
            plate: Piece {
                mass_kg: kg_m2 * PI * radius * radius,
                shape: Shape::Cylinder {
                    radius_m: radius,
                    height_m: thick,
                },
                pos_m: along(length),
                rot_deg: [0.0; 3],
            },
            free: [
                (
                    along((out + (length - round).max(out)) / 2.0),
                    [side(1), side(0), top],
                ),
                (
                    along(length),
                    [rim, rim, PI * (round * round - motor_half[0].powi(2))],
                ),
            ],
        })
    };
    CORNERS.into_iter().map(one).collect()
}

/// Masse d'une pièce posée : celle du châssis comprend ses bras.
pub fn mounted_mass(a: &Assembly, part: &Part) -> Result<Quantity, CalcError> {
    let own = part_mass(part)?;
    if part.kind != Kind::Frame {
        return Ok(own);
    }
    let arms = arms(a)?;
    if arms.is_empty() {
        return Ok(own);
    }
    let arms = Quantity {
        v: (arms.iter().map(|arm| arm.bar.mass_kg + arm.plate.mass_kg)).sum(),
        ..param(part, "arm_kg_m")?
    };
    Ok(Quantity::sum([own, arms]))
}

/// Disposition des moteurs. Betaflight garde `QUADX` pour les trois.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    X,
    StretchedX,
    DeadCat,
}

/// Forme d'un châssis : disposition, et distance du centre à l'axe du moteur, à l'avant et à l'arrière.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub layout: Layout,
    pub front_m: f64,
    pub rear_m: f64,
}

impl Form {
    /// Point de départ, pour des hélices de 5 pouces. Diagonales publiées : 240 mm en X étiré,
    /// 228 mm en DeadCat ; sources dans le plan « Atelier en 3D ».
    pub fn start(layout: Layout) -> Self {
        let length = match layout {
            Layout::X => 0.1103,
            Layout::StretchedX => 0.120,
            Layout::DeadCat => 0.115,
        };
        Self {
            layout,
            front_m: length,
            rear_m: length,
        }
    }

    /// Pose moteurs et hélices au bout des bras, au dixième de millimètre. Leur hauteur reste.
    pub fn place(&self, sheet: &mut Sheet) {
        // Angle avec l'axe du drone, à l'avant et à l'arrière.
        let [front, rear] = match self.layout {
            Layout::X => [45.0_f64, 45.0],
            // 66° entre les deux bras avant. [Publié]
            Layout::StretchedX => [33.0, 33.0],
            // Bras avant écartés, hors de la vue de la caméra. [Supposé]
            Layout::DeadCat => [60.0, 45.0],
        };
        let frame = sheet.placed.iter().find(|p| p.slot == "frame");
        let center = frame.map_or([0.0; 3], |p| p.pos_m);
        for p in &mut sheet.placed {
            let Some((Kind::Motor | Kind::Prop, corner)) =
                (p.slot.split_once('.')).map(|(_, corner)| (p.part.kind(), corner))
            else {
                continue;
            };
            let (length, angle, x) = if corner.starts_with("front") {
                (self.front_m, front, 1.0)
            } else {
                (self.rear_m, rear, -1.0)
            };
            let y = if corner.ends_with("left") { 1.0 } else { -1.0 };
            let (sin, cos) = angle.to_radians().sin_cos();
            let round = |v: f64| (v * 1e4).round() / 1e4;
            p.pos_m[0] = center[0] + round(x * length * cos);
            p.pos_m[1] = center[1] + round(y * length * sin);
        }
    }
}
