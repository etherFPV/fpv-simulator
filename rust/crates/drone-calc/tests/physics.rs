mod common;

use common::Build;
use drone_params::DroneParams;
use drone_spec::{PartId, Shape, Src};

/// Chaque nombre écrit, avec son chemin ; `motor.a.x` et `rotor.x`.
fn numbers(path: &str, v: &toml::Value, out: &mut Vec<String>) {
    match v {
        toml::Value::Integer(_) | toml::Value::Float(_) => out.push(path.into()),
        toml::Value::Array(a) => a.iter().for_each(|x| numbers(path, x, out)),
        toml::Value::Table(t) => {
            for (k, x) in t {
                let path = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                numbers(&path, x, out);
            }
        }
        _ => {}
    }
}

#[test]
fn every_field_has_a_source() {
    let p = Build::generic().physics();
    let text = p.params.to_toml();
    let mut table: toml::Table = toml::from_str(&text).unwrap();
    // Ni l'identité ni la provenance ne sont des grandeurs physiques.
    for k in ["schema", "identity", "provenance"] {
        table.remove(k).unwrap();
    }
    let mut fields = vec![];
    numbers("", &toml::Value::Table(table), &mut fields);
    fields.sort();
    fields.dedup();
    assert!(fields.len() > 35, "{fields:?}");
    for f in &fields {
        let constant = p.constants.iter().any(|c| c == f);
        let known = p.params.provenance.contains_key(f);
        assert!(
            constant != known,
            "{f} : constante {constant}, provenance {known}"
        );
    }
    // Rien d'inventé non plus : chaque entrée correspond à un champ.
    let entries = p.params.provenance.keys().map(String::as_str);
    for e in entries.chain(p.constants.iter().copied()) {
        assert!(fields.iter().any(|f| f == e), "{e} n'est pas un champ");
    }
    // Le noyau relit la fiche, empreinte comprise.
    assert_eq!(DroneParams::from_toml(&text).unwrap(), p.params);
    assert_eq!(p.params.identity.drone_id, "local/essai");
    assert_eq!(p.params.identity.sheet_blake3.len(), 64);
}

#[test]
fn generic_is_close_to_the_shipped_drone() {
    // Mêmes nombres que son banc inventé.
    let p = Build::generic().physics().params;
    let r = &p.rotors[0];
    for (v, expected) in [
        (r.prop.kf, 1.52e-6),
        (r.prop.kq, 1.76e-8),
        (r.motor.r_eff_ohm, 0.18),
        (r.motor.i0_a, 1.2),
        (r.prop.lambda, 5.0 * 1.52e-6 / 0.127),
        (r.prop.kh, 58.0 * 1.52e-6 / (0.127 * 0.127)),
        (r.prop.km, 4.6 * 1.52e-6),
        (r.motor.i_drive_max_a, 45.0),
        (r.motor.i_brake_max_a, 20.25),
        (p.battery.electronics_w, 9.5),
        (p.battery.capacity_c, 4680.0),
        (p.camera.tilt_rad, 25f64.to_radians()),
    ] {
        assert!(
            (v / expected - 1.0).abs() < 0.02,
            "{v} au lieu de {expected}"
        );
    }
    assert_eq!(p.rotors.each_ref().map(|r| r.spin), [-1.0, 1.0, 1.0, -1.0]);
    let mut b = Build::generic();
    b.sheet.yaw_motors_reversed = true;
    let p = b.physics().params;
    assert_eq!(p.rotors.each_ref().map(|r| r.spin), [1.0, -1.0, -1.0, 1.0]);
    assert!(p.bf_required.yaw_motors_reversed);
}

#[test]
fn sensitivity() {
    let base = Build::generic();
    let before = base.physics().params;

    let mut b = base.clone();
    let bigger = b.part("prop/generic").clone();
    b.parts.push(bigger);
    let big = b.parts.last_mut().unwrap();
    big.id = PartId::new("prop/big").unwrap();
    big.params.get_mut("diameter_m").unwrap().v = 0.137;
    big.params.get_mut("pitch_m").unwrap().v = 0.1176;
    for p in b
        .sheet
        .placed
        .iter_mut()
        .filter(|p| p.slot.starts_with("prop."))
    {
        p.part = PartId::new("prop/big").unwrap();
    }
    let after = b.physics().params;
    let (r, r0) = (&after.rotors[0], &before.rotors[0]);
    assert!(r.prop.kf > 1.3 * r0.prop.kf);
    assert!(r.j_kg_m2 > r0.j_kg_m2 && r.prop.lambda > r0.prop.lambda);

    let mut b = base.clone();
    b.set("battery/generic", "capacity_ah", 2.2);
    b.part("battery/generic").params.remove("mass_kg");
    let after = b.physics().params;
    assert!(after.body.mass_kg > before.body.mass_kg + 0.05);
    assert!(after.battery.r0_ohm < 0.7 * before.battery.r0_ohm);

    let mut b = base.clone();
    b.part("frame/generic-arms").shape = Shape::Box {
        size_m: [0.22, 0.06, 0.03],
    };
    let after = b.physics().params;
    assert!((0..3).all(|k| after.body.cda_m2[k] > before.body.cda_m2[k]));
    assert!(after.body.c2_n_m_s2 > 2.0 * before.body.c2_n_m_s2);
    assert!(after.body.inertia_kg_m2[2][2] > before.body.inertia_kg_m2[2][2]);
}

