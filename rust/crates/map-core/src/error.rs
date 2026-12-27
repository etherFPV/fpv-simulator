use std::fmt;

/// Code stable, lu par les programmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidOp,
    EngineMismatch,
    IdCollision,
    TooDense,
    LimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    pub code: Code,
    /// Endroit du document, par exemple `course.elements[2].width_m`.
    pub path: String,
    pub message: String,
}

impl MapError {
    pub(crate) fn new(code: Code, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidOp => "INVALID_OP",
            Self::EngineMismatch => "ENGINE_MISMATCH",
            Self::IdCollision => "ID_COLLISION",
            Self::TooDense => "TOO_DENSE",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
        })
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
