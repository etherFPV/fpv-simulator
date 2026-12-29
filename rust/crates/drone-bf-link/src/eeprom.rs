//! Fichier de réglages de Betaflight : contrôle et versions gardées.
//!
//! Betaflight remet tout à zéro sans prévenir si son fichier est abîmé. On refuse donc de le
//! lancer dans ce cas. Le fichier de l'utilisateur n'est remplacé que par `restore`.
use crate::LinkError;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Nombre de versions gardées.
pub const KEPT_VERSIONS: usize = 20;

const SIZE: usize = 32_768;
/// Version du format écrite par Betaflight 2026.12.2.
const FORMAT_VERSION: u8 = 178;
const MAGIC: u8 = 0xBE;

/// Pourquoi un fichier de réglages est inutilisable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EepromDefect {
    Size(usize),
    Corrupt,
    /// Écrit par une autre version de Betaflight.
    OtherVersion(u8),
}

impl fmt::Display for EepromDefect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(n) => write!(f, "taille de {n} octets au lieu de {SIZE}"),
            Self::Corrupt => write!(f, "contenu abîmé"),
            Self::OtherVersion(v) => {
                write!(f, "format {v}, d'une autre version de Betaflight")
            }
        }
    }
}

/// Pourquoi une version a été gardée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionReason {
    /// Changée hors du jeu, vue à un lancement ou à un arrêt.
    Seen,
    Tuning,
    Repair,
    Restore,
    /// Réglages d'origine du drone.
    Reset,
    /// Reçus du drone dont celui-ci est la copie.
    Copied,
    /// Enregistrée par le logiciel Betaflight, session ouverte.
    Configurator,
}

/// Ce que Betaflight laisse de ses réglages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// Rien d'enregistré.
    Unchanged,
    /// Enregistré ; une version de plus, si le contenu change.
    Kept,
    /// Coupé pendant l'écriture : la dernière version est remise.
    Restored,
}

impl VersionReason {
    const NAMES: [(Self, &str); 7] = [
        (Self::Seen, "vu"),
        (Self::Tuning, "reglage"),
        (Self::Repair, "reparation"),
        (Self::Restore, "reprise"),
        (Self::Reset, "origine"),
        (Self::Copied, "copie"),
        (Self::Configurator, "logiciel"),
    ];
}

/// Empreintes du préréglage qui a créé `eeprom.bin`, puis du fichier créé, une par ligne.
const PRESET: &str = "prereglage.txt";

/// Empreinte du matériel que le pilote avait en réglant Betaflight.
const HARDWARE: &str = "materiel.txt";

/// Les réglages d'un drone sont-ils faits pour lui ?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prepared {
    /// Aucun réglage : Betaflight n'a jamais tourné pour ce drone.
    Never,
    Ready,
    /// Des pièces ont changé depuis que les réglages ont été vus.
    HardwareChanged,
    /// Fichier abîmé ou d'une autre version : le vol sera refusé.
    Damaged,
    /// Rien ne dit avec quelles pièces ces réglages ont été faits.
    Unknown,
}

/// Début du petit fichier d'une version. Une ligne ignorée par Betaflight, avant `diff all`.
const NOTE: &str = "# drone-simul ";

/// Une version gardée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EepromVersion {
    pub number: u32,
    pub path: PathBuf,
    /// Date (secondes Unix) et raison. `None` : version d'avant cette note.
    pub note: Option<(u64, VersionReason)>,
}

/// Réglages d'un drone : `eeprom.bin` et le dossier `versions`.
#[derive(Clone, Debug)]
pub struct EepromStore {
    workdir: PathBuf,
}

/// CRC-16/CCITT, départ 0xFFFF.
fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |crc, b| {
        (0..8).fold(crc ^ (u16::from(*b) << 8), |c, _| {
            (c << 1) ^ if c & 0x8000 != 0 { 0x1021 } else { 0 }
        })
    })
}

