//! Identifiant d'un contenu : `<extension>/<nom>`. Seul endroit où cette règle est écrite.
use std::fmt;

/// Extension des créations de la machine.
pub const LOCAL: &str = "local";
const MAX_PART: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdError {
    /// Partie vide, trop longue ou mal écrite.
    Part(String),
    /// Pas exactement une extension et un nom.
    Shape(String),
    /// `local` ne peut pas nommer une extension.
    Reserved,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Part(p) => write!(
                f,
                "« {p} » : 1 à {MAX_PART} caractères attendus parmi a-z, 0-9, « - », « _ » et « . », \
                 en commençant par une lettre ou un chiffre"
            ),
            Self::Shape(t) => write!(f, "« {t} » : <extension>/<nom> attendu"),
            Self::Reserved => write!(f, "« {LOCAL} » est réservé aux créations de cette machine"),
        }
    }
}

impl std::error::Error for IdError {}

/// Identifiant complet et bien écrit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentId(String);

impl ContentId {
    pub fn new(full: &str) -> Result<Self, IdError> {
        match full.split_once('/') {
            Some((extension, name)) if !name.contains('/') => {
                check_part(extension)?;
                check_part(name)?;
                Ok(Self(full.into()))
            }
            _ => Err(IdError::Shape(full.into())),
        }
    }

    /// Sans `/` : contenu de `extension`. Avec : identifiant complet.
    pub fn resolve(text: &str, extension: &str) -> Result<Self, IdError> {
        if text.contains('/') {
            return Self::new(text);
        }
        Self::new(&format!("{extension}/{text}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn extension(&self) -> &str {
        self.parts().0
    }

    pub fn name(&self) -> &str {
        self.parts().1
    }

    fn parts(&self) -> (&str, &str) {
        self.0.split_once('/').expect("contrôlé à la création")
    }
}

impl fmt::Display for ContentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Une partie seule : extension ou nom court.
pub fn check_part(text: &str) -> Result<(), IdError> {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let allowed = |b: u8| plain(b) || matches!(b, b'-' | b'_' | b'.');
    // Première lettre imposée : « .. » serait un nom de dossier dangereux.
    if text.len() <= MAX_PART && text.bytes().next().is_some_and(plain) && text.bytes().all(allowed)
    {
        return Ok(());
    }
    Err(IdError::Part(text.into()))
}

/// Comme [`check_part`], et refuse [`LOCAL`].
pub fn check_extension(text: &str) -> Result<(), IdError> {
    if text == LOCAL {
        return Err(IdError::Reserved);
    }
    check_part(text)
}
