use std::collections::HashSet;

use crate::{Capsule, DscolError, Instance, Mesh, Scene};

type Result = std::result::Result<(), DscolError>;

/// Écart admis sur la norme d'un quaternion. Au-delà, il n'est pas renormalisé
/// en silence : la valeur vient d'une erreur.
const UNIT_TOLERANCE: f64 = 1e-6;

/// Au-delà, aucune mesure n'a de sens, et la recherche des zones denses ne finirait pas.
const MAX_M: f64 = 1e6;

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

/// Un NaN rend la comparaison fausse : il est refusé.
fn all_near(values: &[f64]) -> bool {
    values.iter().all(|v| v.abs() <= MAX_M)
}

fn in_table(index: u32, len: usize) -> bool {
    (index as usize) < len
}

const TOO_FAR: &str = "contient une valeur non finie, ou de plus de 1 000 km";
const NO_MATERIAL: &str = "désigne un matériau absent";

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
            all_near(&v.map(f64::from)),
            || format!("meshes[{i}].vertices[{k}]"),
            TOO_FAR,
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
    check(all_near(&x.position), at("position"), TOO_FAR)?;
    let norm = x.rotation_wxyz.iter().map(|q| q * q).sum::<f64>().sqrt();
    // Un NaN rend la comparaison fausse, donc refuse.
    check(
        (norm - 1.0).abs() <= UNIT_TOLERANCE,
        at("rotation_wxyz"),
        "n'est pas un quaternion unitaire",
    )?;
    check(
        (1e-6..=1e6).contains(&x.scale),
        at("scale"),
        "doit être entre un millionième et un million",
    )
}

fn capsule(i: usize, c: &Capsule, materials: usize) -> Result {
    let at = |name| move || format!("capsules[{i}].{name}");
    check(all_near(c.ends.as_flattened()), at("ends"), TOO_FAR)?;
    check(
        c.radius > 0.0 && c.radius <= MAX_M,
        at("radius"),
        "doit être positif, et de 1 000 km au plus",
    )?;
    check(in_table(c.material, materials), at("material"), NO_MATERIAL)
}
