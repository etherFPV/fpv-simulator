use crate::{Capsule, DscolError, HASHED_FROM, Instance, MAGIC, Material, Mesh, Scene, VERSION};

type Result<T> = std::result::Result<T, DscolError>;

/// Tailles minimales dans le fichier, pour contrôler un nombre avant de réserver.
const MATERIAL_SIZE: usize = 24;
const MESH_MIN_SIZE: usize = 16;
const INSTANCE_SIZE: usize = 80;
const CAPSULE_SIZE: usize = 72;

/// Lit dans l'ordre, sans jamais dépasser la fin.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let (head, tail) = self
            .rest
            .split_at_checked(len)
            .ok_or(DscolError::Truncated)?;
        self.rest = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (head, tail) = self.rest.split_first_chunk().ok_or(DscolError::Truncated)?;
        self.rest = tail;
        Ok(*head)
    }

    fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64> {
        self.array().map(u64::from_le_bytes)
    }

    fn f64(&mut self) -> Result<f64> {
        self.array().map(f64::from_le_bytes)
    }

    fn f64s<const N: usize>(&mut self) -> Result<[f64; N]> {
        let mut values = [0.0; N];
        for v in &mut values {
            *v = self.f64()?;
        }
        Ok(values)
    }

    fn zeros(&mut self, len: usize) -> Result<()> {
        if self.bytes(len)?.iter().any(|&b| b != 0) {
            return Err(DscolError::BadLayout);
        }
        Ok(())
    }

    /// Nombre d'éléments, refusé s'ils ne tiennent pas dans le reste du fichier.
    fn count(&mut self, min_size: usize) -> Result<usize> {
        let count = usize::try_from(self.u64()?).map_err(|_| DscolError::Truncated)?;
        if count > self.rest.len() / min_size {
            return Err(DscolError::Truncated);
        }
        Ok(count)
    }

    /// Lit d'abord les octets : la réservation ne dépasse pas leur taille.
    fn words<T>(&mut self, count: usize, convert: fn([u8; 4]) -> T) -> Result<Vec<T>> {
        let len = count.checked_mul(4).ok_or(DscolError::Truncated)?;
        let (words, _) = self.bytes(len)?.as_chunks::<4>();
        Ok(words.iter().map(|w| convert(*w)).collect())
    }

    fn triples<T: Copy>(&mut self, count: usize, convert: fn([u8; 4]) -> T) -> Result<Vec<[T; 3]>> {
        let len = count.checked_mul(12).ok_or(DscolError::Truncated)?;
        let (words, _) = self.bytes(len)?.as_chunks::<4>();
        let (triples, _) = words.as_chunks::<3>();
        Ok(triples.iter().map(|t| t.map(convert)).collect())
    }

    fn material(&mut self) -> Result<Material> {
        let id = self.u32()?;
        self.zeros(4)?;
        Ok(Material {
            id,
            restitution: self.f64()?,
            friction: self.f64()?,
        })
    }

    fn mesh(&mut self) -> Result<Mesh> {
        let vertex_count = self.count(12)?;
        let triangle_count = self.count(16)?;
        let mesh = Mesh {
            vertices: self.triples(vertex_count, f32::from_le_bytes)?,
            triangles: self.triples(triangle_count, u32::from_le_bytes)?,
            triangle_materials: self.words(triangle_count, u32::from_le_bytes)?,
        };
        let written = 12 * vertex_count + 16 * triangle_count;
        self.zeros(written.next_multiple_of(8) - written)?;
        Ok(mesh)
    }

    fn instance(&mut self) -> Result<Instance> {
        let mesh = self.u32()?;
        self.zeros(4)?;
        Ok(Instance {
            mesh,
            object_id: self.u64()?,
            position: self.f64s()?,
            rotation_wxyz: self.f64s()?,
            scale: self.f64()?,
        })
    }

    fn capsule(&mut self) -> Result<Capsule> {
        let material = self.u32()?;
        self.zeros(4)?;
        Ok(Capsule {
            material,
            object_id: self.u64()?,
            ends: [self.f64s()?, self.f64s()?],
            radius: self.f64()?,
        })
    }

    /// `count` a déjà été comparé à la taille du fichier.
    fn list<T>(&mut self, count: usize, item: fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(item(self)?);
        }
        Ok(items)
    }
}

pub fn read(bytes: &[u8]) -> Result<Scene> {
    let mut r = Reader { rest: bytes };
    // La signature et la version d'abord : elles donnent l'erreur la plus utile.
    if !bytes.starts_with(&MAGIC) {
        return Err(DscolError::NotDscol);
    }
    r.bytes(MAGIC.len())?;
    let version = r.u32()?;
    if version != VERSION {
        return Err(DscolError::UnknownVersion(version));
    }
    r.zeros(4)?;
    let hash: [u8; 32] = r.array()?;
    debug_assert_eq!(bytes.len() - r.rest.len(), HASHED_FROM);
    if blake3::hash(r.rest) != hash {
        return Err(DscolError::HashMismatch);
    }

    let materials = r.count(MATERIAL_SIZE)?;
    let meshes = r.count(MESH_MIN_SIZE)?;
    let instances = r.count(INSTANCE_SIZE)?;
    let capsules = r.count(CAPSULE_SIZE)?;
    let scene = Scene {
        materials: r.list(materials, Reader::material)?,
        meshes: r.list(meshes, Reader::mesh)?,
        instances: r.list(instances, Reader::instance)?,
        capsules: r.list(capsules, Reader::capsule)?,
    };
    if !r.rest.is_empty() {
        return Err(DscolError::BadLayout);
    }
    Ok(scene)
}
