//! Géométrie de collision d'une carte générée : distances et lignes de vue.
use dscol::Scene;
use glam::{DMat3, DQuat, DVec3};
use map_core::{Build, Document, LayerContent, NET, Op};
use parry3d_f64::bounding_volume::Aabb;
use parry3d_f64::partitioning::{Bvh, BvhBuildStrategy};
use parry3d_f64::query::details::local_ray_intersection_with_triangle;
use parry3d_f64::query::{PointQuery, Ray, RayCast};
use parry3d_f64::shape::{Capsule, FeatureId, Triangle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Terrain, ou sol d'un bâtiment.
    Ground,
    /// Dalle ou plafond : un sol vu du dessus.
    Slab,
    Cable,
    /// Élément du parcours.
    Course,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub distance: f64,
    pub point: DVec3,
    /// Vers l'origine de la mesure ; nulle pour un point à l'intérieur d'un câble.
    pub normal: DVec3,
    /// Rang de l'objet, voir [`Space::key`].
    pub object: usize,
    /// Rang du matériau dans la scène.
    pub material: u32,
    /// Faux si le rayon part de l'intérieur de l'objet.
    pub outside: bool,
}

struct Mesh {
    triangles: Vec<Triangle>,
    materials: Vec<u32>,
    tree: Bvh,
}

struct Placed {
    mesh: usize,
    position: DVec3,
    rotation: DMat3,
    scale: f64,
}

enum Leaf {
    Mesh(Placed),
    Rod(Capsule, u32),
}

/// Un arbre par maillage, et un arbre des objets posés.
pub struct Space {
    meshes: Vec<Mesh>,
    /// Chaque feuille, avec le rang de son objet.
    leaves: Vec<(Leaf, usize)>,
    /// Clé et sorte de chaque objet.
    objects: Vec<(String, Kind)>,
    tree: Bvh,
}

impl Space {
    pub fn new(document: &Document, build: &Build) -> Self {
        let scene = &build.scene;
        let made = document.overrides.iter();
        let made = made.filter(|o| matches!(o.op, Op::Add | Op::Replace));
        let pieces: std::collections::BTreeSet<_> = made.map(|o| o.target.as_str()).collect();
        let rods: std::collections::BTreeSet<_> =
            scene.capsules.iter().map(|c| c.object_id).collect();
        let objects = build.objects.iter().map(|(id, key)| {
            let (layer, last) = (key.split('/').next(), key.rsplit('/').next());
            let last = last.unwrap_or_default();
            // Le nom ne compte que s'il vient du générateur de cette couche : une pièce posée par
            // une retouche porte le nom que son auteur veut.
            let content = document
                .layers
                .iter()
                .find(|l| Some(l.id.as_str()) == layer);
            let kind = match (content.map(|l| &l.content), last) {
                _ if layer == Some("course") => Kind::Course,
                _ if pieces.contains(key.as_str()) => Kind::Other,
                (Some(LayerContent::Flat(_) | LayerContent::Noise(_)), _) => Kind::Ground,
                (Some(LayerContent::Interior(_) | LayerContent::Bando(_)), "sol") => Kind::Ground,
                (Some(LayerContent::Interior(_)), "plafond") => Kind::Slab,
                (Some(LayerContent::Bando(_)), "dalle") => Kind::Slab,
                // Un poteau de câble est rond aussi, mais se voit.
                (Some(LayerContent::Cable(_)), _) if rods.contains(id) && last.starts_with('c') => {
                    Kind::Cable
                }
                _ => Kind::Other,
            };
            (key.clone(), kind)
        });
        let objects = objects.collect();
        let ranks: Vec<u64> = build.objects.keys().copied().collect();
        Self::of(scene, objects, |id| {
            ranks.binary_search(&id).unwrap_or_default()
        })
    }

