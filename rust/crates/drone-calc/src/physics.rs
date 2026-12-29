//! Fiche physique complète d'un montage : conception de l'atelier, section 6.
use crate::drive::{ADVANCE, RHO_REF, param};
use crate::{Arm, CalcError, Drive, arms, boxes, drive, mass};
use content_id::ContentId;
use drone_params::{
    Battery, BfRequired, Body, BoxShape, Camera, Chemistry, DroneParams, File, Identity, Motor,
    PropFile, Provenance, RotorFile,
};
use drone_spec::{Assembly, CORNERS, Kind, Part, PartId, Placed, Quantity, Shape, Src};
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// Traînée d'une boîte. [Supposé]
const CD: f64 = 1.0;
/// Amortissement `c2` du 5 pouces livré, et diagonale de son châssis générique.
const C2_REF: (f64, f64) = (1.0e-5, 0.176);
/// Part de la masse du moteur qui tourne, au rayon de la cloche. [Supposé]
const BELL_SHARE: f64 = 0.5;
/// Inertie d'une hélice, en part de m·R² : l'essentiel de sa masse est près du moyeu. [Supposé]
const PROP_SHARE: f64 = 0.2;
/// Résistances d'un élément de 1 Ah, tout de suite et après quelques secondes. [Supposé]
const CELL_OHM_AH: [f64; 2] = [0.007, 0.0035];
const RULE_SIGMA: f64 = 0.35;
/// Sens de rotation, dans l'ordre de `CORNERS`, sans inversion.
const SPINS: [i8; 4] = [-1, 1, 1, -1];

/// Champs identiques pour tous les drones composés.
const CONSTANTS: [&str; 7] = [
    "battery.esc_delay_s",
    "battery.soc",
    "battery.tau1_s",
    "battery.usable_fraction",
    "battery.ocv_cell_v",
    "rho_ref_kg_m3",
    "rotor.spin",
];
/// Les mêmes, par hélice.
const PROP_CONSTANTS: [[&str; 4]; 4] = [
    [
        "prop.a.j",
        "prop.a.ct",
        "prop.a.cq",
        "prop.a.v_perp_max_m_s",
    ],
    [
        "prop.b.j",
        "prop.b.ct",
        "prop.b.cq",
        "prop.b.v_perp_max_m_s",
    ],
    [
        "prop.c.j",
        "prop.c.ct",
        "prop.c.cq",
        "prop.c.v_perp_max_m_s",
    ],
    [
        "prop.d.j",
        "prop.d.ct",
        "prop.d.cq",
        "prop.d.v_perp_max_m_s",
    ],
];

#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    pub params: DroneParams,
    /// Champs qui ne dépendent pas du montage.
    pub constants: Vec<&'static str>,
    /// Dans l'ordre des rotors.
    pub drives: [Drive; 4],
}

/// Pièce posée à cet emplacement ; `Assembly` garantit les obligatoires.
pub(crate) fn at<'a>(a: &'a Assembly, slot: &str) -> (&'a Placed, &'a Part) {
    let mut placed = a.placed();
    placed
        .find(|(p, _)| p.slot == slot)
        .expect("emplacement contrôlé par Assembly")
}

/// Moment d'inertie de la cloche et de l'hélice.
fn rotor_inertia(motor: &Part, prop: &Part) -> Result<Quantity, CalcError> {
    let radius = match motor.shape {
        Shape::Cylinder { radius_m, .. } => radius_m,
        Shape::Box { size_m } => size_m[0].min(size_m[1]) / 2.0,
    };
    let (bell, blades) = (crate::part_mass(motor)?, crate::part_mass(prop)?);
    let diameter = param(prop, "diameter_m")?;
    Ok(Quantity {
        v: BELL_SHARE * bell.v * radius * radius
            + PROP_SHARE * blades.v * (diameter.v / 2.0).powi(2),
        src: Src::Suppose,
        sigma: RULE_SIGMA,
    })
}

