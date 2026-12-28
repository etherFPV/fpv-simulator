//! Écriture d'une carte à partir des tableaux de l'appelant.
use crate::session::Failure;
use crate::types::*;
use drone_course::{Course, Direction, Gate, GateKind, Pass, SCHEMA, Side, Start};
use dscol::{Capsule, DscolError, Instance, Material, Mesh, Scene};
use std::ffi::{CStr, c_char};
use std::fs::File;
use std::io::Write;
use std::path::Path;

/// # Safety
/// `p` désigne `n` valeurs, ou `n` est nul.
unsafe fn list<'a, T>(p: *const T, n: usize) -> Result<&'a [T], Failure> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() {
        return Err(Failure::Argument("Tableau manquant"));
    }
    // SAFETY: contrat de la fonction.
    Ok(unsafe { std::slice::from_raw_parts(p, n) })
}

/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: contrat de la fonction.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// # Safety
/// Les tableaux de `m` ont la longueur annoncée.
pub unsafe fn write(m: &DsMap, dscol: &Path, course: &Path) -> Result<(), Failure> {
    // SAFETY: contrat de la fonction.
    let (scene, names, track) = unsafe { (scene(m)?, names(m)?, track(m)?) };
    scene.validate().map_err(failed)?;
    scene.check_cost().map_err(|e| match e {
        DscolError::TooDense { objects, count, .. } => {
            let mut culprits: Vec<_> = scene
                .instances
                .iter()
                .filter(|i| objects.contains(&i.object_id))
                .map(|i| names[i.mesh as usize].as_str())
                .collect();
            culprits.sort_unstable();
            culprits.dedup();
            Failure::Failed(format!(
                "{} : trop fin pour les collisions ({count} triangles ou câbles au même endroit). Le simplifier",
                culprits.join(", ")
            ))
        }
        e => failed(e),
    })?;
    let json = track.to_json().map_err(failed)?;
    save(dscol, &scene.to_bytes())?;
    save(course, json.as_bytes())
}

fn failed(e: impl ToString) -> Failure {
    Failure::Failed(e.to_string())
}

/// Écrit à côté, vide sur le disque, puis remplace d'un coup : une coupure laisse l'ancien fichier
/// ou le nouveau, entiers.
pub fn save(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let part = path.with_added_extension("part");
    let write = || {
        let mut file = File::create(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&part, path)?;
        // Le nouveau nom aussi. Le fichier est déjà en place : un refus ici n'est pas un échec.
        if let Some(dir) = path.parent() {
            let _ = File::open(dir).and_then(|d| d.sync_all());
        }
        Ok(())
    };
    write()
        .map_err(|e: std::io::Error| Failure::Failed(format!("{} : {e}", path.display())))
}

unsafe fn names(m: &DsMap) -> Result<Vec<String>, Failure> {
    // SAFETY: contrat de `write`.
    unsafe {
        let meshes = list(m.meshes, m.mesh_count as usize)?;
        Ok(meshes.iter().map(|x| text(x.name)).collect())
    }
}

unsafe fn scene(m: &DsMap) -> Result<Scene, Failure> {
    // SAFETY: contrat de `write`.
    let (materials, meshes, instances, capsules) = unsafe {
        (
            list(m.materials, m.material_count as usize)?,
            list(m.meshes, m.mesh_count as usize)?,
            list(m.instances, m.instance_count as usize)?,
            list(m.capsules, m.capsule_count as usize)?,
        )
    };
    let mesh = |x: &DsMesh| {
        // SAFETY: contrat de `write`.
        let (vertices, triangles) = unsafe {
            (
                list(x.vertices, 3 * x.vertex_count as usize)?,
                list(x.triangles, 3 * x.triangle_count as usize)?,
            )
        };
        Ok(Mesh {
            vertices: vertices.as_chunks().0.to_vec(),
            triangles: triangles.as_chunks().0.to_vec(),
            triangle_materials: vec![x.material; x.triangle_count as usize],
        })
    };
    Ok(Scene {
        materials: (0..)
            .zip(materials)
            .map(|(id, x)| Material {
                id,
                restitution: x.restitution,
                friction: x.friction,
            })
            .collect(),
        meshes: meshes.iter().map(mesh).collect::<Result<_, Failure>>()?,
        instances: instances
            .iter()
            .map(|x| Instance {
                mesh: x.mesh,
                object_id: x.object_id,
                position: x.position_m,
                rotation_wxyz: x.rotation_wxyz,
                scale: x.scale,
            })
            .collect(),
        capsules: capsules
            .iter()
            .map(|x| Capsule {
                ends: x.ends_m,
                radius: x.radius_m,
                material: x.material,
                object_id: x.object_id,
            })
            .collect(),
    })
}

unsafe fn track(m: &DsMap) -> Result<Course, Failure> {
    // SAFETY: contrat de `write`.
    let (gates, passes) = unsafe {
        (
            list(m.gates, m.gate_count as usize)?,
            list(m.passes, m.pass_count as usize)?,
        )
    };
    let gate = |g: &DsGate| {
        Ok(Gate {
            // SAFETY: contrat de `write`.
            id: unsafe { text(g.id) },
            kind: match g.kind {
                DS_GATE => GateKind::Gate,
                DS_GATE_FLAG => GateKind::Flag,
                DS_GATE_HURDLE => GateKind::Hurdle,
                _ => return Err(Failure::Argument("Genre de portique inconnu")),
            },
            center_m: g.center_m,
            azimuth_deg: g.azimuth_deg,
            tilt_deg: g.tilt_deg,
            width_m: g.width_m,
            height_m: g.height_m,
            side: match g.side {
                DS_SIDE_NONE => None,
                DS_SIDE_LEFT => Some(Side::Left),
                DS_SIDE_RIGHT => Some(Side::Right),
                _ => return Err(Failure::Argument("Côté inconnu")),
            },
        })
    };
    let gates = gates.iter().map(gate).collect::<Result<Vec<_>, _>>()?;
    let pass = |p: &DsPass| {
        let gate = gates.get(p.gate as usize);
        Ok(Pass {
            gate: gate
                .ok_or_else(|| Failure::Failed("Un passage désigne un portique absent".into()))?
                .id
                .clone(),
            direction: if p.forward == 0 {
                Direction::Backward
            } else {
                Direction::Forward
            },
        })
    };
    Ok(Course {
        schema: SCHEMA,
        start: Start {
            position_m: m.start_m,
            azimuth_deg: m.start_azimuth_deg,
        },
        passes: passes.iter().map(pass).collect::<Result<_, Failure>>()?,
        gates,
        finish: m.finish as usize,
        default_laps: m.laps,
    })
}
