//! Clés publiques et signatures. Aucune clé privée ici : on signe avec `openssl`, voir
//! `scripts/signer-extension.sh`.
use crate::InstallError;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

/// Taille d'une signature ed25519.
pub(crate) const SIGNATURE_LEN: usize = 64;
/// Ainsi, une signature faite pour autre chose ne vaut rien ici.
const DOMAIN: &[u8] = b"drone-extension/1\0";

/// Clés que le jeu connaît.
#[derive(Clone, Debug, Default)]
pub struct Keys(Vec<Key>);

#[derive(Clone, Debug)]
struct Key {
    name: String,
    public: VerifyingKey,
    revoked: bool,
}

/// Octets à signer pour ce manifeste, qui contient l'empreinte de tous les fichiers.
pub fn message(manifest: &[u8]) -> Vec<u8> {
    [DOMAIN, manifest].concat()
}

impl Keys {
    /// Clés données à la compilation par `DRONE_CLES_PUBLIQUES`. Vide sans elle.
    pub fn built_in() -> Result<Self, InstallError> {
        Self::from_toml(include_str!(concat!(env!("OUT_DIR"), "/cles.toml")))
    }

    pub fn from_toml(text: &str) -> Result<Self, InstallError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Listed {
            #[serde(default)]
            key: Vec<One>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct One {
            name: String,
            /// 64 chiffres hexadécimaux.
            public: String,
            #[serde(default)]
            revoked: bool,
        }
        let bad = |why: String| InstallError::Untrusted(format!("liste des clés : {why}"));
        let listed: Listed = toml::from_str(text).map_err(|e| bad(e.to_string()))?;
        let keys = listed.key.into_iter().map(|k| {
            // Même forme qu'une empreinte : 32 octets en hexadécimal.
            let bytes = blake3::Hash::from_hex(&k.public).map_err(|e| e.to_string());
            let public = bytes
                .and_then(|b| VerifyingKey::from_bytes(b.as_bytes()).map_err(|e| e.to_string()));
            Ok(Key {
                public: public.map_err(|e| bad(format!("{} : {e}", k.name)))?,
                name: k.name,
                revoked: k.revoked,
            })
        });
        keys.collect::<Result<_, _>>().map(Self)
    }

    /// Réussit si une clé connue et non révoquée a signé ce manifeste.
    pub(crate) fn check(&self, manifest: &[u8], signature: &[u8]) -> Result<(), InstallError> {
        if self.0.is_empty() {
            let why = "ce jeu a été compilé sans clé, il n'accepte aucune extension signée";
            return Err(InstallError::Untrusted(why.into()));
        }
        let bytes: &[u8; SIGNATURE_LEN] = signature
            .try_into()
            .map_err(|_| InstallError::Untrusted(format!("{SIGNATURE_LEN} octets attendus")))?;
        let signature = Signature::from_bytes(bytes);
        let message = message(manifest);
        let signer = |k: &&Key| k.public.verify_strict(&message, &signature).is_ok();
        match self.0.iter().find(signer) {
            Some(k) if k.revoked => {
                let why = format!("la clé « {} » n'est plus valable", k.name);
                Err(InstallError::Untrusted(why))
            }
            Some(_) => Ok(()),
            None => {
                let why = "fausse, ou faite avec une clé que ce jeu ne connaît pas";
                Err(InstallError::Untrusted(why.into()))
            }
        }
    }
}
