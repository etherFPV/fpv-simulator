//! Décor fixe, partagé entre les copies.
use crate::person;
use crate::piece::Piece;
use dscol::{DscolError, Scene};
use glam::{DMat3, DQuat, DVec3, dvec3};
use parry3d_f64::bounding_volume::Aabb;
use parry3d_f64::partitioning::{Bvh, BvhBuildStrategy};
use parry3d_f64::query::details::local_ray_intersection_with_triangle;
use parry3d_f64::query::{Ray, RayCast};
use parry3d_f64::shape::Capsule;
use std::fmt;
use std::sync::Arc;

/// Au-delà, les millimètres se perdent dans les sommets `f32` et les produits de coordonnées.
const MAX_COORDINATE: f64 = 1e6;

/// Décor. Le copier ne coûte rien : son contenu est partagé.
#[derive(Clone, Debug, Default)]
pub struct World {
    pub(crate) ground: Ground,
}

#[derive(Clone, Debug, Default)]
pub(crate) enum Ground {
    #[default]
    Empty,
    /// Sol plan infini, à cette altitude.
    Flat(f64),
    Scene(Arc<Fixed>),
}

/// Raison du refus d'un décor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    /// Contenu incorrect.
    Scene(DscolError),
    /// Objet à plus de 1 000 km de l'origine, par exemple `instances[3]`.
    TooFar(String),
    /// Plus de 4 milliards d'éléments.
    TooMany,
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scene(e) => e.fmt(f),
            Self::TooFar(what) => {
                write!(f, "décor refusé : {what} dépasse 1 000 km de l'origine")
            }
            Self::TooMany => write!(f, "décor refusé : trop d'objets"),
        }
    }
}

impl std::error::Error for WorldError {}

impl World {
    /// Aucun obstacle.
    pub const fn empty() -> Self {
        Self {
            ground: Ground::Empty,
        }
    }

    /// Sol plan infini à l'altitude `z`.
    pub const fn flat(z: f64) -> Self {
        Self {
            ground: Ground::Flat(z),
        }
    }

    /// Prépare un décor. Long pour une ville : à faire hors de la boucle de vol.
    pub fn from_scene(scene: &Scene) -> Result<Self, WorldError> {
        scene.validate().map_err(WorldError::Scene)?;
        Ok(Self {
            ground: Ground::Scene(Arc::new(Fixed::new(scene)?)),
        })
    }

    /// Le même décor, avec une personne debout à cet endroit. Un sol plan ou vide reste sans elle.
    /// À faire hors de la boucle de vol.
    pub fn with_person(&self, feet: DVec3) -> Self {
        let Ground::Scene(fixed) = &self.ground else {
            return self.clone();
        };
        Self {
            ground: Ground::Scene(Arc::new(fixed.with_person(feet))),
        }
    }

    /// Distance de `from` au premier obstacle vers `to`. `None` : rien entre les deux. N'alloue
    /// rien.
    pub fn ray(&self, from: DVec3, to: DVec3) -> Option<f64> {
        let far = from.distance(to);
        let toward = (to - from).try_normalize()?;
        match &self.ground {
            Ground::Empty => None,
            Ground::Flat(z) => {
                let down = (z - from.z) / toward.z;
                (0.0..=far).contains(&down).then_some(down)
            }
            Ground::Scene(fixed) => fixed.ray(from, toward, far),
        }
    }

    /// Aucune surface à moins de `radius` de ce point.
    pub fn is_clear(&self, center: DVec3, radius: f64) -> bool {
        match &self.ground {
            Ground::Empty => true,
            Ground::Flat(z) => center.z - z >= radius,
            Ground::Scene(fixed) => {
                let area = Aabb::new(center - radius, center + radius);
                fixed.visit(&area, |p| {
                    p.nearest(center).distance(center) >= radius + p.radius
                })
            }
        }
    }
}

struct Mesh {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    materials: Vec<u32>,
    tree: Bvh,
}

#[derive(Clone)]
struct Placed {
    mesh: u32,
    object_id: u64,
    position: DVec3,
    rotation: DMat3,
    scale: f64,
}

