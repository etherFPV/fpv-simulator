//! Contrôles : une valeur douteuse est refusée en nommant son champ, jamais remplacée.
use crate::ParamsError;
use crate::file::{File, PropFile};

type Check = Result<(), ParamsError>;

/// Ordre imposé par Betaflight, avec le côté attendu (avant, gauche).
pub const ROTORS: [(&str, f64, f64); 4] = [
    ("rear_right", -1.0, -1.0),
    ("front_right", 1.0, -1.0),
    ("rear_left", -1.0, 1.0),
    ("front_left", 1.0, 1.0),
];

fn bad(field: impl Into<String>, reason: impl Into<String>) -> ParamsError {
    ParamsError::Field {
        field: field.into(),
        reason: reason.into(),
    }
}

/// `min` est exclu, `max` est inclus.
fn above(field: &str, v: f64, min: f64, max: f64) -> Check {
    if v > min && v <= max {
        return Ok(());
    }
    Err(bad(field, format!("{v} hors de ]{min} ; {max}]")))
}

fn within(field: &str, v: f64, min: f64, max: f64) -> Check {
    if v >= min && v <= max {
        return Ok(());
    }
    Err(bad(field, format!("{v} hors de [{min} ; {max}]")))
}

fn position(field: &str, p: [f64; 3]) -> Check {
    p.iter().try_for_each(|v| within(field, *v, -1.0, 1.0))
}

fn text(field: &str, v: &str, expected: &str) -> Check {
    if v == expected {
        return Ok(());
    }
    Err(bad(field, format!("« {v} » au lieu de « {expected} »")))
}

fn increasing(field: &str, v: &[f64]) -> Check {
    if (2..=64).contains(&v.len())
        && v.iter().all(|x| x.is_finite())
        && v.windows(2).all(|w| w[0] < w[1])
    {
        return Ok(());
    }
    Err(bad(
        field,
        "2 à 64 valeurs strictement croissantes attendues",
    ))
}

fn inertia(m: [[f64; 3]; 3]) -> Check {
    const F: &str = "body.inertia_kg_m2";
    for v in m.iter().flatten() {
        within(F, *v, -1.0, 1.0)?;
    }
    if m[0][1] != m[1][0] || m[0][2] != m[2][0] || m[1][2] != m[2][1] {
        return Err(bad(F, "tenseur non symétrique"));
    }
    let positive = |a: [[f64; 3]; 3]| {
        let d2 = a[0][0] * a[1][1] - a[0][1] * a[1][0];
        let d3 = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        a[0][0] > 0.0 && d2 > 0.0 && d3 > 0.0
    };
    if !positive(m) {
        return Err(bad(F, "tenseur non défini positif"));
    }
    // Un vrai solide vérifie trace/2·Id − I ≥ 0, quels que soient les axes choisis.
    let half = 0.5 * (m[0][0] + m[1][1] + m[2][2]) * (1.0 + 1e-9);
    let mut second = m.map(|row| row.map(|v| -v));
    for (i, row) in second.iter_mut().enumerate() {
        row[i] += half;
    }
    if !positive(second) {
        return Err(bad(
            F,
            "inégalité triangulaire non respectée, solide impossible",
        ));
    }
    Ok(())
}

fn prop(name: &str, p: &PropFile) -> Check {
    let f = |k: &str| format!("prop.{name}.{k}");
    above(&f("diameter_m"), p.diameter_m, 0.01, 1.5)?;
    above(&f("kf_n_s2"), p.kf_n_s2, 0.0, 1.0)?;
    above(&f("kq_n_m_s2"), p.kq_n_m_s2, 0.0, 1.0)?;
    within(&f("lambda_n_s2_m"), p.lambda_n_s2_m, 0.0, 1.0)?;
    within(&f("kh_n_s2_m2"), p.kh_n_s2_m2, 0.0, 1.0)?;
    within(&f("km_n_s2"), p.km_n_s2, 0.0, 1.0)?;
    within(&f("v_perp_max_m_s"), p.v_perp_max_m_s, 0.0, 100.0)?;
    increasing(&f("j"), &p.j)?;
    for (k, v) in [("ct", &p.ct), ("cq", &p.cq)] {
        if v.len() != p.j.len() {
            return Err(bad(f(k), "longueur différente de celle de j"));
        }
        v.iter().try_for_each(|x| within(&f(k), *x, -10.0, 10.0))?;
    }
    Ok(())
}

