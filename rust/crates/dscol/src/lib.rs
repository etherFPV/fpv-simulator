//! Format binaire de collision du décor (`.dscol`).
//!
//! Unités SI, repère ENU. Crate de calcul pur : elle lit et produit des octets,
//! jamais de fichier.
//!
//! # Disposition, version 1
//!
//! Tout est petit-boutiste. Chaque bloc commence à un multiple de 8 octets.
//! Les octets de bourrage valent zéro.
//!
//! | Position | Taille | Contenu |
//! |---|---|---|
//! | 0 | 8 | signature [`MAGIC`] |
//! | 8 | 4 | version, `u32` |
//! | 12 | 4 | zéro |
//! | 16 | 32 | BLAKE3 de tout ce qui suit, de l'octet 48 à la fin |
//! | 48 | 32 | nombres de matériaux, maillages, instances, capsules : 4 `u64` |
//! | 80 | | matériaux, puis maillages, instances et capsules, sans trou |
//!
//! - **Matériau**, 24 octets : identifiant `u32`, zéro `u32`, restitution `f64`,
//!   frottement `f64`.
//! - **Maillage**, taille variable : nombre de sommets `u64`, nombre de triangles
//!   `u64`, sommets `[f32; 3]`, indices `[u32; 3]` par triangle, matériau `u32`
//!   par triangle, puis bourrage jusqu'au multiple de 8.
//! - **Instance**, 80 octets : maillage `u32`, zéro `u32`, objet `u64`, position
//!   `[f64; 3]`, quaternion `[f64; 4]` (w, x, y, z), échelle `f64`.
//! - **Capsule**, 72 octets : matériau `u32`, zéro `u32`, objet `u64`, deux
//!   extrémités `[f64; 3]`, rayon `f64`.
//!
//! Les références à un matériau ou à un maillage sont des **rangs** dans leur
//! table, à partir de zéro.

mod cost;
mod error;
mod read;
mod validate;
mod write;

/// Objets posés et câbles, ensemble.
pub use cost::MAX_OBJECTS;
pub use error::DscolError;

/// Signature du fichier. La fin de ligne révèle un transfert en mode texte.
pub const MAGIC: [u8; 8] = *b"DSCOL\r\n\x1a";

/// Seule version lue et écrite.
pub const VERSION: u32 = 1;

/// Début de la partie couverte par l'empreinte.
const HASHED_FROM: usize = 48;

/// Décor fixe complet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub instances: Vec<Instance>,
    pub capsules: Vec<Capsule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Identifiant choisi par l'auteur du décor, unique dans le fichier.
    pub id: u32,
    /// Entre 0 (choc mou) et 1 (rebond parfait).
    pub restitution: f64,
    /// Coefficient de frottement, positif ou nul.
    pub friction: f64,
}

/// Maillage de triangles dans son repère local, en mètres.
/// Sens antihoraire vu de l'extérieur.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Rang du matériau de chaque triangle : même longueur que `triangles`.
    pub triangle_materials: Vec<u32>,
}

/// Maillage posé dans le monde : échelle, puis rotation, puis translation.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// Rang du maillage.
    pub mesh: u32,
    pub object_id: u64,
    pub position: [f64; 3],
    /// Quaternion unitaire, du repère local vers le monde.
    pub rotation_wxyz: [f64; 4],
    /// Échelle uniforme, entre 1e-6 et 1e6.
    pub scale: f64,
}

/// Câble, branche ou poteau.
#[derive(Debug, Clone, PartialEq)]
pub struct Capsule {
    /// Extrémités de l'axe : le volume les dépasse de `radius`.
    pub ends: [[f64; 3]; 2],
    pub radius: f64,
    /// Rang du matériau.
    pub material: u32,
    pub object_id: u64,
}

impl Scene {
    /// Écrit le décor. Le même décor donne toujours les mêmes octets.
    ///
    /// Le contenu n'est pas contrôlé ici : appeler [`Scene::validate`] avant,
    /// sinon un décor incorrect ne sera refusé qu'à la relecture.
    pub fn to_bytes(&self) -> Vec<u8> {
        write::write(self)
    }

    /// Lit et contrôle un décor. Aucune donnée n'est corrigée.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DscolError> {
        let scene = read::read(bytes)?;
        scene.validate()?;
        scene.check_cost()?;
        Ok(scene)
    }

    /// Rectangle qui contient tout le décor vu de dessus : plus petits x et y, puis plus grands.
    /// `None` pour un décor vide.
    pub fn footprint(&self) -> Option<[[f64; 2]; 2]> {
        let placed = self.instances.iter().flat_map(|i| {
            let mesh = &self.meshes[i.mesh as usize];
            mesh.vertices.iter().map(move |v| {
                let [x, y, _] = i.place(v.map(f64::from));
                [x, y]
            })
        });
        let ends = self.capsules.iter().flat_map(|c| {
            let around =
                |[x, y, _]: [f64; 3]| [[x - c.radius, y - c.radius], [x + c.radius, y + c.radius]];
            c.ends.into_iter().flat_map(around)
        });
        placed.chain(ends).fold(None, |all, p| {
            let [low, high] = all.unwrap_or([p; 2]);
            let pick = |f: fn(f64, f64) -> f64, a: [f64; 2]| [f(a[0], p[0]), f(a[1], p[1])];
            Some([pick(f64::min, low), pick(f64::max, high)])
        })
    }

    /// Contrôle valeurs, références et longueurs.
    pub fn validate(&self) -> Result<(), DscolError> {
        validate::validate(self)
    }

    /// Refuse un décor que la simulation ne pourrait pas suivre en temps réel. À appeler après
    /// [`Scene::validate`] et avant toute écriture ; la lecture le fait d'elle-même.
    pub fn check_cost(&self) -> Result<(), DscolError> {
        cost::check(self)
    }
}

impl Instance {
    /// Un point du maillage, à sa place dans le décor.
    pub fn place(&self, v: [f64; 3]) -> [f64; 3] {
        let ([w, x, y, z], [a, b, c]) = (self.rotation_wxyz, v);
        let turned = [
            (1.0 - 2.0 * (y * y + z * z)) * a
                + 2.0 * (x * y - w * z) * b
                + 2.0 * (x * z + w * y) * c,
            2.0 * (x * y + w * z) * a
                + (1.0 - 2.0 * (x * x + z * z)) * b
                + 2.0 * (y * z - w * x) * c,
            2.0 * (x * z - w * y) * a
                + 2.0 * (y * z + w * x) * b
                + (1.0 - 2.0 * (x * x + y * y)) * c,
        ];
        [0, 1, 2].map(|k| self.position[k] + self.scale * turned[k])
    }
}
