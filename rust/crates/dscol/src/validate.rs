use std::collections::HashSet;

use crate::{Capsule, DscolError, Instance, Mesh, Scene};

type Result = std::result::Result<(), DscolError>;

/// Écart admis sur la norme d'un quaternion. Au-delà, il n'est pas renormalisé
/// en silence : la valeur vient d'une erreur.
const UNIT_TOLERANCE: f64 = 1e-6;

/// `field` n'est construit qu'en cas de refus : un décor a des millions de valeurs.
fn check(ok: bool, field: impl FnOnce() -> String, reason: &'static str) -> Result {
    if ok {
        return Ok(());
    }
    Err(DscolError::Invalid {
        field: field(),
        reason,
    })
}

fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn in_table(index: u32, len: usize) -> bool {
    (index as usize) < len
}

const NOT_FINITE: &str = "contient une valeur non finie";
const NO_MATERIAL: &str = "désigne un matériau absent";
const NOT_POSITIVE: &str = "doit être fini et strictement positif";

pub fn validate(scene: &Scene) -> Result {
    let mut ids = HashSet::new();
    for (i, m) in scene.materials.iter().enumerate() {
        let at = |name| move || format!("materials[{i}].{name}");
        check(ids.insert(m.id), at("id"), "est déjà utilisé")?;
        check(
            (0.0..=1.0).contains(&m.restitution),
            at("restitution"),
            "doit être entre 0 et 1",
        )?;
        check(
            m.friction.is_finite() && m.friction >= 0.0,
            at("friction"),
            "doit être fini et positif ou nul",
        )?;
    }
    for (i, m) in scene.meshes.iter().enumerate() {
        mesh(i, m, scene.materials.len())?;
    }
    for (i, x) in scene.instances.iter().enumerate() {
        instance(i, x, scene.meshes.len())?;
    }
    for (i, c) in scene.capsules.iter().enumerate() {
        capsule(i, c, scene.materials.len())?;
    }
    Ok(())
}

fn mesh(i: usize, m: &Mesh, materials: usize) -> Result {
    check(
        !m.triangles.is_empty(),
        || format!("meshes[{i}].triangles"),
        "est vide",
    )?;
    check(
        m.triangle_materials.len() == m.triangles.len(),
        || format!("meshes[{i}].triangle_materials"),
        "doit avoir un matériau par triangle",
    )?;
    for (k, v) in m.vertices.iter().enumerate() {
        check(
            v.iter().all(|x| x.is_finite()),
            || format!("meshes[{i}].vertices[{k}]"),
            NOT_FINITE,
        )?;
    }
    for (k, t) in m.triangles.iter().enumerate() {
        check(
            t.iter().all(|&v| in_table(v, m.vertices.len())),
            || format!("meshes[{i}].triangles[{k}]"),
            "désigne un sommet absent",
        )?;
    }
    for (k, &material) in m.triangle_materials.iter().enumerate() {
        check(
            in_table(material, materials),
            || format!("meshes[{i}].triangle_materials[{k}]"),
            NO_MATERIAL,
        )?;
    }
    Ok(())
}

fn instance(i: usize, x: &Instance, meshes: usize) -> Result {
    let at = |name| move || format!("instances[{i}].{name}");
    check(
        in_table(x.mesh, meshes),
        at("mesh"),
        "désigne un maillage absent",
    )?;
    check(all_finite(&x.position), at("position"), NOT_FINITE)?;
    let norm = x.rotation_wxyz.iter().map(|q| q * q).sum::<f64>().sqrt();
    // Un NaN rend la comparaison fausse, donc refuse.
    check(
        (norm - 1.0).abs() <= UNIT_TOLERANCE,
        at("rotation_wxyz"),
        "n'est pas un quaternion unitaire",
    )?;
    check(
        x.scale.is_finite() && x.scale > 0.0,
        at("scale"),
        NOT_POSITIVE,
    )
}

fn capsule(i: usize, c: &Capsule, materials: usize) -> Result {
    let at = |name| move || format!("capsules[{i}].{name}");
    check(all_finite(c.ends.as_flattened()), at("ends"), NOT_FINITE)?;
    check(
        c.radius.is_finite() && c.radius > 0.0,
        at("radius"),
        NOT_POSITIVE,
    )?;
    check(in_table(c.material, materials), at("material"), NO_MATERIAL)
}
