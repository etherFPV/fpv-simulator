//! Objets du décor, dans le repère de leur couche.
use crate::MapError;
use crate::shape::Opening;
use dscol::{Capsule, Instance, Mesh, Scene};
use std::collections::BTreeMap;

pub const GROUND: u32 = 0;
pub const COURSE: u32 = 1;
pub const CONCRETE: u32 = 2;
pub const WALL: u32 = 3;
pub const STEEL: u32 = 4;
/// Restitution et frottement, par rang de matériau. L'affichage choisit l'aspect, ou le modèle
/// 3D, d'après ce même rang.
pub const RED_BARREL: u32 = 5;
pub const BLUE_BARREL: u32 = 6;
pub const TYRE: u32 = 7;
pub const PIPE: u32 = 8;
pub const PLASTER: u32 = 9;
pub const PARQUET: u32 = 10;
pub const TILES: u32 = 11;
pub const FABRIC: u32 = 12;
pub const GLASS: u32 = 13;
/// Le jeu allume une lumière sous chaque objet de ce matériau.
pub const LAMP: u32 = 14;
pub const BRICK: u32 = 15;
pub const WOOD: u32 = 16;
/// Solide pour le drone ; la lumière et le regard passent.
pub const NET: u32 = 20;
/// Suite d'un tronc, une matière par modèle d'arbre : le jeu affiche le modèle entier à sa place.
pub const TREES: std::ops::Range<u32> = 21..27;
/// Rebond, puis frottement. Valeurs supposées.
/// Les [`ALWAYS`] premières lignes sont dans toutes les cartes, les suivantes seulement jusqu'à la
/// dernière dont la carte se sert : ajouter une ligne à la fin ne change aucune carte existante.
/// Dans l'ordre, après la lampe : brique, bois, roche, sable, glace très froide de Titan, filet tendu,
/// puis les six arbres, durs comme le bois.
/// Le rang 13 est le verre, pas encore posé : ajouté en même temps pour ne changer les
/// octets des cartes qu'une fois.
pub const MATERIALS: [(f64, f64); 27] = [
    (0.2, 0.7),
    (0.3, 0.5),
    (0.2, 0.7),
    (0.2, 0.6),
    (0.3, 0.4),
    (0.3, 0.4),
    (0.3, 0.4),
    (0.5, 0.9),
    (0.3, 0.4),
    (0.2, 0.6),
    (0.3, 0.5),
    (0.3, 0.5),
    (0.1, 0.8),
    (0.3, 0.4),
    (0.2, 0.4),
    (0.2, 0.6),
    (0.3, 0.5),
    (0.2, 0.7),
    (0.05, 0.6),
    (0.2, 0.4),
    (0.1, 0.8),
    (0.3, 0.5),
    (0.3, 0.5),
    (0.3, 0.5),
    (0.3, 0.5),
    (0.3, 0.5),
    (0.3, 0.5),
];
pub const ALWAYS: usize = 15;

/// Arrondi au millimètre, sans zéro négatif.
pub fn mm(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0 + 0.0
}