#[test]
fn battery_rule() {
    let mut b = Build::generic();
    let p = b.physics().params;
    assert!(
        (p.battery.r0_ohm - 0.0323).abs() < 5e-5,
        "{}",
        p.battery.r0_ohm
    );
    assert!(
        (p.battery.r1_ohm - 0.0162).abs() < 5e-5,
        "{}",
        p.battery.r1_ohm
    );
    let rule = &p.provenance["battery.r0_ohm"];
    assert_eq!((rule.src.as_str(), rule.sigma), ("suppose", 0.35));
    // Publiée, elle remplace la règle.
    b.set("battery/generic", "r0_ohm", 0.02);
    assert_eq!(b.physics().params.battery.r0_ohm, 0.02);
    // LiHV : tension à vide plus haute.
    b.set("battery/generic", "charge_cell_v", 4.35);
    assert_eq!(b.physics().params.ocv.at(1.0), 4.35);
}

#[test]
fn renaming_a_part_keeps_records() {
    let mut b = Build::generic();
    let before = b.physics().params.identity;
    for (id, new) in [("motor/generic", "motor/x"), ("prop/generic", "prop/y")] {
        let new = PartId::new(new).unwrap();
        for p in b.sheet.placed.iter_mut().filter(|p| p.part.as_str() == id) {
            p.part = new.clone();
        }
        b.part(id).id = new.clone();
        for bench in b.parts.iter_mut().flat_map(|p| &mut p.bench) {
            for name in [&mut bench.motor, &mut bench.prop] {
                if name.as_str() == id {
                    *name = new.clone();
                }
            }
        }
    }
    let after = b.physics().params.identity;
    assert_eq!(after.params_blake3, before.params_blake3);
    assert_ne!(after.sheet_blake3, before.sheet_blake3);
}

#[test]
fn frame_shift() {
    let mut b = Build::generic();
    let before = b.physics().params;
    for p in &mut b.sheet.placed {
        p.pos_m[0] += 0.03;
        p.pos_m[2] -= 0.03;
    }
    let after = b.physics().params;
    let moved = after.body.frame_origin_m;
    assert!((moved[0] - before.body.frame_origin_m[0] + 0.03).abs() < 1e-12);
    let flat = |p: &DroneParams| {
        let mut p = p.clone();
        p.body.frame_origin_m = [0.0; 3];
        let mut values = vec![];
        let table: toml::Table = toml::from_str(&p.to_toml()).unwrap();
        collect(&toml::Value::Table(table), &mut values);
        values
    };
    let (one, two) = (flat(&before), flat(&after));
    assert_eq!(one.len(), two.len());
    for (a, b) in one.iter().zip(&two) {
        assert!((a - b).abs() < 1e-12, "{a} devenu {b}");
    }
}

fn collect(v: &toml::Value, out: &mut Vec<f64>) {
    match v {
        toml::Value::Float(f) => out.push(*f),
        toml::Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
        toml::Value::Table(t) => t.values().for_each(|x| collect(x, out)),
        _ => {}
    }
}

#[test]
fn missing_value_is_named() {
    for (id, name) in [
        ("esc/generic", "i_max_a"),
        ("motor/generic", "i_max_a"),
        ("battery/generic", "charge_cell_v"),
        ("camera/generic", "power_w"),
        ("camera/generic", "fov_h_rad"),
    ] {
        let mut b = Build::generic();
        b.part(id).params.remove(name).unwrap();
        let e = b.try_physics().unwrap_err();
        assert_eq!((e.code, e.what.as_str()), ("MISSING", id));
        assert!(e.reason.contains(name), "{e}");
    }
    let weakest = Build::generic().physics().params.provenance;
    assert_eq!(weakest["motor.a.r_eff_ohm"].src, Src::Suppose.name());
}