/// Puissance de l'électronique. Une charge ou un ESC sans puissance écrite a la sienne propre.
fn electronics(a: &Assembly) -> Result<Quantity, CalcError> {
    let mut all = vec![];
    for (_, part) in a.placed() {
        match (part.kind, param(part, "power_w")) {
            (_, Ok(q)) => all.push(q),
            (Kind::Fc | Kind::Camera | Kind::Receiver, Err(e)) => return Err(e),
            _ => {}
        }
    }
    Ok(Quantity::sum(all))
}

fn smallest(a: Quantity, b: Quantity) -> Quantity {
    Quantity {
        src: Src::combine([a.src, b.src]),
        ..if a.v <= b.v { a } else { b }
    }
}

/// Provenance de chaque champ calculé.
#[derive(Default)]
struct Notes(BTreeMap<String, Provenance>);

impl Notes {
    fn add(&mut self, field: impl Into<String>, src: Src, sigma: f64) {
        let src = src.name().into();
        self.0.insert(field.into(), Provenance { src, sigma });
    }

    /// Garde la note, rend la valeur.
    fn keep(&mut self, field: impl Into<String>, q: Quantity) -> f64 {
        self.add(field, q.src, q.sigma);
        q.v
    }
}

/// Tous les champs de `physics.toml`, ramenés au centre de gravité. `parts` : catalogue, pour
/// les bancs des autres moteurs et hélices.
pub fn physics(
    a: &Assembly,
    parts: &[Part],
    id: &ContentId,
    rev: u32,
) -> Result<Physics, CalcError> {
    let mut notes = Notes::default();
    let m = mass(a)?;
    let from_cg = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|k| p[k] - m.cg_m[k]) };
    let placed = |slot: &str| from_cg(at(a, slot).0.pos_m);
    let all_boxes = boxes(a, m.cg_m);

    let body = body(a, &m, &all_boxes, &arms(a)?, placed("fc"), &mut notes);
    let battery = battery(a, &mut notes)?;

    // Un nom par couple moteur-hélice, dans l'ordre des rotors : renommer une pièce ne change rien.
    let mut pairs: Vec<(&PartId, &PartId, Drive)> = vec![];
    let (mut motors, mut props, mut rotors) = (BTreeMap::new(), BTreeMap::new(), vec![]);
    let mut drives = vec![];
    for (corner, spin) in CORNERS.into_iter().zip(SPINS) {
        let (_, motor) = at(a, &format!("motor.{corner}"));
        let (hub, prop) = at(a, &format!("prop.{corner}"));
        let known = pairs
            .iter()
            .position(|(m, p, _)| **m == motor.id && **p == prop.id);
        let n = match known {
            Some(n) => n,
            None => {
                let d = drive(motor, prop, parts)?;
                let name = ["a", "b", "c", "d"][pairs.len()];
                let limit = smallest(param(motor, "i_max_a")?, param(at(a, "esc").1, "i_max_a")?);
                motors.insert(name.to_owned(), motor_file(name, &d, limit, &mut notes));
                props.insert(name.to_owned(), prop_file(name, &d, prop, &mut notes)?);
                pairs.push((&motor.id, &prop.id, d));
                pairs.len() - 1
            }
        };
        let name = ["a", "b", "c", "d"][n].to_owned();
        drives.push(pairs[n].2);
        rotors.push(RotorFile {
            name: corner.into(),
            pos_m: from_cg(hub.pos_m),
            spin: if a.sheet().yaw_motors_reversed {
                -spin
            } else {
                spin
            },
            motor: name.clone(),
            prop: name,
            j_rotor_kg_m2: notes.keep("rotor.j_rotor_kg_m2", rotor_inertia(motor, prop)?),
        });
    }
    notes.add("rotor.pos_m", m.mass.src, m.mass.sigma);
    notes.add("box.pos_m", m.mass.src, m.mass.sigma);
    notes.add("box.half_m", Src::Suppose, 0.1);

    let (mount, camera) = at(a, "camera");
    notes.add("camera.pos_m", m.mass.src, m.mass.sigma);
    notes.add("camera.tilt_rad", Src::Suppose, 0.0);
    let camera = Camera {
        pos_m: from_cg(mount.pos_m),
        // Repère FLU : lever le nez est une rotation négative autour de y.
        tilt_rad: -mount.rot_deg[1].to_radians(),
        fov_h_rad: notes.keep("camera.fov_h_rad", param(camera, "fov_h_rad")?),
    };

    let mut constants = CONSTANTS.to_vec();
    constants.extend(PROP_CONSTANTS[..pairs.len()].iter().flatten());
    let file = File {
        format: "drone-physics".into(),
        schema: 1,
        frame: "FLU".into(),
        origin: "cg".into(),
        rho_ref_kg_m3: RHO_REF,
        identity: Identity {
            drone_id: id.to_string(),
            drone_rev: rev,
            generator: concat!("drone-calc ", env!("CARGO_PKG_VERSION")).into(),
            sheet_blake3: a.hash().iter().map(|b| format!("{b:02x}")).collect(),
            params_blake3: String::new(),
        },
        body,
        battery,
        motor: motors,
        prop: props,
        rotor: rotors,
        boxes: all_boxes,
        camera,
        bf_required: BfRequired {
            mixer: "QUADX".into(),
            yaw_motors_reversed: a.sheet().yaw_motors_reversed,
        },
        damage: None,
        provenance: notes.0,
    };
    let params = DroneParams::build(file).map_err(|e| CalcError {
        code: "PARAMS",
        what: "montage".into(),
        reason: e.to_string(),
        suggest: None,
    })?;
    Ok(Physics {
        params,
        constants,
        drives: std::array::from_fn(|i| drives[i]),
    })
}

