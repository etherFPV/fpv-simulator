//! Bras du châssis. Ils se déduisent de la place des moteurs : disposition et longueurs ne sont
//! écrites qu'une fois, dans la fiche de drone.
use crate::drive::param;
use crate::physics::at;
use crate::{CalcError, Piece, part_mass};
use drone_spec::{Assembly, CORNERS, Kind, Part, Quantity, Shape, Sheet};

/// Bras, du centre du châssis à l'axe du moteur, posé contre la base du moteur.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    /// Boîte : longueur, largeur, épaisseur.
    pub piece: Piece,
    /// Milieu de la partie qui dépasse du corps et du moteur.
    pub free_pos_m: [f64; 3],
    /// Aire de cette partie, vue le long de chaque axe du drone.
    pub free_m2: [f64; 3],
}

/// Dans l'ordre de `CORNERS` ; vide si la fiche du châssis ne décrit pas de bras.
pub fn arms(a: &Assembly) -> Vec<Arm> {
    let (body, frame) = at(a, "frame");
    let get = |name| param(frame, name).map(|q| q.v);
    let (Ok(width), Ok(thick), Ok(kg_m)) =
        (get("arm_width_m"), get("arm_thickness_m"), get("arm_kg_m"))
    else {
        return vec![];
    };
    let half = Piece::new(body, frame, 0.0).half_extent();
    let one = |corner| {
        let (placed, motor) = at(a, &format!("motor.{corner}"));
        let motor_half = Piece::new(placed, motor, 0.0).half_extent();
        let [x, y] = [0, 1].map(|k| placed.pos_m[k] - body.pos_m[k]);
        let length = x.hypot(y);
        let (ux, uy) = (x / length, y / length);
        let along = |d: f64| {
            let z = placed.pos_m[2] - motor_half[2] - thick / 2.0;
            [body.pos_m[0] + d * ux, body.pos_m[1] + d * uy, z]
        };
        // Où le bras sort du corps, vu de dessus.
        let out = (half[0] / ux.abs()).min(half[1] / uy.abs());
        let free = (length - motor_half[0] - out).max(0.0);
        Arm {
            piece: Piece {
                mass_kg: kg_m * length,
                shape: Shape::Box {
                    size_m: [length, width, thick],
                },
                pos_m: along(length / 2.0),
                rot_deg: [0.0, 0.0, uy.atan2(ux).to_degrees()],
            },
            free_pos_m: along(out + free / 2.0),
            free_m2: [
                free * uy.abs() * thick,
                free * ux.abs() * thick,
                free * width,
            ],
        }
    };
    CORNERS.into_iter().map(one).collect()
}

/// Masse d'une pièce posée : celle du châssis comprend ses bras.
pub fn mounted_mass(a: &Assembly, part: &Part) -> Result<Quantity, CalcError> {
    let own = part_mass(part)?;
    let arms = arms(a);
    if part.kind != Kind::Frame || arms.is_empty() {
        return Ok(own);
    }
    let arms = Quantity {
        v: arms.iter().map(|arm| arm.piece.mass_kg).sum(),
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

/// Forme d'un châssis : disposition, et longueur des bras du centre à l'axe du moteur.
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
