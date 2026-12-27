//! Paquet de carte ouvert, montré à l'appelant sans copie.
use crate::session::Failure;
use crate::types::*;
use drone_course::{Direction, GateKind, Side};
use map_format::{Package, Status};
use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::path::Path;

/// Les tableaux montrés pointent dans `package`, qui ne change plus.
pub struct DsPackage {
    package: Package,
    materials: Vec<DsMaterial>,
    meshes: Vec<DsMesh>,
    instances: Vec<DsInstance>,
    capsules: Vec<DsCapsule>,
    gates: Vec<DsGate>,
    passes: Vec<DsPass>,
    /// Identité et version, puis nom de chaque portique.
    texts: Vec<CString>,
}

impl DsPackage {
    pub fn open(dir: &Path) -> Result<Self, Failure> {
        Self::new(Package::read(dir).map_err(|e| Failure::Failed(e.to_string()))?)
    }

    pub fn new(package: Package) -> Result<Self, Failure> {
        let (scene, course) = (&package.scene, &package.course);
        let origin = &package.origin;
        let names = course.gates.iter().map(|g| g.id.as_str());
        let version = origin.version.as_deref().unwrap_or("");
        let texts = [origin.content_id.as_str(), version]
            .into_iter()
            .chain(names);
        let texts = texts.map(CString::new).collect::<Result<Vec<_>, _>>();
        let texts = texts.map_err(|e| Failure::Failed(e.to_string()))?;

        let materials = scene.materials.iter().map(|m| DsMaterial {
            restitution: m.restitution,
            friction: m.friction,
        });
        let meshes = scene.meshes.iter().map(|m| DsMesh {
            name: c"".as_ptr(),
            vertices: m.vertices.as_ptr().cast(),
            triangles: m.triangles.as_ptr().cast(),
            vertex_count: m.vertices.len() as u32,
            triangle_count: m.triangles.len() as u32,
            // Pour l'affichage seulement : le générateur n'en met qu'un par maillage.
            material: m.triangle_materials.first().copied().unwrap_or(0),
            reserved: 0,
        });
        let instances = scene.instances.iter().map(|i| DsInstance {
            object_id: i.object_id,
            position_m: i.position,
            rotation_wxyz: i.rotation_wxyz,
            scale: i.scale,
            mesh: i.mesh,
            reserved: 0,
        });
        let capsules = scene.capsules.iter().map(|c| DsCapsule {
            ends_m: c.ends,
            radius_m: c.radius,
            object_id: c.object_id,
            material: c.material,
            reserved: 0,
        });
        let gates = course.gates.iter().zip(&texts[2..]).map(|(g, id)| DsGate {
            id: id.as_ptr(),
            center_m: g.center_m,
            azimuth_deg: g.azimuth_deg,
            tilt_deg: g.tilt_deg,
            width_m: g.width_m,
            height_m: g.height_m,
            kind: match g.kind {
                GateKind::Gate => DS_GATE,
                GateKind::Flag => DS_GATE_FLAG,
                GateKind::Hurdle => DS_GATE_HURDLE,
            },
            side: match g.side {
                None => DS_SIDE_NONE,
                Some(Side::Left) => DS_SIDE_LEFT,
                Some(Side::Right) => DS_SIDE_RIGHT,
            },
        });
        let ranks: HashMap<_, _> = course
            .gates
            .iter()
            .map(|g| g.id.as_str())
            .zip(0..)
            .collect();
        let passes = course.passes.iter().map(|p| DsPass {
            gate: ranks[p.gate.as_str()],
            forward: u32::from(p.direction == Direction::Forward),
        });
        Ok(Self {
            materials: materials.collect(),
            meshes: meshes.collect(),
            instances: instances.collect(),
            capsules: capsules.collect(),
            gates: gates.collect(),
            passes: passes.collect(),
            texts,
            package,
        })
    }

    pub fn view(&self) -> DsPackageView {
        let course = &self.package.course;
        let text = |k: usize| -> *const c_char { self.texts[k].as_ptr() };
        DsPackageView {
            map: DsMap {
                materials: self.materials.as_ptr(),
                meshes: self.meshes.as_ptr(),
                instances: self.instances.as_ptr(),
                capsules: self.capsules.as_ptr(),
                gates: self.gates.as_ptr(),
                passes: self.passes.as_ptr(),
                start_m: course.start.position_m,
                start_azimuth_deg: course.start.azimuth_deg,
                material_count: self.materials.len() as u32,
                mesh_count: self.meshes.len() as u32,
                instance_count: self.instances.len() as u32,
                capsule_count: self.capsules.len() as u32,
                gate_count: self.gates.len() as u32,
                pass_count: self.passes.len() as u32,
                finish: course.finish as u32,
                laps: course.default_laps,
            },
            dscol: self.package.dscol().as_ptr(),
            dscol_len: self.package.dscol().len(),
            course: self.package.course_json().as_ptr(),
            course_len: self.package.course_json().len(),
            map_hash: self.package.map_hash,
            content_id: text(0),
            version: text(1),
            validated: match self.package.status {
                Status::NotValidated => 0,
                Status::Validated => 1,
            },
            reserved: 0,
        }
    }
}
