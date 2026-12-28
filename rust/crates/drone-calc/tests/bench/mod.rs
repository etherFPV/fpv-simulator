//! Essais publiés des pales d'Ingenuity, et passage de leurs coefficients à ceux du jeu.
#![allow(dead_code)]
use drone_params::{Prop, Table};
use serde::Deserialize;
use std::f64::consts::PI;

pub const MARS_G: f64 = 3.73;
pub const MARS_RHO: f64 = 0.017;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bench {
    pub fixed_pitch: FixedPitch,
    pub coaxial: Option<Coaxial>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedPitch {
    pub collective_deg: Vec<f64>,
    pub run: Vec<Run>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub rho_kg_m3: f64,
    pub ct: Vec<f64>,
    pub cp: Vec<f64>,
}
/// Points `[pas en degrés, C_T/σ]`, dans l'ordre des pas.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coaxial {
    pub at_0_0100: Vec<[f64; 2]>,
    pub at_0_0300: Vec<[f64; 2]>,
}

pub fn bench() -> Bench {
    toml::from_str(include_str!("ingenuity.toml")).unwrap()
}

pub fn rad_s(rpm: f64) -> f64 {
    rpm * PI / 30.0
}

pub fn disc(radius: f64) -> f64 {
    PI * radius * radius
}

/// Hélice du jeu, sur place, dont kf et kq sont donnés dans un air de densité `rho`.
pub fn prop(ct: f64, cp: f64, rho: f64, radius: f64) -> Prop {
    let one = Table::new(&[0.0, 1.0], &[1.0, 1.0]).unwrap();
    let scale = rho * disc(radius) * radius * radius;
    Prop {
        diameter_m: 2.0 * radius,
        kf: ct * scale,
        kq: cp * scale * radius,
        lambda: 0.0,
        kh: 0.0,
        km: 0.0,
        v_perp_max: 0.0,
        ct: one.clone(),
        cq: one,
    }
}
