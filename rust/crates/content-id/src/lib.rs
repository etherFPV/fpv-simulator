//! Identifiant d'un contenu : `<extension>/<nom>`, et textes montrés aux joueurs. Seul endroit où
//! ces règles sont écrites.
use std::fmt;
use std::io::{self, ErrorKind};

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
                "« {} » : 1 à {MAX_PART} caractères attendus parmi a-z, 0-9, « - », « _ » et « . », \
                 en commençant par une lettre ou un chiffre",
                excerpt(p, MAX_PART)
            ),
            Self::Shape(t) => {
                let t = excerpt(t, 2 * MAX_PART);
                write!(f, "« {t} » : <extension>/<nom> attendu")
            }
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

/// Texte d'une ligne, de `max` caractères au plus, tous affichables.
pub fn is_line(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(hidden)
}

/// Début d'une phrase d'erreur, sans caractère caché : elle cite souvent un fichier écrit par un
/// inconnu, dont une ligne peut être immense.
pub fn excerpt(text: impl fmt::Display, max: usize) -> String {
    visible(&text.to_string()).chars().take(max).collect()
}

/// Erreur du système en une phrase française, avec son numéro, qui suffit pour en retrouver le détail.
pub fn system(e: &io::Error) -> String {
    let what = match e.kind() {
        ErrorKind::NotFound => "fichier ou dossier absent",
        ErrorKind::PermissionDenied => "accès refusé",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "plus de place sur le disque",
        ErrorKind::ReadOnlyFilesystem => "disque en lecture seule",
        ErrorKind::AlreadyExists => "ce nom est déjà pris",
        ErrorKind::IsADirectory => "c'est un dossier, pas un fichier",
        ErrorKind::NotADirectory => "ce n'est pas un dossier",
        ErrorKind::ResourceBusy => "utilisé par un autre programme",
        ErrorKind::InvalidData => "contenu illisible",
        ErrorKind::UnexpectedEof => "fichier coupé",
        // Écrite par nous.
        ErrorKind::Other if e.raw_os_error().is_none() => return e.to_string(),
        _ => "le système refuse",
    };
    match e.raw_os_error() {
        Some(code) => format!("{what} (erreur système {code})"),
        None => what.into(),
    }
}

/// Remplace chaque caractère caché, sauf la fin de ligne, par son numéro.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if hidden(c) && c != '\n' {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Caractère de contrôle, invisible, ou qui change le sens de lecture (Unicode :
/// `Default_Ignorable_Code_Point`, séparateurs de ligne et annotations).
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}'
            | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}