/// Un arbre par maillage, partagé par ses instances, et un arbre des instances et câbles.
pub(crate) struct Fixed {
    meshes: Arc<Vec<Mesh>>,
    placed: Vec<Placed>,
    cables: Vec<Piece>,
    /// Restitution et frottement.
    materials: Vec<(f64, f64)>,
    /// Feuilles : instances, puis câbles.
    tree: Bvh,
}

impl fmt::Debug for Fixed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Fixed({} maillages, {} instances, {} câbles)",
            self.meshes.len(),
            self.placed.len(),
            self.cables.len()
        )
    }
}

impl Fixed {
    fn new(scene: &Scene) -> Result<Self, WorldError> {
        let few = |n: usize| u32::try_from(n).is_ok();
        if !few(scene.instances.len().saturating_add(scene.capsules.len()))
            || !scene.meshes.iter().all(|m| few(m.triangles.len()))
        {
            return Err(WorldError::TooMany);
        }
        let meshes: Vec<_> = scene.meshes.iter().map(Mesh::new).collect();
        let near = |b: &Aabb| {
            b.mins.cmpgt(DVec3::splat(-MAX_COORDINATE)).all()
                && b.maxs.cmplt(DVec3::splat(MAX_COORDINATE)).all()
        };
        let mut placed = Vec::with_capacity(scene.instances.len());
        for (i, x) in scene.instances.iter().enumerate() {
            let tree = &meshes[x.mesh as usize].tree;
            if tree.is_empty() {
                continue; // aucun triangle utile
            }
            let [w, qx, qy, qz] = x.rotation_wxyz;
            let p = Placed {
                mesh: x.mesh,
                object_id: x.object_id,
                position: DVec3::from_array(x.position),
                rotation: DMat3::from_quat(DQuat::from_xyzw(qx, qy, qz, w).normalize()),
                scale: x.scale,
            };
            let b = p.to_world(&tree.root_aabb());
            if !near(&b) {
                return Err(WorldError::TooFar(format!("instances[{i}]")));
            }
            placed.push(p);
        }
        let mut cables = Vec::with_capacity(scene.capsules.len());
        for (i, c) in scene.capsules.iter().enumerate() {
            let [a, b] = c.ends.map(DVec3::from_array);
            let cable = Piece::cable([a, b], c.radius, c.material, c.object_id);
            if !near(&cable.bounds()) {
                return Err(WorldError::TooFar(format!("capsules[{i}]")));
            }
            cables.push(cable);
        }
        let materials = scene.materials.iter();
        let materials = materials.map(|m| (m.restitution, m.friction)).collect();
        Ok(Self::planted(Arc::new(meshes), placed, cables, materials))
    }

