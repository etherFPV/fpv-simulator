//! Drones composés : pièces, révisions, rapport, fichiers du jeu et vol automatique. Sert à la
//! commande `drone-hangar` et au jeu.
mod built;
pub mod catalog;
pub mod flight;
pub mod shape;
pub mod workspace;

use std::fmt;

/// Raison d'un échec.
#[derive(Debug)]
pub enum Refusal {
    /// Commande mal écrite, code 2.
    Usage(String),
    /// Code 1.
    Refused(String),
    /// Code 1, avec un code stable pour les programmes.
    Coded {
        code: &'static str,
        path: String,
        message: String,
    },
}

impl Refusal {
    pub fn coded(code: &'static str, path: &str, message: impl Into<String>) -> Self {
        Self::Coded {
            code,
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Usage(m) | Self::Refused(m) | Self::Coded { message: m, .. }) = self;
        f.write_str(m)
    }
}

impl From<doc_store::StoreError> for Refusal {
    fn from(e: doc_store::StoreError) -> Self {
        use doc_store::StoreError as E;
        let code = match e {
            E::BadId(_) | E::Exists(_) => "INVALID_OP",
            E::NotFound(_) => "NOT_FOUND",
            E::Conflict { .. } => "REV_CONFLICT",
            E::Busy => "BUSY",
            E::Unsafe(_) | E::Published(_) => "UNSAFE_FOLDER",
            E::Io(..) => "IO",
        };
        Self::coded(code, "", e.to_string())
    }
}

macro_rules! refused_from {
    ($($error:ty),*) => {$(
        impl From<$error> for Refusal {
            fn from(e: $error) -> Self {
                Self::Refused(e.to_string())
            }
        }
    )*};
}
refused_from!(
    drone_calc::CalcError,
    drone_spec::SpecError,
    serde_json::Error
);