/// Tirage entre 0 et 1, propre à un objet et à un usage : il ne dépend d'aucun autre tirage.
pub fn draw(seed: u64, key: &str, usage: &str) -> f64 {
    let mut hash = blake3::Hasher::new();
    hash.update(&seed.to_le_bytes());
    for part in [key, usage] {
        hash.update(&(part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    let mut first = [0; 8];
    first.copy_from_slice(&hash.finalize().as_bytes()[..8]);
    // 53 bits : tout ce qu'un `f64` garde exactement.
    (u64::from_le_bytes(first) >> 11) as f64 / (1u64 << 53) as f64
}

/// Point tourné autour de la verticale.
pub fn turned([x, y]: [f64; 2], yaw_deg: f64) -> [f64; 2] {
    let (s, c) = libm::sincos(yaw_deg.to_radians());
    [x * c - y * s, x * s + y * c]
}

#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    Mesh(Mesh),
    /// Câble ou poteau rond : bouts de l'axe de chaque segment.
    Rods {
        ends: Vec<[[f64; 3]; 2]>,
        radius: f64,
        material: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub form: Form,
    pub at: [f64; 3],
    pub yaw_deg: f64,
    /// Taille d'un maillage partagé ; sans effet sur un câble.
    pub scale: f64,
    /// Trou du mur, pour le montrer ; déjà compris dans la forme.
    pub opening: Option<Opening>,
}

impl Object {
    pub fn mesh(mesh: Mesh, at: [f64; 3], yaw_deg: f64) -> Self {
        Self {
            form: Form::Mesh(mesh),
            at,
            yaw_deg,
            scale: 1.0,
            opening: None,
        }
    }

    pub fn open(self, opening: Option<Opening>) -> Self {
        Self { opening, ..self }
    }

    pub fn scaled(self, scale: f64) -> Self {
        Self { scale, ..self }
    }

    /// Coins de la boîte de l'objet, dans son propre repère.
    pub fn bounds(&self) -> [[f64; 3]; 2] {
        let mut corners = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        let mut see = |p: [f64; 3], around: f64| {
            for k in 0..3 {
                corners[0][k] = corners[0][k].min(p[k] - around);
                corners[1][k] = corners[1][k].max(p[k] + around);
            }
        };
        match &self.form {
            Form::Mesh(m) => m
                .vertices
                .iter()
                .for_each(|v| see(v.map(|x| f64::from(x) * self.scale), 0.0)),
            Form::Rods { ends, radius, .. } => ends.iter().flatten().for_each(|p| see(*p, *radius)),
        }
        corners
    }

    /// Empreinte de l'objet dans le repère de sa couche : déplacer la couche ne la change pas.
    pub fn fingerprint(&self) -> String {
        let mut hash = blake3::Hasher::new();
        let mut put = |bytes: &[u8]| {
            hash.update(bytes);
        };
        match &self.form {
            Form::Mesh(m) => {
                put(b"mesh");
                put(&(m.vertices.len() as u64).to_le_bytes());
                m.vertices
                    .iter()
                    .flatten()
                    .for_each(|x| put(&x.to_le_bytes()));
                m.triangles
                    .iter()
                    .flatten()
                    .for_each(|x| put(&x.to_le_bytes()));
                m.triangle_materials
                    .iter()
                    .for_each(|x| put(&x.to_le_bytes()));
            }
            Form::Rods {
                ends,
                radius,
                material,
            } => {
                put(b"rods");
                ends.iter()
                    .flatten()
                    .flatten()
                    .for_each(|x| put(&x.to_le_bytes()));
                put(&radius.to_le_bytes());
                put(&material.to_le_bytes());
            }
        }
        self.at
            .iter()
            .chain([&self.yaw_deg])
            .for_each(|x| put(&x.to_le_bytes()));
        // Les empreintes déjà notées dans des retouches restent bonnes.
        if self.scale != 1.0 {
            put(&self.scale.to_le_bytes());
        }
        format!("b3:{}", &hash.finalize().to_hex()[..32])
    }
}

/// Objets d'une couche, par clé, et place de leur repère dans le monde.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub origin: [f64; 3],
    pub yaw_deg: f64,
    pub objects: BTreeMap<String, Object>,
}

impl Placed {
    pub fn world(&self, p: [f64; 3]) -> [f64; 3] {
        let [x, y] = turned([p[0], p[1]], self.yaw_deg);
        [
            self.origin[0] + x,
            self.origin[1] + y,
            self.origin[2] + p[2],
        ]
    }

    /// Nombre d'objets de la scène : un câble en compte un par segment.
    pub fn pieces(&self) -> usize {
        let count = |o: &Object| match &o.form {
            Form::Mesh(_) => 1,
            Form::Rods { ends, .. } => ends.len(),
        };
        self.objects.values().map(count).sum()
    }

    /// Pose tous les objets. `id` rend l'identifiant entier d'une clé.
    pub fn pose(
        self,
        scene: &mut Scene,
        mut id: impl FnMut(String) -> Result<u64, MapError>,
    ) -> Result<(), MapError> {
        for (key, object) in &self.objects {
            let object_id = id(key.clone())?;
            let at = self.world(object.at).map(mm);
            let yaw = self.yaw_deg + object.yaw_deg;
            match &object.form {
                Form::Mesh(m) => {
                    let (s, c) = libm::sincos(yaw.to_radians() / 2.0);
                    pose(scene, m.clone(), object_id, at, [c, 0.0, 0.0, s]);
                    if let Some(last) = scene.instances.last_mut() {
                        last.scale = object.scale;
                    }
                }
                Form::Rods {
                    ends,
                    radius,
                    material,
                } => {
                    let world = |p: [f64; 3]| {
                        let [x, y] = turned([p[0], p[1]], yaw);
                        [mm(at[0] + x), mm(at[1] + y), mm(at[2] + p[2])]
                    };
                    let rods = ends.iter().map(|e| Capsule {
                        ends: e.map(world),
                        radius: *radius,
                        material: *material,
                        object_id,
                    });
                    scene.capsules.extend(rods);
                }
            }
        }
        Ok(())
    }
}

/// Deux objets de même forme partagent leur maillage.
pub fn pose(scene: &mut Scene, mesh: Mesh, object_id: u64, position: [f64; 3], q: [f64; 4]) {
    let known = scene.meshes.iter().position(|m| *m == mesh);
    let rank = known.unwrap_or_else(|| {
        scene.meshes.push(mesh);
        scene.meshes.len() - 1
    });
    scene.instances.push(Instance {
        mesh: rank as u32,
        object_id,
        position,
        rotation_wxyz: q,
        scale: 1.0,
    });
}
