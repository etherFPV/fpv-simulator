use crate::{Code, MapError};
use std::collections::BTreeMap;

/// Clé textuelle de chaque objet, par identifiant entier.
pub type Objects = BTreeMap<u64, String>;

/// 64 premiers bits de BLAKE3 : l'identifiant d'un objet ne dépend pas des autres.
pub fn object_id(key: &str) -> u64 {
    let hash = blake3::hash(key.as_bytes());
    let mut first = [0; 8];
    first.copy_from_slice(&hash.as_bytes()[..8]);
    u64::from_be_bytes(first)
}

pub fn register(objects: &mut Objects, id: u64, key: String) -> Result<u64, MapError> {
    // Zéro désigne le sol plat du noyau de vol.
    let taken = if id == 0 {
        Some("le sol")
    } else {
        objects.get(&id).map(String::as_str)
    };
    if let Some(other) = taken {
        let message = format!("a le même identifiant que {other} : renommer l'un des deux");
        return Err(MapError::new(Code::IdCollision, key, message));
    }
    objects.insert(id, key);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_or_reserved_identifier_is_refused() {
        let mut objects = Objects::new();
        register(&mut objects, 7, "a".into()).unwrap();
        for (id, key) in [(7, "b"), (0, "c")] {
            let e = register(&mut objects, id, key.into()).unwrap_err();
            assert_eq!((e.code, e.path.as_str()), (Code::IdCollision, key));
        }
        assert_eq!(objects.len(), 1);
    }
}