/// Format : version, marque 0xBE, enregistrements précédés de leur taille, taille nulle, puis
/// CRC inversé, gros-boutiste. Le reste du fichier n'est pas lu.
pub(crate) fn verify(bytes: &[u8]) -> Result<(), EepromDefect> {
    const RECORD_HEADER: usize = 6;
    if bytes.len() != SIZE {
        return Err(EepromDefect::Size(bytes.len()));
    }
    if bytes[1] != MAGIC {
        return Err(EepromDefect::Corrupt);
    }
    let mut at = 2;
    loop {
        let Some(&[low, high, crc_high, crc_low]) = bytes[at..].first_chunk() else {
            return Err(EepromDefect::Corrupt);
        };
        let size = usize::from(u16::from_le_bytes([low, high]));
        if size == 0 {
            let stored = !u16::from_be_bytes([crc_high, crc_low]);
            if stored != crc16(&bytes[..at + 2]) {
                return Err(EepromDefect::Corrupt);
            }
            break;
        }
        at += size;
        if size < RECORD_HEADER || at >= SIZE {
            return Err(EepromDefect::Corrupt);
        }
    }
    if bytes[0] != FORMAT_VERSION {
        return Err(EepromDefect::OtherVersion(bytes[0]));
    }
    Ok(())
}

/// Écrit à côté puis renomme : jamais de fichier à moitié écrit.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), LinkError> {
    let temporary = path.with_extension("tmp");
    let write = || {
        let mut f = fs::File::create(&temporary)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&temporary, path)
    };
    write().map_err(LinkError::io(format!("Écriture de {}", path.display())))
}

fn read(path: &Path) -> Result<Vec<u8>, LinkError> {
    fs::read(path).map_err(LinkError::io(format!("Lecture de {}", path.display())))
}

/// Début de l'empreinte blake3, écrit dans le nom de chaque version.
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..16].to_owned()
}