pub fn file(f: &File) -> Check {
    text("format", &f.format, "drone-physics")?;
    if f.schema != 1 {
        return Err(bad(
            "schema",
            format!("version {} inconnue de ce jeu", f.schema),
        ));
    }
    text("frame", &f.frame, "FLU")?;
    text("origin", &f.origin, "cg")?;
    above("rho_ref_kg_m3", f.rho_ref_kg_m3, 0.0, 100.0)?;

    let b = &f.body;
    above("body.mass_kg", b.mass_kg, 0.005, 50.0)?;
    inertia(b.inertia_kg_m2)?;
    position("body.frame_origin_m", b.frame_origin_m)?;
    position("body.imu_pos_m", b.imu_pos_m)?;
    position("body.cop_m", b.cop_m)?;
    b.cda_m2
        .iter()
        .try_for_each(|v| within("body.cda_m2", *v, 0.0, 10.0))?;
    within("body.c2_n_m_s2", b.c2_n_m_s2, 0.0, 1.0)?;

    let a = &f.battery;
    within("battery.cells", a.cells.into(), 1.0, 14.0)?;
    above("battery.capacity_c", a.capacity_c, 0.0, 1e6)?;
    above("battery.usable_fraction", a.usable_fraction, 0.0, 1.0)?;
    increasing("battery.soc", &a.soc)?;
    if a.soc[0] != 0.0 || a.soc[a.soc.len() - 1] != 1.0 {
        return Err(bad("battery.soc", "doit aller de 0 à 1"));
    }
    increasing("battery.ocv_cell_v", &a.ocv_cell_v)?;
    if a.ocv_cell_v.len() != a.soc.len() {
        return Err(bad(
            "battery.ocv_cell_v",
            "longueur différente de celle de soc",
        ));
    }
    a.ocv_cell_v
        .iter()
        .try_for_each(|v| within("battery.ocv_cell_v", *v, 2.0, 4.5))?;
    above("battery.r0_ohm", a.r0_ohm, 0.0, 10.0)?;
    within("battery.r1_ohm", a.r1_ohm, 0.0, 10.0)?;
    above("battery.tau1_s", a.tau1_s, 0.0, 1000.0)?;
    within("battery.electronics_w", a.electronics_w, 0.0, 1000.0)?;
    within("battery.esc_delay_s", a.esc_delay_s, 0.0, 0.002)?;

    for (name, m) in &f.motor {
        let f = |k: &str| format!("motor.{name}.{k}");
        above(&f("kv_rad_s_v"), m.kv_rad_s_v, 0.0, 1e4)?;
        above(&f("r_eff_ohm"), m.r_eff_ohm, 0.0, 100.0)?;
        within(&f("i0_a"), m.i0_a, 0.0, 100.0)?;
        above(&f("i_drive_max_a"), m.i_drive_max_a, 0.0, 1000.0)?;
        within(&f("i_brake_max_a"), m.i_brake_max_a, 0.0, 1000.0)?;
    }
    f.prop.iter().try_for_each(|(name, p)| prop(name, p))?;

    if f.rotor.len() != ROTORS.len() {
        return Err(bad(
            "rotor",
            format!("{} rotors au lieu de 4", f.rotor.len()),
        ));
    }
    for (r, (name, front, left)) in f.rotor.iter().zip(ROTORS) {
        let k = |k: &str| format!("rotor.{name}.{k}");
        text("rotor.name", &r.name, name)?;
        position(&k("pos_m"), r.pos_m)?;
        if r.pos_m[0] * front <= 0.0 || r.pos_m[1] * left <= 0.0 {
            return Err(bad(k("pos_m"), "position contraire au nom du rotor"));
        }
        if r.spin.abs() != 1 {
            return Err(bad(
                k("spin"),
                "+1 (antihoraire vu de dessus) ou -1 attendu",
            ));
        }
        if !f.motor.contains_key(&r.motor) {
            return Err(bad(
                k("motor"),
                format!("moteur « {} » non décrit", r.motor),
            ));
        }
        if !f.prop.contains_key(&r.prop) {
            return Err(bad(k("prop"), format!("hélice « {} » non décrite", r.prop)));
        }
        above(&k("j_rotor_kg_m2"), r.j_rotor_kg_m2, 0.0, 0.1)?;
    }
    if f.boxes.is_empty() || f.boxes.len() > 32 {
        return Err(bad("box", "1 à 32 boîtes attendues"));
    }
    for b in &f.boxes {
        position("box.pos_m", b.pos_m)?;
        b.half_m
            .iter()
            .try_for_each(|v| above("box.half_m", *v, 0.0, 1.0))?;
    }
    position("camera.pos_m", f.camera.pos_m)?;
    within("camera.tilt_rad", f.camera.tilt_rad, -1.6, 1.6)?;
    above("camera.fov_h_rad", f.camera.fov_h_rad, 0.1, 3.1)?;
    for (k, p) in &f.provenance {
        within(&format!("provenance.{k}.sigma"), p.sigma, 0.0, 100.0)?;
    }
    Ok(())
}