fn body(
    a: &Assembly,
    m: &crate::MassProps,
    boxes: &[BoxShape],
    arms: &[Arm],
    imu_pos_m: [f64; 3],
    notes: &mut Notes,
) -> Body {
    // Place, et aire vue le long de chaque axe.
    type Seen = ([f64; 3], [f64; 3]);
    let boxes = boxes.iter().map(|b| -> Seen {
        let [x, y, z] = b.half_m;
        (b.pos_m, [4.0 * y * z, 4.0 * x * z, 4.0 * x * y])
    });
    let free = arms.iter().flat_map(|arm| arm.free);
    let arms =
        free.map(|(pos, areas)| -> Seen { (std::array::from_fn(|k| pos[k] - m.cg_m[k]), areas) });
    let seen: Vec<Seen> = boxes.chain(arms).collect();
    let sum = |f: &dyn Fn(&Seen) -> f64| seen.iter().map(f).sum::<f64>();
    let total = sum(&|(_, areas)| areas.iter().sum());
    let size = match at(a, "frame").1.shape {
        Shape::Box { size_m } => size_m[0].hypot(size_m[1]),
        Shape::Cylinder { radius_m, .. } => 2.0 * radius_m,
    };
    for field in ["body.frame_origin_m", "body.imu_pos_m"] {
        notes.add(field, m.mass.src, m.mass.sigma);
    }
    notes.add("body.inertia_kg_m2", m.inertia_src, m.inertia_sigma);
    for field in ["body.cda_m2", "body.c2_n_m_s2", "body.cop_m"] {
        notes.add(field, Src::Suppose, 0.5);
    }
    Body {
        mass_kg: notes.keep("body.mass_kg", m.mass),
        inertia_kg_m2: m.inertia_kg_m2,
        frame_origin_m: m.cg_m.map(|v| -v),
        imu_pos_m,
        cop_m: std::array::from_fn(|k| {
            sum(&|(pos, areas)| pos[k] * areas.iter().sum::<f64>()) / total
        }),
        cda_m2: std::array::from_fn(|k| CD * sum(&|(_, areas)| areas[k])),
        c2_n_m_s2: C2_REF.0 * (size / C2_REF.1).powi(5),
    }
}

