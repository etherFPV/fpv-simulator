//! Contrôles : une valeur douteuse est refusée en nommant son champ, jamais remplacée.
use crate::ParamsError;
use crate::file::{DamageParams, File, PropFile, ZoneKind};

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

fn inertia(field: &str, m: [[f64; 3]; 3]) -> Check {
    for v in m.iter().flatten() {
        within(field, *v, -1.0, 1.0)?;
    }
    if m[0][1] != m[1][0] || m[0][2] != m[2][0] || m[1][2] != m[2][1] {
        return Err(bad(field, "tenseur non symétrique"));
    }
    let positive = |a: [[f64; 3]; 3]| {
        let d2 = a[0][0] * a[1][1] - a[0][1] * a[1][0];
        let d3 = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        a[0][0] > 0.0 && d2 > 0.0 && d3 > 0.0
    };
    if !positive(m) {
        return Err(bad(field, "tenseur non défini positif"));
    }
    // Un vrai solide vérifie trace/2·Id − I ≥ 0, quels que soient les axes choisis.
    let half = 0.5 * (m[0][0] + m[1][1] + m[2][2]) * (1.0 + 1e-9);
    let mut second = m.map(|row| row.map(|v| -v));
    for (i, row) in second.iter_mut().enumerate() {
        row[i] += half;
    }
    if !positive(second) {
        return Err(bad(
            field,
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

/// Début du dégât, puis rupture.
fn limits(field: &str, [low, high]: [f64; 2]) -> Check {
    above(field, low, 0.0, 1e5)?;
    above(field, high, low, 1e5)
}

fn damage(f: &File, d: &DamageParams) -> Check {
    within("damage.blade_count", d.blade_count.into(), 2.0, 4.0)?;
    above("damage.blade_mass_kg", d.blade_mass_kg, 0.0, 1.0)?;
    let smallest = f.prop.values().map(|p| p.diameter_m / 2.0);
    let smallest = smallest.fold(f64::INFINITY, f64::min);
    above("damage.hub_radius_m", d.hub_radius_m, 0.0, smallest)?;
    above("damage.motor_radius_m", d.motor_radius_m, 0.0, smallest)?;
    for (name, pair) in [
        ("blade_j", d.blade_j),
        ("motor_j", d.motor_j),
        ("arm_j", d.arm_j),
        ("frame_j", d.frame_j),
        ("strap_mps", d.strap_mps),
    ] {
        limits(&format!("damage.{name}"), pair)?;
    }
    above("damage.blade_share", d.blade_share, 0.0, 1.0)?;
    within("damage.frame_share", d.frame_share, 0.0, 1.0)?;
    within("damage.shock_gap_s", d.shock_gap_s, 0.001, 1.0)?;

    let mut total = 0.0;
    for (i, z) in d.zones.iter().enumerate() {
        let k = |k: &str| format!("damage.zone[{i}].{k}");
        if d.zones[..i].iter().any(|other| other.kind == z.kind) {
            return Err(bad(k("kind"), "cette zone est déjà décrite"));
        }
        position(&k("pos_m"), z.pos_m)?;
        z.half_m
            .iter()
            .try_for_each(|v| above(&k("half_m"), *v, 0.0, 1.0))?;
        above(&k("mass_kg"), z.mass_kg, 0.0, f.body.mass_kg)?;
        limits(&k("energy_j"), z.energy_j)?;
        total += z.mass_kg;
        // Points moyens d'un choc à plat, sur une arête ou sur un coin.
        let reachable = f.boxes.iter().any(|b| {
            (0..3).any(|axis| {
                [-1.0, 1.0].into_iter().any(|side| {
                    (0..9).any(|n| {
                        let along = [f64::from(n % 3) - 1.0, f64::from(n / 3) - 1.0];
                        let mut point = b.pos_m;
                        point[axis] += side * b.half_m[axis];
                        for (k, step) in [(axis + 1) % 3, (axis + 2) % 3].into_iter().zip(along) {
                            point[k] += step * b.half_m[k];
                        }
                        z.takes(b, axis, side, point)
                    })
                })
            })
        });
        if !reachable {
            return Err(bad(
                k("pos_m"),
                "aucun choc à plat ne peut toucher cette zone",
            ));
        }
    }
    if total >= f.body.mass_kg {
        return Err(bad("damage.zone", "plus lourdes ensemble que le drone"));
    }
    let Some(z) = d.zones.iter().find(|z| z.kind == ZoneKind::Battery) else {
        return Ok(());
    };
    // Ce qui reste sans la batterie, autour de son propre centre de gravité.
    let (m, rest) = (z.mass_kg, f.body.mass_kg - z.mass_kg);
    let square = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>();
    let mut left = f.body.inertia_kg_m2;
    for (i, row) in left.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            let same = f64::from(u8::from(i == k));
            let own = same * m / 3.0 * (square(z.half_m) - z.half_m[i] * z.half_m[i]);
            let away = same * square(z.pos_m) - z.pos_m[i] * z.pos_m[k];
            *v -= own + m * (1.0 + m / rest) * away;
        }
    }
    inertia("damage.zone (drone sans sa batterie)", left)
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
    content_id::ContentId::new(&f.identity.drone_id)
        .map_err(|e| bad("identity.drone_id", e.to_string()))?;

    let b = &f.body;
    above("body.mass_kg", b.mass_kg, 0.005, 50.0)?;
    inertia("body.inertia_kg_m2", b.inertia_kg_m2)?;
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
    if let Some(d) = &f.damage {
        damage(f, d)?;
    }
    for (k, p) in &f.provenance {
        within(&format!("provenance.{k}.sigma"), p.sigma, 0.0, 100.0)?;
    }
    Ok(())
}
