//! Erreurs, expliquées en français à l'utilisateur.
use crate::{EepromDefect, SettingProblem, TuningError};
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Échec du lancement ou de la gestion de Betaflight.
#[derive(Debug)]
pub enum LinkError {
    /// Un autre programme occupe un port fixe de Betaflight.
    PortBusy {
        port: u16,
        source: io::Error,
    },
    /// Un jeu encore ouvert utilise déjà ce dossier de drone.
    FolderInUse {
        pid: i32,
    },
    /// Le fichier de réglages est inutilisable. Il n'a pas été modifié.
    Eeprom {
        file: PathBuf,
        defect: EepromDefect,
    },
    /// Betaflight a refusé des lignes de configuration.
    ConfigRejected {
        log: PathBuf,
        lines: Vec<String>,
    },
    /// Betaflight s'est arrêté pendant son démarrage.
    Crashed {
        detail: String,
        log: PathBuf,
    },
    /// Betaflight a rejeté les réglages et les a remis à zéro. Le fichier d'avant est remis.
    SettingsReset {
        reason: String,
    },
    /// Betaflight tourne, mais le port MSP du jeu reste fermé : réglage à réparer.
    MspPortClosed,
    /// Betaflight ne répond sur aucun port.
    NotResponding,
    Cancelled,
    /// Réglages refusés avant tout envoi. Rien n'a changé.
    Tuning(TuningError),
    /// Le fichier de réglages n'est plus celui qui a été lu : le relire. Rien n'a changé.
    SettingsChanged,
    /// Un autre changement ou un lancement est en cours sur ce drone. Rien n'a changé.
    SettingsBusy,
    /// Betaflight a accepté un réglage puis en a gardé un autre. Rien n'a changé.
    SettingNotKept {
        name: String,
        expected: String,
        found: String,
    },
    /// Des réglages requis par la simulation manquent. Rien n'a changé.
    Required(Vec<SettingProblem>),
    Msp(MspError),
    Io {
        what: String,
        source: io::Error,
    },
}

impl LinkError {
    pub(crate) fn io(what: impl Into<String>) -> impl FnOnce(io::Error) -> Self {
        let what = what.into();
        move |source| Self::Io { what, source }
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortBusy { port, source } => write!(
                f,
                "Port {port} déjà utilisé : un autre Betaflight ou simulateur est-il ouvert ? ({source})"
            ),
            Self::FolderInUse { pid } => write!(
                f,
                "Ce drone est déjà utilisé par un jeu ouvert (Betaflight, processus {pid})"
            ),
            Self::Eeprom { file, defect } => write!(
                f,
                "Réglages Betaflight inutilisables ({}) : {defect}. Une version précédente peut être reprise.",
                file.display()
            ),
            Self::ConfigRejected { log, lines } => {
                write!(f, "Betaflight a refusé la configuration")?;
                if let Some(first) = lines.first() {
                    write!(f, " ({} erreurs, la première : {first})", lines.len())?;
                }
                write!(f, ". Voir {}", log.display())
            }
            Self::Crashed { detail, log } => write!(
                f,
                "Betaflight s'est arrêté au démarrage : {detail}. Voir {}",
                log.display()
            ),
            Self::SettingsReset { reason } => write!(
                f,
                "Betaflight ne sait pas lire ces réglages ({reason}). Ils n'ont pas été modifiés ; une version précédente peut être reprise."
            ),
            Self::MspPortClosed => write!(
                f,
                "Betaflight tourne mais le port 5762 reste fermé : MSP n'est pas activé sur UART2"
            ),
            Self::NotResponding => write!(f, "Betaflight ne répond pas"),
            Self::Cancelled => write!(f, "Lancement de Betaflight annulé"),
            Self::Tuning(e) => write!(f, "Réglage refusé : {e}"),
            Self::SettingsChanged => write!(
                f,
                "Les réglages Betaflight ont changé entre-temps : les relire avant d'appliquer"
            ),
            Self::SettingsBusy => write!(
                f,
                "Les réglages de ce drone sont déjà en cours de changement ou de lancement : réessayer ensuite"
            ),
            Self::SettingNotKept {
                name,
                expected,
                found,
            } => write!(
                f,
                "Betaflight a gardé {name} = {found} au lieu de {expected}. Les réglages d'avant sont gardés."
            ),
            Self::Required(problems) => {
                write!(f, "Un réglage empêche le vol")?;
                problems.iter().try_for_each(|p| write!(f, " ; {p}"))
            }
            Self::Msp(e) => write!(f, "{e}"),
            Self::Io { what, source } => write!(f, "{what} : {source}"),
        }
    }
}

impl std::error::Error for LinkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::PortBusy { source, .. } | Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<MspError> for LinkError {
    fn from(e: MspError) -> Self {
        Self::Msp(e)
    }
}

impl From<TuningError> for LinkError {
    fn from(e: TuningError) -> Self {
        Self::Tuning(e)
    }
}

/// Échec d'un échange MSP.
#[derive(Debug)]
pub enum MspError {
    Io(io::Error),
    /// Pas de réponse à temps. Normal pendant une pause : l'horloge de Betaflight est figée.
    Timeout,
    /// Trame abîmée ou réponse trop courte : rien n'en est gardé.
    BadFrame(&'static str),
    /// Betaflight a répondu par une erreur ou ne connaît pas la commande.
    Refused(u16),
    /// La réponse dépasse ce que Betaflight sait garder.
    Truncated,
}

impl fmt::Display for MspError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "Liaison MSP coupée : {e}"),
            Self::Timeout => write!(f, "Betaflight n'a pas répondu à temps en MSP"),
            Self::BadFrame(why) => write!(f, "Réponse MSP abîmée : {why}"),
            Self::Refused(cmd) => write!(f, "Betaflight refuse la commande MSP {cmd}"),
            Self::Truncated => write!(f, "Réponse trop longue, coupée par Betaflight"),
        }
    }
}

impl std::error::Error for MspError {}

impl From<io::Error> for MspError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
