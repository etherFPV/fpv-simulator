//! Paquet de carte ouvert, montré à l'appelant sans copie.
use crate::session::Failure;
use crate::types::*;
use drone_course::{Direction, GateKind, Side};
use glam::DVec2;
use map_format::Package;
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

    pub fn roofs(&self, low: DVec2, step_m: f64, size: [usize; 2]) -> Vec<f32> {
        weather::roofs(&self.package.scene, low, step_m, size)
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
            // Un contrôle ne vaut que pour un drone, inconnu ici : rien n'est promis.
            validated: 0,
            reserved: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use drone_course::map_hash;
    use std::{ffi::CString, fs, path::Path, ptr};

    /// Une carte contrôlée l'est pour un seul drone : rien ne dit ici que c'est celui du joueur.
    #[test]
    fn a_map_checked_for_one_drone_promises_nothing() {
        use map_format::{CheckedDrone, Package, Report, tagged};
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let p = Package::read(&maps.join("data/maps/anneau-10/1.0.0.dsmap")).unwrap();
        let report = Report {
            rules: "1".into(),
            map_hash: tagged(&p.map_hash),
            profile: p.origin.profile.clone(),
            drone: CheckedDrone {
                id: "a/b".into(),
                class: "5in".into(),
                params_blake3: String::new(),
                radius_m: 0.17,
                felt_max_g: 2.0,
                speed_max_mps: 18.0,
                calibrated: false,
            },
            conditions: String::new(),
            free_flight: false,
            lap_m: 1.0,
            lap_s: 1.0,
            problems: vec![],
            omitted: 0,
        };
        let checked = Package::validated(p.origin, &p.scene, &p.course, &p.objects, report);
        let seen = super::DsPackage::new(checked.unwrap()).unwrap_or_else(|_| panic!("refusé"));
        assert_eq!(seen.view().validated, 0);
    }

    /// Un débordement de pile emporterait le jeu : `catch_unwind` ne l'arrête pas.
    #[test]
    fn an_endless_decor_is_refused_by_both_doors() {
        let mesh = dscol::Mesh {
            vertices: vec![[-1e38; 3], [1e38, 0.0, 1e38], [0.0, 1e38, 0.0]],
            triangles: vec![[0, 1, 2]; 200],
            triangle_materials: vec![0; 200],
        };
        let instance = dscol::Instance {
            mesh: 0,
            object_id: 1,
            position: [0.0; 3],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: 1e300,
        };
        let material = dscol::Material {
            id: 0,
            restitution: 0.3,
            friction: 0.5,
        };
        let decor = dscol::Scene {
            materials: vec![material],
            meshes: vec![mesh],
            instances: vec![instance],
            capsules: vec![],
        };
        let decor = decor.to_bytes();

        // Une carte livrée, dont on remplace le décor et les empreintes.
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/etherfpv.base");
        let good = maps.join("data/maps/piece/1.1.0.dsmap");
        let dir = std::env::temp_dir().join(format!("drone-cabi-{}.dsmap", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        for file in fs::read_dir(good).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), dir.join(file.file_name())).unwrap();
        }
        let read = |name: &str| fs::read(dir.join(name)).unwrap();
        let hex = |hash: [u8; 32]| blake3::Hash::from_bytes(hash).to_hex().to_string();
        let (old, course) = (read("decor.dscol"), read("course.json"));
        let mut manifest = String::from_utf8(read("manifest.json")).unwrap();
        for (from, to) in [
            (
                *blake3::hash(&old).as_bytes(),
                *blake3::hash(&decor).as_bytes(),
            ),
            (map_hash(&old, &course), map_hash(&decor, &course)),
        ] {
            assert!(manifest.contains(&hex(from)));
            manifest = manifest.replace(&hex(from), &hex(to));
        }
        fs::write(dir.join("decor.dscol"), &decor).unwrap();
        fs::write(dir.join("manifest.json"), manifest).unwrap();

        let (mut package, mut error) = (ptr::null_mut(), [0; 256]);
        let path = CString::new(dir.to_str().unwrap()).unwrap();
        // SAFETY: tout ce qui est donné vit pendant l'appel.
        let code =
            unsafe { crate::open_package(path.as_ptr(), &mut package, error.as_mut_ptr(), 256) };
        assert!(code == crate::types::DS_ERROR_FAILED && package.is_null() && error[0] != 0);
        fs::remove_dir_all(dir).unwrap();

        let mut session = crate::session::DsSession::new(None);
        let loading = session.load_map(&decor, &course, None);
        assert!(loading.is_ok());
        // Attend la fin du chargement.
        drop(session);
    }
}
