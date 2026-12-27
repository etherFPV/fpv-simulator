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