impl EepromStore {
    pub fn new(workdir: &Path) -> Self {
        Self {
            workdir: workdir.to_owned(),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.workdir.join("eeprom.bin")
    }

    fn defect(&self, defect: EepromDefect) -> LinkError {
        LinkError::Eeprom {
            file: self.file(),
            defect,
        }
    }

    /// Contenu du fichier de réglages, s'il est utilisable.
    pub(crate) fn read_valid(&self) -> Result<Vec<u8>, LinkError> {
        let bytes = read(&self.file())?;
        verify(&bytes).map_err(|d| self.defect(d))?;
        Ok(bytes)
    }

    /// Le fichier de réglages est-il utilisable ? Betaflight arrêté.
    pub fn check(&self) -> Result<(), LinkError> {
        self.read_valid().map(drop)
    }

    /// Versions gardées, de la plus récente à la plus ancienne.
    pub fn versions(&self) -> Result<Vec<EepromVersion>, LinkError> {
        let dir = self.workdir.join("versions");
        let mut found = Vec::new();
        if dir.exists() {
            let failed = "Lecture des versions de réglages";
            for entry in fs::read_dir(dir).map_err(LinkError::io(failed))? {
                let path = entry.map_err(LinkError::io(failed))?.path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let number = name.strip_suffix(".bin").and_then(|n| n.split_once('-'));
                if let Some(number) = number.and_then(|(n, _)| n.parse().ok()) {
                    let text = fs::read_to_string(path.with_extension("txt"));
                    let note = text.ok().and_then(|t| parse_note(&t));
                    found.push(EepromVersion { number, path, note });
                }
            }
        }
        // Réglages écrits par le jeu lui-même : ils ne viennent pas d'ailleurs.
        let prints = fs::read_to_string(self.workdir.join(PRESET)).unwrap_or_default();
        let made = prints.split_once('\n').map(|(_, made)| made);
        for v in &mut found {
            let original = made.is_some() && v.fingerprint() == made;
            if let Some((_, why @ VersionReason::Seen)) = &mut v.note
                && original
            {
                *why = VersionReason::Reset;
            }
        }
        found.sort_by_key(|v| std::cmp::Reverse(v.number));
        Ok(found)
    }

    /// Garde une copie du fichier actuel, sauf s'il est identique à la dernière. Refuse un
    /// fichier abîmé.
    pub fn record(&self) -> Result<(), LinkError> {
        self.record_as(VersionReason::Seen, None)
    }

    /// Comme [`Self::record`], avec la raison et, s'il est connu, le texte `diff all`.
    pub(crate) fn record_as(
        &self,
        reason: VersionReason,
        text: Option<&str>,
    ) -> Result<(), LinkError> {
        let bytes = self.read_valid()?;
        let versions = self.versions()?;
        let print = fingerprint(&bytes);
        let last = versions.first();
        if last.is_some_and(|v| v.fingerprint() == Some(&print)) {
            return Ok(());
        }
        let number = last.map_or(1, |v| v.number + 1);
        let dir = self.workdir.join("versions");
        fs::create_dir_all(&dir).map_err(LinkError::io("Dossier des versions"))?;
        let path = dir.join(format!("{number:06}-{print}.bin"));
        write_atomic(&path, &bytes)?;
        let date = SystemTime::now().duration_since(UNIX_EPOCH);
        let note = (date.map_or(0, |d| d.as_secs()), reason);
        write_text(&path, Some(note), text.unwrap_or(""))?;
        for old in versions.iter().skip(KEPT_VERSIONS - 1) {
            let _ = fs::remove_file(&old.path);
            let _ = fs::remove_file(old.path.with_extension("txt"));
        }
        Ok(())
    }

    /// Betaflight vient de s'arrêter : garde ce qu'il a enregistré, fait sur ce matériel. Un fichier
    /// laissé à moitié écrit est mis à part, et la dernière version utilisable reprend sa place.
    /// `written` : le pilote a enregistré, même à l'identique ; ce matériel est donc contrôlé.
    pub(crate) fn settle(&self, hardware: &str, written: bool) -> Result<Saved, LinkError> {
        let _lock = self.lock()?;
        let versions = self.versions()?;
        let bytes = match self.read_valid() {
            Ok(bytes) => bytes,
            Err(broken) => {
                let last = versions.iter().find_map(|v| self.load(v).ok());
                let last = last.ok_or(broken)?;
                self.keep_current()?;
                write_atomic(&self.file(), &last)?;
                return Ok(Saved::Restored);
            }
        };
        let last = versions.first().and_then(EepromVersion::fingerprint);
        if !written && last == Some(&*fingerprint(&bytes)) {
            return Ok(Saved::Unchanged);
        }
        self.record_as(VersionReason::Configurator, None)?;
        self.note_hardware(hardware)?;
        Ok(Saved::Kept)
    }

    /// Ajoute à la dernière version le texte lisible de ses réglages (`diff all`).
    pub fn record_text(&self, text: &str) -> Result<(), LinkError> {
        match self.versions()?.first() {
            Some(last) => write_text(&last.path, last.note, text),
            None => Ok(()),
        }
    }

    /// Contenu d'une version, s'il est utilisable.
    pub(crate) fn load(&self, version: &EepromVersion) -> Result<Vec<u8>, LinkError> {
        let bytes = read(&version.path)?;
        verify(&bytes).map_err(|d| self.defect(d))?;
        if version.fingerprint() != Some(&fingerprint(&bytes)) {
            return Err(self.defect(EepromDefect::Corrupt));
        }
        Ok(bytes)
    }

    /// Reprend une version, sur demande de l'utilisateur, Betaflight arrêté. Le fichier remplacé
    /// est gardé : parmi les versions, ou sous `eeprom-abimee.bin`.
    ///
    /// Une erreur : rien n'a changé. `Some` : c'est repris, mais pas noté parmi les versions ; un
    /// simple avertissement.
    pub fn restore(&self, version: &EepromVersion) -> Result<Option<LinkError>, LinkError> {
        let _lock = self.lock()?;
        let bytes = self.load(version)?;
        self.keep_current()?;
        write_atomic(&self.file(), &bytes)?;
        Ok(self.record_as(VersionReason::Restore, None).err())
    }

    /// Avant un remplacement : garde le fichier actuel parmi les versions, ou à part s'il est
    /// abîmé. Une erreur : ne rien remplacer.
    pub(crate) fn keep_current(&self) -> Result<(), LinkError> {
        match self.record() {
            Err(LinkError::Eeprom { .. }) => {
                let aside = self.workdir.join("eeprom-abimee.bin");
                write_atomic(&aside, &read(&self.file())?)
            }
            Err(e) if self.file().exists() => Err(e),
            _ => Ok(()),
        }
    }

    /// Premier fichier, fait par Betaflight avec `preset`.
    pub(crate) fn create(&self, preset: &str, first: &[u8]) -> Result<(), LinkError> {
        let prints = [preset.as_bytes(), first].map(fingerprint).join("\n");
        // En premier : après une coupure, `eeprom.bin` manque et sera refait.
        write_atomic(&self.workdir.join(PRESET), prints.as_bytes())?;
        self.write(first)
    }

    /// À appeler avant un lancement avec `preset`. S'il a changé et que le pilote n'a touché à
    /// rien, ou si `restore` le demande, les réglages seront refaits ; les anciens restent parmi
    /// les versions. Vrai : le préréglage a changé, mais les réglages du pilote sont gardés, ou
    /// d'origine inconnue.
    pub fn follow_preset(&self, preset: &str, restore: bool) -> Result<bool, LinkError> {
        if !self.file().exists() {
            return Ok(false);
        }
        let _lock = self.lock()?;
        let prints = fs::read_to_string(self.workdir.join(PRESET)).unwrap_or_default();
        let (made_from, made) = prints.split_once('\n').unwrap_or_default();
        if !restore {
            if made_from == fingerprint(preset.as_bytes()) {
                return Ok(false);
            }
            if made != fingerprint(&read(&self.file())?) {
                return Ok(true);
            }
        }
        self.keep_current()?;
        fs::remove_file(self.file()).map_err(LinkError::io("Anciens réglages"))?;
        Ok(false)
    }

    /// `hardware` : empreinte du drone tel qu'il est monté. `None` : il ne se démonte pas.
    pub fn prepared(&self, hardware: Option<&str>) -> Prepared {
        if !self.file().exists() {
            return Prepared::Never;
        }
        if self.check().is_err() {
            return Prepared::Damaged;
        }
        let Some(hardware) = hardware else {
            return Prepared::Ready;
        };
        match fs::read_to_string(self.workdir.join(HARDWARE)) {
            Ok(seen) if seen == hardware => Prepared::Ready,
            Ok(_) => Prepared::HardwareChanged,
            Err(_) => Prepared::Unknown,
        }
    }

    /// Le pilote a ce matériel et ces réglages sous les yeux.
    pub fn note_hardware(&self, hardware: &str) -> Result<(), LinkError> {
        write_atomic(&self.workdir.join(HARDWARE), hardware.as_bytes())
    }

    /// Avant un vol : note le matériel des réglages qu'il va créer. Voler ne contrôle rien, donc
    /// des réglages déjà là gardent leur note, ou son absence.
    pub fn note_first_hardware(&self, hardware: &str) -> Result<(), LinkError> {
        if self.file().exists() {
            return Ok(());
        }
        fs::create_dir_all(&self.workdir).map_err(LinkError::io("Dossier des réglages"))?;
        self.note_hardware(hardware)
    }

    /// Reçoit les réglages de `from`, pour la copie d'un drone. Faux : le pilote n'a rien réglé
    /// sur `from`, ou ce drone a déjà les siens, jamais remplacés.
    pub fn adopt(&self, from: &Self) -> Result<bool, LinkError> {
        if self.file().exists() || !from.file().exists() {
            return Ok(false);
        }
        let bytes = from.read_valid()?;
        let prints = fs::read_to_string(from.workdir.join(PRESET)).unwrap_or_default();
        if prints.split_once('\n').map(|(_, made)| made) == Some(&fingerprint(&bytes)) {
            // Fichier d'origine : ce drone a mieux, les gains calculés pour ses pièces.
            return Ok(false);
        }
        fs::create_dir_all(&self.workdir).map_err(LinkError::io("Dossier des réglages"))?;
        let _lock = self.lock()?;
        // En premier : une coupure laisse un drone sans réglages, jamais dit prêt à tort.
        // Sans note, ces réglages viennent quand même d'un autre drone.
        let seen = fs::read_to_string(from.workdir.join(HARDWARE));
        self.note_hardware(&seen.unwrap_or_default())?;
        self.write(&bytes)?;
        self.record_as(VersionReason::Copied, None)?;
        Ok(true)
    }

    pub(crate) fn write(&self, bytes: &[u8]) -> Result<(), LinkError> {
        write_atomic(&self.file(), bytes)
    }

    /// Remplace le fichier s'il contient encore `before` : un autre programme a pu l'écrire.
    pub(crate) fn replace(&self, before: &[u8], bytes: &[u8]) -> Result<(), LinkError> {
        if read(&self.file())? != before {
            return Err(LinkError::SettingsChanged);
        }
        write_atomic(&self.file(), bytes)
    }

    /// Un seul changement ou lancement à la fois sur ce drone, tous jeux confondus. Le système
    /// rend le verrou même si le jeu est tué.
    pub(crate) fn lock(&self) -> Result<fs::File, LinkError> {
        let failed = "Verrou des réglages";
        let file = fs::File::create(self.workdir.join("reglages.verrou"));
        let file = file.map_err(LinkError::io(failed))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(fs::TryLockError::WouldBlock) => Err(LinkError::SettingsBusy),
            Err(fs::TryLockError::Error(e)) => Err(LinkError::io(failed)(e)),
        }
    }
}