    fn of(scene: &Scene, objects: Vec<(String, Kind)>, rank: impl Fn(u64) -> usize) -> Self {
        let meshes: Vec<_> = scene.meshes.iter().map(Mesh::new).collect();
        let (mut leaves, mut boxes) = (vec![], vec![]);
        for i in &scene.instances {
            let [w, x, y, z] = i.rotation_wxyz;
            let placed = Placed {
                mesh: i.mesh as usize,
                position: DVec3::from_array(i.position),
                rotation: DMat3::from_quat(DQuat::from_xyzw(x, y, z, w).normalize()),
                scale: i.scale,
            };
            let b = meshes[placed.mesh].tree.root_aabb();
            let center = placed.position + placed.rotation * (b.center() * placed.scale);
            let half = placed.rotation.abs() * (b.half_extents() * placed.scale) + 1e-6;
            boxes.push(Aabb::new(center - half, center + half));
            leaves.push((Leaf::Mesh(placed), rank(i.object_id)));
        }
        for c in &scene.capsules {
            let [a, b] = c.ends.map(DVec3::from_array);
            boxes.push(Aabb::new(a.min(b) - c.radius, a.max(b) + c.radius));
            let rod = Capsule::new(a, b, c.radius);
            leaves.push((Leaf::Rod(rod, c.material), rank(c.object_id)));
        }
        Self {
            meshes,
            leaves,
            objects,
            tree: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes),
        }
    }

    pub fn key(&self, object: usize) -> &str {
        &self.objects[object].0
    }

    pub fn kind(&self, object: usize) -> Kind {
        self.objects[object].1
    }

    pub(crate) fn rank(&self, key: &str) -> Option<usize> {
        self.objects.iter().position(|o| o.0 == key)
    }

    /// Surface la plus proche, à moins de `max`, parmi les sortes choisies.
    pub fn nearest(&self, p: DVec3, max: f64, wanted: impl Fn(Kind) -> bool) -> Option<Hit> {
        let found = self.tree.find_best(
            max,
            |node, _| node.aabb().distance_to_local_point(p, true),
            |leaf, best| {
                let (shape, object) = &self.leaves[leaf as usize];
                if !wanted(self.kind(*object)) {
                    return None;
                }
                let (point, material) = match shape {
                    Leaf::Rod(rod, material) => (rod.project_local_point(p, true).point, *material),
                    Leaf::Mesh(at) => {
                        let mesh = &self.meshes[at.mesh];
                        let local = at.local(p);
                        let near = |t: u32| mesh.triangles[t as usize];
                        let (t, (_, seen)) =
                            mesh.tree.project_point(local, best / at.scale, |t, _| {
                                Some(near(t).project_local_point(local, true))
                            })?;
                        let point = at.position + at.rotation * (seen.point * at.scale);
                        (point, mesh.materials[t as usize])
                    }
                };
                Some(Found(Hit {
                    distance: point.distance(p),
                    point,
                    normal: (p - point).normalize_or_zero(),
                    object: *object,
                    material,
                    outside: true,
                }))
            },
        );
        found.map(|(_, Found(hit))| hit)
    }

    /// Première surface dans la direction unitaire `toward`, à moins de `max`.
    pub fn ray(&self, from: DVec3, toward: DVec3, max: f64) -> Option<Hit> {
        self.ray_past(from, toward, max, None)
    }

    /// Première surface qui arrête le regard : un filet le laisse passer.
    pub fn sight(
        &self,
        from: DVec3,
        toward: DVec3,
        max: f64,
        ignored: Option<usize>,
    ) -> Option<Hit> {
        self.cast(from, toward, max, |object, material| {
            Some(object) == ignored || material == NET
        })
    }

    /// Comme [`Self::ray`], sans voir l'objet `ignored`.
    pub fn ray_past(
        &self,
        from: DVec3,
        toward: DVec3,
        max: f64,
        ignored: Option<usize>,
    ) -> Option<Hit> {
        self.cast(from, toward, max, |object, _| Some(object) == ignored)
    }

    /// `through` : objet et matière que le rayon traverse. Une pièce n'a qu'une matière.
    fn cast(
        &self,
        from: DVec3,
        toward: DVec3,
        max: f64,
        through: impl Fn(usize, u32) -> bool,
    ) -> Option<Hit> {
        let world = Ray::new(from, toward);
        let found = self.tree.find_best(
            max,
            |node, best| node.cast_ray(&world, best),
            |leaf, best| {
                let (shape, object) = &self.leaves[leaf as usize];
                let (distance, normal, material, outside) = match shape {
                    Leaf::Rod(rod, material) => {
                        let hit = rod.cast_local_ray_and_get_normal(&world, best, true)?;
                        let far = hit.time_of_impact;
                        (far, hit.normal, *material, far > 0.0)
                    }
                    Leaf::Mesh(at) => {
                        let mesh = &self.meshes[at.mesh];
                        // Direction non unitaire : le temps reste une distance dans le monde.
                        let back = at.rotation.transpose() * toward / at.scale;
                        let ray = Ray::new(at.local(from), back);
                        let touch = |t: u32| {
                            let t = &mesh.triangles[t as usize];
                            local_ray_intersection_with_triangle(t.a, t.b, t.c, &ray)
                        };
                        let (t, distance) = mesh
                            .tree
                            .cast_ray(&ray, best, |t, _| touch(t).map(|h| h.0.time_of_impact))?;
                        let hit = touch(t)?.0;
                        let front = hit.feature == FeatureId::Face(0);
                        let normal = at.rotation * hit.normal;
                        (distance, normal, mesh.materials[t as usize], front)
                    }
                };
                if through(*object, material) {
                    return None;
                }
                Some(Found(Hit {
                    distance,
                    point: from + toward * distance,
                    normal,
                    object: *object,
                    material,
                    outside,
                }))
            },
        );
        found.map(|(_, Found(hit))| hit)
    }

    /// Coins bas et haut de tout le décor.
    pub fn bounds(&self) -> [DVec3; 2] {
        let b = self.tree.root_aabb();
        [b.mins, b.maxs]
    }
}

struct Found(Hit);

impl parry3d_f64::partitioning::BvhLeafCost for Found {
    fn cost(&self) -> f64 {
        self.0.distance
    }
}

impl Mesh {
    fn new(m: &dscol::Mesh) -> Self {
        let corner = |v: u32| DVec3::from_array(m.vertices[v as usize].map(f64::from));
        let all = m.triangles.iter().zip(&m.triangle_materials);
        let (triangles, materials): (Vec<_>, Vec<_>) = all
            .map(|(t, material)| (Triangle::from(t.map(corner)), *material))
            // Réduit à une ligne : ses voisins le remplacent.
            .filter(|(t, _)| (t.b - t.a).cross(t.c - t.a).length() > 1e-12)
            .unzip();
        let boxes: Vec<_> = triangles
            .iter()
            .map(|t| {
                let (low, high) = (t.a.min(t.b).min(t.c), t.a.max(t.b).max(t.c));
                // Épaisseur : l'arbre se construit d'après les volumes, tous nuls sur un sol plat.
                let pad = 1e-6 + 0.01 * (high - low).max_element();
                Aabb::new(low - pad, high + pad)
            })
            .collect();
        Self {
            tree: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes),
            triangles,
            materials,
        }
    }
}

impl Placed {
    fn local(&self, p: DVec3) -> DVec3 {
        self.rotation.transpose() * (p - self.position) / self.scale
    }
}
