//! Forme écrite de `physics.toml`, annexe A du document de conception.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub format: String,
    pub schema: u32,
    pub frame: String,
    pub origin: String,
    pub rho_ref_kg_m3: f64,
    pub identity: Identity,
    pub body: Body,
    pub battery: Battery,
    pub motor: BTreeMap<String, Motor>,
    pub prop: BTreeMap<String, PropFile>,
    pub rotor: Vec<RotorFile>,
    #[serde(rename = "box")]
    pub boxes: Vec<BoxShape>,
    pub camera: Camera,
    pub bf_required: BfRequired,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<DamageParams>,
    pub provenance: BTreeMap<String, Provenance>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub drone_id: String,
    pub drone_rev: u32,
    pub generator: String,
    pub sheet_blake3: String,
    pub params_blake3: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub mass_kg: f64,
    pub inertia_kg_m2: [[f64; 3]; 3],
    pub frame_origin_m: [f64; 3],
    pub imu_pos_m: [f64; 3],
    pub cop_m: [f64; 3],
    pub cda_m2: [f64; 3],
    pub c2_n_m_s2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chemistry {
    Lipo,
    Lihv,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Battery {
    pub cells: u32,
    pub chemistry: Chemistry,
    pub capacity_c: f64,
    pub usable_fraction: f64,
    pub soc: Vec<f64>,
    pub ocv_cell_v: Vec<f64>,
    pub r0_ohm: f64,
    pub r1_ohm: f64,
    pub tau1_s: f64,
    pub electronics_w: f64,
    pub esc_delay_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motor {
    pub kv_rad_s_v: f64,
    pub r_eff_ohm: f64,
    pub i0_a: f64,
    pub i_drive_max_a: f64,
    pub i_brake_max_a: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropFile {
    pub diameter_m: f64,
    pub kf_n_s2: f64,
    pub kq_n_m_s2: f64,
    pub lambda_n_s2_m: f64,
    pub kh_n_s2_m2: f64,
    pub km_n_s2: f64,
    pub v_perp_max_m_s: f64,
    pub j: Vec<f64>,
    pub ct: Vec<f64>,
    pub cq: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotorFile {
    pub name: String,
    pub pos_m: [f64; 3],
    pub spin: i8,
    pub motor: String,
    pub prop: String,
    pub j_rotor_kg_m2: f64,
}

/// Boîte de collision, alignée sur les axes du corps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoxShape {
    pub pos_m: [f64; 3],
    pub half_m: [f64; 3],
}

/// Solidité des pièces. Une paire donne le début du dégât, puis la rupture en un seul choc.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DamageParams {
    pub blade_count: u32,
    pub blade_mass_kg: f64,
    pub hub_radius_m: f64,
    /// Contact restant quand l'hélice est perdue.
    pub motor_radius_m: f64,
    pub blade_j: [f64; 2],
    pub motor_j: [f64; 2],
    pub arm_j: [f64; 2],
    pub frame_j: [f64; 2],
    /// Variation de vitesse qui fait lâcher la sangle de la batterie.
    pub strap_mps: [f64; 2],
    /// Part de l'énergie d'approche comptée pour la pale : elle plie, et l'hélice tourne.
    pub blade_share: f64,
    /// Part de l'énergie du châssis transmise à la caméra et à la batterie.
    pub frame_share: f64,
    /// Au-delà de cette durée sans contact, un nouveau choc commence.
    pub shock_gap_s: f64,
    #[serde(rename = "zone")]
    pub zones: Vec<Zone>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    Camera,
    Battery,
    VideoAntenna,
    RadioAntenna,
}

/// Partie fragile d'une boîte, sans effet sur les contacts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub kind: ZoneKind,
    pub pos_m: [f64; 3],
    pub half_m: [f64; 3],
    pub mass_kg: f64,
    pub energy_j: [f64; 2],
}

impl Zone {
    /// Écart entre la zone et la face d'une boîte, normale à l'axe `axis`, du côté `side`.
    const FLUSH_M: f64 = 0.01;
    /// Débord admis autour de la zone, le long de la face.
    const AROUND_M: f64 = 0.02;

    /// Un choc sur cette face, réduit à un point moyen, est-il pour cette zone ? Sur une
    /// surface plane, les contacts ne sont que les coins de la boîte.
    pub fn takes(&self, of: &BoxShape, axis: usize, side: f64, point: [f64; 3]) -> bool {
        let face = of.pos_m[axis] + side * of.half_m[axis];
        let own = self.pos_m[axis] + side * self.half_m[axis];
        (face - own).abs() <= Self::FLUSH_M
            && (0..3)
                .filter(|k| *k != axis)
                .all(|k| (point[k] - self.pos_m[k]).abs() <= self.half_m[k] + Self::AROUND_M)
    }
}

impl Zone {
    /// Tenseur d'inertie du drone sans cette zone, autour du centre de gravité de ce qui reste.
    /// `inertia` : celui du drone entier, de masse `mass_kg`.
    pub fn removed_from(&self, mass_kg: f64, inertia: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
        let (m, rest) = (self.mass_kg, mass_kg - self.mass_kg);
        let square = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>();
        let mut left = inertia;
        for (i, row) in left.iter_mut().enumerate() {
            for (k, v) in row.iter_mut().enumerate() {
                let same = f64::from(u8::from(i == k));
                let own = same * m / 3.0 * (square(self.half_m) - self.half_m[i] * self.half_m[i]);
                let away = same * square(self.pos_m) - self.pos_m[i] * self.pos_m[k];
                *v -= own + m * (1.0 + m / rest) * away;
            }
        }
        left
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub pos_m: [f64; 3],
    pub tilt_rad: f64,
    pub fov_h_rad: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BfRequired {
    pub mixer: String,
    pub yaw_motors_reversed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub src: String,
    pub sigma: f64,
}