fn write_text(
    version: &Path,
    note: Option<(u64, VersionReason)>,
    text: &str,
) -> Result<(), LinkError> {
    let head = note.map_or(String::new(), |(date, reason)| {
        let name = VersionReason::NAMES.iter().find(|(r, _)| *r == reason);
        format!("{NOTE}{date} {}\n", name.map_or("", |(_, n)| n))
    });
    write_atomic(&version.with_extension("txt"), (head + text).as_bytes())
}

fn parse_note(text: &str) -> Option<(u64, VersionReason)> {
    let (date, name) = text.lines().next()?.strip_prefix(NOTE)?.split_once(' ')?;
    let reason = VersionReason::NAMES.iter().find(|(_, n)| *n == name)?.0;
    Some((date.parse().ok()?, reason))
}

impl EepromVersion {
    fn fingerprint(&self) -> Option<&str> {
        self.path
            .file_stem()?
            .to_str()?
            .split_once('-')
            .map(|(_, print)| print)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fichier valide, avec un seul enregistrement contenant `value`.
    fn sample(value: u8) -> Vec<u8> {
        let mut b = vec![FORMAT_VERSION, MAGIC];
        b.extend([7, 0, 1, 0, 0, 0, value]);
        b.extend([0, 0]);
        b.extend((!crc16(&b)).to_be_bytes());
        b.resize(SIZE, 0);
        b
    }

    fn store(name: &str) -> EepromStore {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tmp/bf-link");
        let dir = Path::new(root).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        EepromStore::new(&dir)
    }

    #[test]
    fn crc_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn any_damage_is_detected() {
        let good = sample(5);
        assert_eq!(verify(&good), Ok(()));
        // Le quatorzième octet et les suivants ne sont pas lus par Betaflight.
        for i in 1..13 {
            let mut bad = good.clone();
            bad[i] ^= 0x04;
            assert_eq!(verify(&bad), Err(EepromDefect::Corrupt), "octet {i}");
        }
        assert_eq!(verify(&good[..100]), Err(EepromDefect::Size(100)));
        assert_eq!(verify(&vec![0; SIZE]), Err(EepromDefect::Corrupt));
        assert_eq!(verify(&vec![0xFF; SIZE]), Err(EepromDefect::Corrupt));
        // Enregistrements jusqu'au bout, sans fin.
        let endless: Vec<u8> = [2u8, MAGIC]
            .into_iter()
            .chain([6, 0].repeat(SIZE))
            .take(SIZE)
            .collect();
        assert_eq!(verify(&endless), Err(EepromDefect::Corrupt));
    }

    #[test]
    fn another_format_version_is_named() {
        let mut b = sample(5);
        b[0] = 170;
        let crc = !crc16(&b[..11]);
        b[11..13].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(verify(&b), Err(EepromDefect::OtherVersion(170)));
    }

    #[test]
    fn keeps_the_last_twenty_different_versions() {
        let s = store("versions");
        for i in 0..25 {
            fs::write(s.file(), sample(i)).unwrap();
            s.record().unwrap();
            s.record().unwrap();
        }
        let v = s.versions().unwrap();
        assert_eq!(v.len(), KEPT_VERSIONS);
        assert_eq!((v[0].number, v[19].number), (25, 6));
        assert_eq!(fs::read(&v[0].path).unwrap(), sample(24));
    }

    #[test]
    fn damaged_file_is_never_recorded_and_can_be_restored() {
        let s = store("restore");
        fs::write(s.file(), sample(1)).unwrap();
        s.record().unwrap();
        fs::write(s.file(), b"abime").unwrap();
        assert!(matches!(s.check(), Err(LinkError::Eeprom { .. })));
        assert!(s.record().is_err());
        assert_eq!(fs::read(s.file()).unwrap(), b"abime");

        let v = s.versions().unwrap();
        s.restore(&v[0]).unwrap();
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));

