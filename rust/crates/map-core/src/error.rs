use std::fmt;

/// Code stable, lu par les programmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidOp,
    EngineMismatch,
    IdCollision,
    TooDense,
    LimitExceeded,
    /// Élément verrouillé.
    Locked,
    /// Élément, couche ou retouche absents.
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    pub code: Code,
    /// Endroit du document, par exemple `course.elements[2].width_m`.
    pub path: String,
    pub message: String,
    /// Valeurs permises, quand elles se disent en peu de mots.
    pub allowed: Option<String>,
}

impl MapError {
    pub(crate) fn new(code: Code, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
            message: message.into(),
            allowed: None,
        }
    }

    pub(crate) fn allowing(self, allowed: impl Into<String>) -> Self {
        Self {
            allowed: Some(allowed.into()),
            ..self
        }
    }
}

impl Code {
    pub fn name(self) -> &'static str {
        match self {
            Self::InvalidOp => "INVALID_OP",
            Self::EngineMismatch => "ENGINE_MISMATCH",
            Self::IdCollision => "ID_COLLISION",
            Self::TooDense => "TOO_DENSE",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
            Self::Locked => "LOCKED",
            Self::NotFound => "NOT_FOUND",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : ", self.code)?;
        if !self.path.is_empty() {
            write!(f, "{} ", self.path)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for MapError {}