fn battery(a: &Assembly, notes: &mut Notes) -> Result<Battery, CalcError> {
    let (_, part) = at(a, "battery");
    let cells = param(part, "cells")?;
    let capacity = param(part, "capacity_ah")?;
    // Tables des drones livrés. [Supposé]
    let (chemistry, ocv) = if param(part, "charge_cell_v")?.v <= 4.25 {
        (Chemistry::Lipo, [3.00, 3.45, 3.55, 3.62, 3.78, 4.01, 4.20])
    } else {
        (Chemistry::Lihv, [3.00, 3.45, 3.55, 3.65, 3.85, 4.12, 4.35])
    };
    let mut resistance = |name: &str, cell: f64| {
        let rule = Quantity {
            v: cells.v * cell / capacity.v,
            src: Src::Suppose,
            sigma: RULE_SIGMA,
        };
        notes.keep(format!("battery.{name}"), param(part, name).unwrap_or(rule))
    };
    let r0_ohm = resistance("r0_ohm", CELL_OHM_AH[0]);
    let r1_ohm = resistance("r1_ohm", CELL_OHM_AH[1]);
    notes.keep("battery.cells", cells);
    Ok(Battery {
        cells: cells.v as u32,
        chemistry,
        capacity_c: 3600.0 * notes.keep("battery.capacity_c", capacity),
        usable_fraction: 0.8,
        soc: vec![0.0, 0.05, 0.10, 0.20, 0.50, 0.80, 1.0],
        ocv_cell_v: ocv.into(),
        r0_ohm,
        r1_ohm,
        tau1_s: 2.5,
        electronics_w: notes.keep("battery.electronics_w", electronics(a)?),
        esc_delay_s: 0.00025,
    })
}

fn motor_file(name: &str, d: &Drive, limit: Quantity, notes: &mut Notes) -> Motor {
    let mut keep = |field: &str, q| notes.keep(format!("motor.{name}.{field}"), q);
    let brake = Quantity {
        v: 0.45 * limit.v,
        src: Src::Suppose,
        ..limit
    };
    Motor {
        kv_rad_s_v: keep("kv_rad_s_v", d.kv) * PI / 30.0,
        r_eff_ohm: keep("r_eff_ohm", d.r_eff_ohm),
        i0_a: keep("i0_a", d.i0_a),
        i_drive_max_a: keep("i_drive_max_a", limit),
        i_brake_max_a: keep("i_brake_max_a", brake),
    }
}

fn prop_file(name: &str, d: &Drive, part: &Part, notes: &mut Notes) -> Result<PropFile, CalcError> {
    let mut keep = |field: &str, q| notes.keep(format!("prop.{name}.{field}"), q);
    let diameter = param(part, "diameter_m")?;
    // Rapports ajustés sur les vols d'un seul drone. À caler ailleurs.
    let ratio = |v: f64| Quantity {
        v: v * d.kf.v,
        src: Src::combine([d.kf.src, Src::ACaler]),
        sigma: 0.5,
    };
    Ok(PropFile {
        diameter_m: keep("diameter_m", diameter),
        kf_n_s2: keep("kf_n_s2", d.kf),
        kq_n_m_s2: keep("kq_n_m_s2", d.kq),
        lambda_n_s2_m: keep("lambda_n_s2_m", ratio(5.0 / diameter.v)),
        kh_n_s2_m2: keep("kh_n_s2_m2", ratio(58.0 / diameter.v.powi(2))),
        km_n_s2: keep("km_n_s2", ratio(4.6)),
        v_perp_max_m_s: 25.0,
        j: ADVANCE[0].into(),
        ct: ADVANCE[1].into(),
        cq: ADVANCE[2].into(),
    })
}