        // Une version abîmée à son tour est refusée, sans toucher au fichier.
        fs::write(&v[0].path, sample(2)).unwrap();
        assert!(s.restore(&v[0]).is_err());
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));
    }

    #[test]
    fn a_save_from_the_betaflight_app_is_kept_with_its_hardware() {
        let s = store("logiciel");
        fs::write(s.file(), sample(1)).unwrap();
        s.note_hardware("avant").unwrap();
        s.record().unwrap();
        // « Redémarrer » sans enregistrer ne contrôle rien.
        assert_eq!(s.settle("apres", false).unwrap(), Saved::Unchanged);
        assert_eq!(s.prepared(Some("apres")), Prepared::HardwareChanged);
        // Enregistrer à l'identique : contrôlé, sans version de plus.
        assert_eq!(s.settle("apres", true).unwrap(), Saved::Kept);
        assert_eq!(s.prepared(Some("apres")), Prepared::Ready);
        assert_eq!(s.versions().unwrap().len(), 1);
        s.note_hardware("avant").unwrap();
        fs::write(s.file(), sample(2)).unwrap();
        assert_eq!(s.settle("apres", false).unwrap(), Saved::Kept);
        assert_eq!(s.prepared(Some("apres")), Prepared::Ready);
        let v = s.versions().unwrap();
        assert_eq!(
            (v.len(), v[0].note.unwrap().1),
            (2, VersionReason::Configurator)
        );
    }

    #[test]
    fn a_save_cut_short_gives_back_the_last_good_version() {
        let s = store("coupure");
        for i in 1..=2 {
            fs::write(s.file(), sample(i)).unwrap();
            s.record().unwrap();
        }
        // La plus récente est abîmée aussi : la précédente sert.
        fs::write(&s.versions().unwrap()[0].path, b"abime").unwrap();
        fs::write(s.file(), &sample(3)[..5]).unwrap();
        assert_eq!(s.settle("x", true).unwrap(), Saved::Restored);
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));
        // Sans version utilisable, le fichier reste, et c'est dit.
        for v in s.versions().unwrap() {
            fs::remove_file(v.path).unwrap();
        }
        fs::write(s.file(), b"abime").unwrap();
        assert!(matches!(s.settle("x", true), Err(LinkError::Eeprom { .. })));
        assert_eq!(fs::read(s.file()).unwrap(), b"abime");
    }

    /// Les réglages du jeu ne viennent pas d'ailleurs, même notés avant qu'on le sache.
    #[test]
    fn the_first_version_is_the_original_one() {
        let s = store("origine");
        s.create("a", &sample(1)).unwrap();
        s.record().unwrap();
        fs::write(s.file(), sample(2)).unwrap();
        s.record().unwrap();
        let why = s.versions().unwrap().into_iter().map(|v| v.note.unwrap().1);
        assert_eq!(
            why.collect::<Vec<_>>(),
            [VersionReason::Seen, VersionReason::Reset]
        );
    }

    /// Un préréglage qui change refait ses réglages, jamais ceux du pilote.
    #[test]
    fn a_new_preset_replaces_only_untouched_settings() {
        let s = store("prereglage");
        assert!(!s.follow_preset("a", false).unwrap());
        s.create("a", &sample(1)).unwrap();
        assert!(!s.follow_preset("a", false).unwrap());
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));
        assert!(!s.follow_preset("b", false).unwrap());
        assert!(!s.file().exists());
        assert_eq!(s.versions().unwrap().len(), 1);

        s.create("b", &sample(2)).unwrap();
        fs::write(s.file(), sample(3)).unwrap();
        assert!(!s.follow_preset("b", false).unwrap());
        assert!(s.follow_preset("c", false).unwrap());
        assert_eq!(fs::read(s.file()).unwrap(), sample(3));
        // Dossier d'avant ces empreintes : rien ne dit qui a fait ces réglages.
        fs::remove_file(s.workdir.join(PRESET)).unwrap();
        assert!(s.follow_preset("c", false).unwrap());
        assert_eq!(fs::read(s.file()).unwrap(), sample(3));

        assert!(!s.follow_preset("c", true).unwrap());
        assert!(!s.file().exists());
        let last = &s.versions().unwrap()[0];
        assert_eq!(fs::read(&last.path).unwrap(), sample(3));
        // Même abîmé, il est gardé.
        fs::write(s.file(), b"abime").unwrap();
        s.follow_preset("c", true).unwrap();
        assert!(!s.file().exists());
        assert_eq!(
            fs::read(s.workdir.join("eeprom-abimee.bin")).unwrap(),
            b"abime"
        );
    }

    /// Changer une pièce se voit, et ne touche pas aux réglages.
    #[test]
    fn a_new_part_is_told_and_changes_no_setting() {
        let s = store("materiel");
        assert_eq!(s.prepared(Some("a")), Prepared::Never);
        s.note_first_hardware("a").unwrap();
        assert_eq!(s.prepared(Some("a")), Prepared::Never);
        s.create("p", &sample(1)).unwrap();
        assert_eq!(s.prepared(Some("a")), Prepared::Ready);
        assert_eq!(s.prepared(Some("b")), Prepared::HardwareChanged);
        // Un drone livré ne se démonte pas : une mise à jour du jeu n'est pas une autre pièce.
        assert_eq!(s.prepared(None), Prepared::Ready);
        // Voler ne vaut pas un contrôle.
        s.note_first_hardware("b").unwrap();
        assert_eq!(s.prepared(Some("b")), Prepared::HardwareChanged);
        s.note_hardware("b").unwrap();
        assert_eq!(s.prepared(Some("b")), Prepared::Ready);
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));
        // Réglages d'avant cette note : un vol n'y répond pas, l'écran Betaflight si.
        fs::remove_file(s.workdir.join(HARDWARE)).unwrap();
        s.note_first_hardware("c").unwrap();
        assert_eq!(s.prepared(Some("c")), Prepared::Unknown);
        assert_eq!(s.prepared(None), Prepared::Ready);
        fs::write(s.file(), b"abime").unwrap();
        assert_eq!(s.prepared(Some("c")), Prepared::Damaged);
        assert_eq!(s.prepared(None), Prepared::Damaged);
    }

    #[test]
    fn a_copy_gets_the_settings_of_its_model_once() {
        let (from, to) = (store("modele"), store("copie"));
        fs::remove_dir(&to.workdir).unwrap();
        assert!(!to.adopt(&from).unwrap());
        assert!(!to.workdir.exists());

        // Volé sans jamais être réglé : la copie garde les gains calculés pour ses pièces.
        from.create("p", &sample(9)).unwrap();
        assert!(!to.adopt(&from).unwrap());
        assert!(!to.workdir.exists());

        fs::write(from.file(), sample(1)).unwrap();
        assert!(to.adopt(&from).unwrap());
        assert_eq!(fs::read(to.file()).unwrap(), sample(1));
        let kept = to.versions().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].note.unwrap().1, VersionReason::Copied);
        assert_eq!(to.prepared(Some("b")), Prepared::HardwareChanged);
        // Les siens restent.
        fs::write(from.file(), sample(2)).unwrap();
        assert!(!to.adopt(&from).unwrap());
        assert_eq!(fs::read(to.file()).unwrap(), sample(1));

        // Un fichier abîmé ne se copie pas.
        let other = store("copie-abimee");
        fs::write(from.file(), b"abime").unwrap();
        assert!(other.adopt(&from).is_err());
        assert_eq!(other.prepared(Some("b")), Prepared::Never);
    }

    #[test]
    fn restoring_keeps_the_replaced_settings() {
        let s = store("replace");
        for i in 1..=2 {
            fs::write(s.file(), sample(i)).unwrap();
            s.record().unwrap();
        }
        fs::write(s.file(), sample(3)).unwrap();
        let oldest = s.versions().unwrap().pop().unwrap();
        s.restore(&oldest).unwrap();
        let kept: Vec<_> = s
            .versions()
            .unwrap()
            .iter()
            .map(|v| fs::read(&v.path).unwrap())
            .collect();
        assert!(kept.contains(&sample(3)));
    }

    /// Une fois le fichier remplacé, une erreur ferait croire que rien n'a changé.
    #[test]
    fn a_restore_already_done_is_never_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let s = store("reprise-notee");
        let versions = s.workdir.join("versions");
        let _ = fs::set_permissions(&versions, fs::Permissions::from_mode(0o755));
        for i in 1..=2 {
            fs::write(s.file(), sample(i)).unwrap();
            s.record().unwrap();
        }
        let oldest = s.versions().unwrap().pop().unwrap();
        fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();
        let restored = s.restore(&oldest);
        fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(restored, Ok(Some(_))), "{restored:?}");
        assert_eq!(fs::read(s.file()).unwrap(), sample(1));
    }

    #[test]
    fn a_version_says_when_and_why_and_old_ones_stay_readable() {
        let s = store("notes");
        fs::write(s.file(), sample(1)).unwrap();
        s.record().unwrap();
        // Texte écrit avant l'arrivée des notes.
        let old = s.versions().unwrap().remove(0);
        fs::write(old.path.with_extension("txt"), "set roll_expo = 3\n").unwrap();
        fs::write(s.file(), sample(2)).unwrap();
        s.record_as(VersionReason::Tuning, None).unwrap();
        s.record_text("set roll_expo = 4\n").unwrap();

        let v = s.versions().unwrap();
        assert_eq!(v[1].note, None);
        let (date, reason) = v[0].note.unwrap();
        assert!(date > 1_700_000_000 && reason == VersionReason::Tuning);
        let text = fs::read_to_string(v[0].path.with_extension("txt")).unwrap();
        assert!(text.ends_with("\nset roll_expo = 4\n"));

        s.restore(&v[1]).unwrap();
        let last = s.versions().unwrap().remove(0);
        assert_eq!(
            (last.number, last.note.unwrap().1),
            (3, VersionReason::Restore)
        );
    }
}
