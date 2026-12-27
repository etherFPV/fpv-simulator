//! Décors et outils partagés par les essais de collision.
#![allow(dead_code)] // chaque essai n'en utilise qu'une partie
use drone_core::*;
use drone_params::DroneParams;
use dscol::{Capsule, Instance, Material, Mesh, Scene};
use glam::{DMat3, DQuat, DVec3, dvec3};

pub const G: f64 = 9.80665;

pub fn params() -> DroneParams {
    DroneParams::from_toml(include_str!(
        "../../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
    ))
    .unwrap()
}

/// Sans air, l'énergie ne peut baisser que par les chocs.
pub fn vacuum() -> Inputs {
    Inputs {
        motor_cmd: [0.0; 4],
        wind: [DVec3::ZERO; 5],
        env: Environment {
            rho: 0.0,
            ..Environment::default()
        },
    }
}

pub fn energy(s: &State, p: &DroneParams) -> f64 {
    let w = s.omega_body(p);
    let i = DMat3::from_cols_array_2d(&p.body.inertia_kg_m2);
    p.body.mass_kg * (0.5 * s.velocity.length_squared() + G * s.position.z) + 0.5 * w.dot(i * w)
}

/// Hauteur du point le plus bas au-dessus du plan de normale `n` passant par l'origine.
pub fn lowest(s: &State, p: &DroneParams, n: DVec3) -> f64 {
    contact_points(p)
        .map(|r| (s.position + s.attitude * r).dot(n))
        .fold(f64::INFINITY, f64::min)
}

/// Tirages reproductibles.
pub struct Dice(pub u64);

impl Dice {
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn vector(&mut self) -> DVec3 {
        dvec3(self.unit(), self.unit(), self.unit()) * 2.0 - 1.0
    }
    pub fn direction(&mut self) -> DVec3 {
        loop {
            let v = self.vector();
            if (0.01..1.0).contains(&v.length()) {
                return v.normalize();
            }
        }
    }
}

/// Décor vide avec un matériau : restitution 0,3 et frottement 0,5.
pub fn scene() -> Scene {
    Scene {
        materials: vec![Material {
            id: 1,
            restitution: 0.3,
            friction: 0.5,
        }],
        ..Scene::default()
    }
}

pub fn mesh(vertices: Vec<DVec3>, triangles: Vec<[u32; 3]>) -> Mesh {
    Mesh {
        vertices: vertices.iter().map(|v| v.as_vec3().to_array()).collect(),
        triangle_materials: vec![0; triangles.len()],
        triangles,
    }
}

pub fn place(scene: &mut Scene, mesh: Mesh, object_id: u64, position: DVec3, rotation: DQuat) {
    scene.instances.push(Instance {
        mesh: scene.meshes.len() as u32,
        object_id,
        position: position.to_array(),
        rotation_wxyz: [rotation.w, rotation.x, rotation.y, rotation.z],
        scale: 1.0,
    });
    scene.meshes.push(mesh);
}

pub fn cable(scene: &mut Scene, a: DVec3, b: DVec3, radius: f64, object_id: u64) {
    scene.capsules.push(Capsule {
        ends: [a.to_array(), b.to_array()],
        radius,
        material: 0,
        object_id,
    });
}

/// Nappe de `n × n` carreaux de côté `step`, centrée, d'altitude `z(x, y)`.
pub fn sheet(n: u32, step: f64, z: impl Fn(f64, f64) -> f64) -> Mesh {
    let half = 0.5 * f64::from(n) * step;
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (f64::from(i) * step - half, f64::from(j) * step - half);
            vertices.push(dvec3(x, y, z(x, y)));
            if i < n && j < n {
                let k = j * (n + 1) + i;
                triangles.push([k, k + 1, k + n + 2]);
                triangles.push([k, k + n + 2, k + n + 1]);
            }
        }
    }
    mesh(vertices, triangles)
}

/// Pavé fermé, normales vers l'extérieur.
pub fn block(half: DVec3) -> Mesh {
    let vertices = (0..8)
        .map(|k| {
            let sign = |bit: u32| if k >> bit & 1 == 0 { -1.0 } else { 1.0 };
            half * dvec3(sign(0), sign(1), sign(2))
        })
        .collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles = quads
        .iter()
        .flat_map(|[a, b, c, d]: &[u32; 4]| [[*a, *b, *c], [*a, *c, *d]])
        .collect();
    mesh(vertices, triangles)
}

/// Le chemin de `a` à `b`, vus du corps, traverse-t-il une pièce du drone ? Calcul séparé de
/// celui du noyau ; pièces réduites de 2 mm, la pénétration admise.
pub fn pierces(p: &DroneParams, a: DVec3, b: DVec3) -> bool {
    let d = b - a;
    let through_box = p.boxes.iter().any(|x| {
        let half = DVec3::from_array(x.half_m) - 2e-3;
        let a = a - DVec3::from_array(x.pos_m);
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for i in 0..3 {
            if d[i].abs() < 1e-15 {
                if a[i].abs() > half[i] {
                    return false;
                }
                continue;
            }
            let (u, v) = ((-half[i] - a[i]) / d[i], (half[i] - a[i]) / d[i]);
            from = from.max(u.min(v));
            to = to.min(u.max(v));
        }
        from <= to
    });
    through_box
        || p.rotors.iter().any(|r| {
            let a = a - DVec3::from_array(r.pos_m);
            let t = -a.z / d.z;
            // 3,2 mm : l'hélice est un polygone inscrit dans son cercle.
            (0.0..=1.0).contains(&t)
                && (a + d * t).truncate().length() < 0.5 * r.prop.diameter_m - 3.3e-3
        })
}
