use crate::{Capsule, HASHED_FROM, Instance, MAGIC, Material, Mesh, Scene, VERSION};

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u32s(&mut self, values: &[u32]) {
        for v in values {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn f64s(&mut self, values: &[f64]) {
        for v in values {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn material(&mut self, m: &Material) {
        self.u32s(&[m.id, 0]);
        self.f64s(&[m.restitution, m.friction]);
    }

    fn mesh(&mut self, m: &Mesh) {
        self.u64(m.vertices.len() as u64);
        self.u64(m.triangles.len() as u64);
        for v in m.vertices.as_flattened() {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
        self.u32s(m.triangles.as_flattened());
        self.u32s(&m.triangle_materials);
        self.0.resize(self.0.len().next_multiple_of(8), 0);
    }

    fn instance(&mut self, i: &Instance) {
        self.u32s(&[i.mesh, 0]);
        self.u64(i.object_id);
        self.f64s(&i.position);
        self.f64s(&i.rotation_wxyz);
        self.f64s(&[i.scale]);
    }

    fn capsule(&mut self, c: &Capsule) {
        self.u32s(&[c.material, 0]);
        self.u64(c.object_id);
        self.f64s(c.ends.as_flattened());
        self.f64s(&[c.radius]);
    }
}

pub fn write(scene: &Scene) -> Vec<u8> {
    let mut w = Writer::default();
    w.0.extend_from_slice(&MAGIC);
    w.u32s(&[VERSION, 0]);
    w.0.resize(HASHED_FROM, 0); // place de l'empreinte

    w.u64(scene.materials.len() as u64);
    w.u64(scene.meshes.len() as u64);
    w.u64(scene.instances.len() as u64);
    w.u64(scene.capsules.len() as u64);
    scene.materials.iter().for_each(|m| w.material(m));
    scene.meshes.iter().for_each(|m| w.mesh(m));
    scene.instances.iter().for_each(|i| w.instance(i));
    scene.capsules.iter().for_each(|c| w.capsule(c));

    let hash = blake3::hash(&w.0[HASHED_FROM..]);
    w.0[16..HASHED_FROM].copy_from_slice(hash.as_bytes());
    w.0
}