    /// Construit l'arbre des instances et des câbles.
    fn planted(
        meshes: Arc<Vec<Mesh>>,
        placed: Vec<Placed>,
        cables: Vec<Piece>,
        materials: Vec<(f64, f64)>,
    ) -> Self {
        let place = |p: &Placed| p.to_world(&meshes[p.mesh as usize].tree.root_aabb());
        let boxes = placed.iter().map(place);
        let boxes: Vec<_> = boxes.chain(cables.iter().map(Piece::bounds)).collect();
        Self {
            tree: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes),
            meshes,
            placed,
            cables,
            materials,
        }
    }

    fn with_person(&self, feet: DVec3) -> Self {
        let mut materials = self.materials.clone();
        let mut cables = self.cables.clone();
        cables.extend(person::parts(feet, materials.len() as u32));
        materials.push(person::MATERIAL);
        Self::planted(self.meshes.clone(), self.placed.clone(), cables, materials)
    }

    /// Restitution et frottement.
    pub fn material(&self, piece: &Piece) -> (f64, f64) {
        self.materials[piece.material as usize]
    }

    /// Passe à `visit` tout ce qui peut toucher la boîte, dans un ordre toujours identique.
    /// S'arrête dès que `visit` rend `false`, et rend alors `false`.
    pub fn visit(&self, area: &Aabb, mut visit: impl FnMut(&Piece) -> bool) -> bool {
        for leaf in self.tree.intersect_aabb(area) {
            let leaf = leaf as usize;
            let Some(p) = self.placed.get(leaf) else {
                if visit(&self.cables[leaf - self.placed.len()]) {
                    continue;
                }
                return false;
            };
            let mesh = &self.meshes[p.mesh as usize];
            for t in mesh.tree.intersect_aabb(&p.to_mesh(area)) {
                let t = t as usize;
                let corner = |v| p.position + p.rotation * (vertex(&mesh.vertices, v) * p.scale);
                // Sans `map`, que le compilateur traduit ici par une boucle lente.
                let [a, b, c] = mesh.triangles[t];
                let corners = [corner(a), corner(b), corner(c)];
                let piece = Piece::triangle(corners, mesh.materials[t], p.object_id);
                if piece.is_some_and(|piece| !visit(&piece)) {
                    return false;
                }
            }
        }
        true
    }

    /// `toward` est unitaire.
    fn ray(&self, from: DVec3, toward: DVec3, far: f64) -> Option<f64> {
        let world = Ray::new(from, toward);
        let touch = |leaf: u32, best: f64| {
            let leaf = leaf as usize;
            let Some(p) = self.placed.get(leaf) else {
                let cable = &self.cables[leaf - self.placed.len()];
                let [a, b] = [cable.corners()[0], cable.corners()[1]];
                return Capsule::new(a, b, cable.radius).cast_local_ray(&world, best, true);
            };
            let mesh = &self.meshes[p.mesh as usize];
            // Direction non unitaire : le temps reste une distance dans le monde.
            let back = p.rotation.transpose();
            let ray = Ray::new(
                back * (from - p.position) / p.scale,
                back * toward / p.scale,
            );
            let hit = mesh.tree.cast_ray(&ray, best, |t, _| {
                let [a, b, c] = mesh.triangles[t as usize].map(|v| vertex(&mesh.vertices, v));
                let hit = local_ray_intersection_with_triangle(a, b, c, &ray);
                hit.map(|h| h.0.time_of_impact)
            });
            hit.map(|(_, distance)| distance)
        };
        let hit = self.tree.cast_ray(&world, far, touch);
        hit.map(|(_, distance)| distance).filter(|d| *d <= far)
    }
}

fn vertex(vertices: &[[f32; 3]], i: u32) -> DVec3 {
    let [x, y, z] = vertices[i as usize];
    dvec3(x.into(), y.into(), z.into())
}

impl Mesh {
    fn new(m: &dscol::Mesh) -> Self {
        let mut mesh = Self {
            vertices: m.vertices.clone(),
            triangles: Vec::with_capacity(m.triangles.len()),
            materials: Vec::with_capacity(m.triangles.len()),
            tree: Bvh::new(),
        };
        let mut boxes = Vec::with_capacity(m.triangles.len());
        for (t, material) in m.triangles.iter().zip(&m.triangle_materials) {
            let corners = t.map(|v| vertex(&m.vertices, v));
            if Piece::triangle(corners, 0, 0).is_none() {
                continue;
            }
            let [a, b, c] = corners;
            let (low, high) = (a.min(b).min(c), a.max(b).max(c));
            // Épaisseur : l'arbre se construit d'après les volumes, tous nuls sur un sol plat.
            let pad = 0.01 * (high - low).max_element();
            boxes.push(Aabb::new(low - pad, high + pad));
            mesh.triangles.push(*t);
            mesh.materials.push(*material);
        }
        mesh.tree = Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes);
        mesh
    }
}

impl Placed {
    /// Boîte du maillage vue dans le monde.
    fn to_world(&self, b: &Aabb) -> Aabb {
        let center = self.position + self.rotation * (b.center() * self.scale);
        let half = self.rotation.abs() * (b.half_extents() * self.scale);
        grown(center, half)
    }

    /// Boîte du monde vue dans le maillage.
    fn to_mesh(&self, b: &Aabb) -> Aabb {
        let back = self.rotation.transpose();
        let center = back * (b.center() - self.position) / self.scale;
        let half = back.abs() * (b.half_extents() / self.scale);
        grown(center, half)
    }
}

/// L'arrondi des calculs ne doit jamais faire manquer un triangle.
fn grown(center: DVec3, half: DVec3) -> Aabb {
    let half = half + (center.abs() + half) * 1e-12;
    Aabb::new(center - half, center + half)
}
