//! Archive `.dext` : un tar compressé par gzip, dans un ordre imposé.
//!
//! `extension.toml`, puis `extension.sig` si elle existe, puis les fichiers du manifeste dans
//! l'ordre de leurs chemins, et rien d'autre. Chaque en-tête est donc connu d'avance : on le
//! **refait** et on compare les 512 octets. Un lien, un chemin piégé, un doublon ou un en-tête
//! étendu est différent, et refusé, sans jamais être interprété.
use crate::keys::SIGNATURE_LEN;
use crate::trust::vouch;
use crate::{InstallError, Keys, io_at, open_plain};
use drone_runtime::catalog::{ContentCatalog, MANIFEST, SIGNATURE, read_manifest, read_signature};
use flate2::bufread::GzDecoder;
use flate2::{Compression, GzBuilder};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use tar::{Builder, EntryType, Header};

const BLOCK: usize = 512;
const MAX_MANIFEST: u64 = 4 << 20;
/// Contenu annoncé, au plus, pour un octet d'archive. Petites archives : pas de limite utile.
const MAX_RATIO: u64 = 100;
const SMALL: u64 = 1 << 20;

/// Seul en-tête accepté pour ce fichier : ni date, ni nom de compte.
fn header(path: &str, bytes: u64) -> Result<Header, InstallError> {
    let mut h = Header::new_ustar();
    h.set_path(path)
        .map_err(|e| InstallError::Archive(format!("{path} : {e}")))?;
    h.set_entry_type(EntryType::Regular);
    h.set_size(bytes);
    h.set_mode(0o644);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(0);
    h.set_cksum();
    Ok(h)
}

/// Fait l'archive d'un dossier, après l'avoir contrôlé en entier. Même dossier, mêmes octets.
pub fn pack(dir: &Path, out: &Path) -> Result<(), InstallError> {
    let manifest = read_manifest(dir)?;
    let signature = read_signature(dir, SIGNATURE_LEN as u64)?;
    if signature.as_ref().is_some_and(|s| s.len() != SIGNATURE_LEN) {
        let why = format!("{SIGNATURE} : {SIGNATURE_LEN} octets attendus");
        return Err(InstallError::Untrusted(why));
    }
    let catalog = ContentCatalog::declared(dir, &manifest)?.compare()?;
    catalog.check_all()?;
    let file = File::create_new(out).map_err(io_at(out))?;
    let written = (|| {
        // Sans nom ni date.
        let mut tar = Builder::new(GzBuilder::new().write(file, Compression::best()));
        let mut add = |path: &str, bytes: &[u8]| {
            let header = header(path, bytes.len() as u64)?;
            tar.append(&header, bytes).map_err(io_at(out))
        };
        add(MANIFEST, manifest.as_bytes())?;
        if let Some(signature) = &signature {
            add(SIGNATURE, signature)?;
        }
        for (path, ..) in catalog.files() {
            add(path, &catalog.read(path)?)?;
        }
        let file = tar.into_inner().and_then(|gz| gz.finish());
        file.and_then(|f| f.sync_all()).map_err(io_at(out))
    })();
    if written.is_err() {
        let _ = fs::remove_file(out);
    }
    written
}

/// Archive dont le manifeste est lu et contrôlé. Rien n'est écrit, et personne ne l'a jugée.
pub struct Opened {
    pub catalog: ContentCatalog,
    pub manifest: String,
    /// Par une clé du jeu.
    pub signed: bool,
    signature: Option<Vec<u8>>,
    path: PathBuf,
    tar: GzDecoder<BufReader<File>>,
    /// Bloc lu en cherchant la signature.
    ahead: Option<[u8; BLOCK]>,
}

impl Opened {
    pub fn open(path: &Path, keys: &Keys) -> Result<Self, InstallError> {
        Self::read(open_plain(path).map_err(io_at(path))?, path, keys)
    }

    fn read(file: File, path: &Path, keys: &Keys) -> Result<Self, InstallError> {
        let packed = file.metadata().map_err(io_at(path))?.len();
        let mut tar = GzDecoder::new(BufReader::new(file));
        let fail = broken(path);

        let first = block(&mut tar).map_err(&fail)?;
        let bytes = Header::from_byte_slice(&first).entry_size().unwrap_or(0);
        if bytes > MAX_MANIFEST || first != *header(MANIFEST, bytes)?.as_bytes() {
            let why = format!("elle ne commence pas par {MANIFEST}, comme le fait notre outil");
            return Err(InstallError::Archive(why));
        }
        let manifest = body(&mut tar, bytes).map_err(&fail)?;
        let manifest = String::from_utf8(manifest)
            .map_err(|_| InstallError::Archive(format!("{MANIFEST} n'est pas du texte")))?;

        let next = block(&mut tar).map_err(&fail)?;
        let signature = (next == *header(SIGNATURE, SIGNATURE_LEN as u64)?.as_bytes())
            .then(|| body(&mut tar, SIGNATURE_LEN as u64));
        let signature = signature.transpose().map_err(&fail)?;
        let signed = vouch(manifest.as_bytes(), signature.as_deref(), keys)?;
        // Le dossier n'existe pas encore : ce catalogue ne sert qu'à lire la liste.
        let catalog = ContentCatalog::declared(Path::new(""), &manifest)?;

        let total: u64 = catalog.files().map(|(_, bytes, _)| bytes).sum();
        if total > SMALL && total / MAX_RATIO > packed {
            let why = format!("{total} octets annoncés pour une archive de {packed}");
            return Err(InstallError::Archive(why));
        }

        Ok(Self {
            ahead: signature.is_none().then_some(next),
            signature,
            signed,
            catalog,
            manifest,
            path: path.into(),
            tar,
        })
    }

    pub fn hash(&self) -> blake3::Hash {
        blake3::hash(self.manifest.as_bytes())
    }

    /// Lit l'archive jusqu'au bout sans rien écrire, puis revient au début.
    pub fn checked(mut self, keys: &Keys) -> Result<Self, InstallError> {
        self.unpack(None)?;
        let mut file = self.tar.into_inner().into_inner();
        file.rewind().map_err(io_at(&self.path))?;
        let again = Self::read(file, &self.path, keys)?;
        if again.manifest != self.manifest {
            return Err(InstallError::Archive(
                "elle change pendant la lecture".into(),
            ));
        }
        Ok(again)
    }

    /// Écrit tout dans `dir`, dossier neuf et vide, et sur le disque avant de rendre la main.
    pub fn extract(mut self, dir: &Path) -> Result<(), InstallError> {
        self.unpack(Some(dir))?;
        let signature = self.signature.as_deref().map(|s| (SIGNATURE, s));
        let manifest = (MANIFEST, self.manifest.as_bytes());
        for (name, bytes) in [manifest].into_iter().chain(signature) {
            let full = dir.join(name);
            let written = File::create_new(&full)
                .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
            written.map_err(io_at(&full))?;
        }
        let mut folders = BTreeSet::from([dir.to_path_buf()]);
        for (path, ..) in self.catalog.files() {
            let above = path.match_indices('/').map(|(end, _)| &path[..end]);
            folders.extend(above.map(|folder| dir.join(folder)));
        }
        for folder in folders {
            let synced = File::open(&folder).and_then(|f| f.sync_all());
            synced.map_err(io_at(&folder))?;
        }
        Ok(())
    }

    /// Contrôle chaque fichier et la fin ; les écrit dans `dir`, s'il y en a un.
    fn unpack(&mut self, dir: Option<&Path>) -> Result<(), InstallError> {
        let fail = broken(&self.path);
        let mut buffer = vec![0; 64 << 10];
        for (path, bytes, hash) in self.catalog.files() {
            let found = match self.ahead.take() {
                Some(block) => block,
                None => block(&mut self.tar).map_err(&fail)?,
            };
            if found != *header(path, bytes)?.as_bytes() {
                let why = format!("{path} attendu, autre chose trouvé");
                return Err(InstallError::Archive(why));
            }
            // Chemin déjà contrôlé par le catalogue : relatif et sans détour.
            let mut out = match dir.map(|d| d.join(path)) {
                None => None,
                Some(full) => {
                    let parent = full.parent().unwrap_or(&full);
                    fs::create_dir_all(parent).map_err(io_at(parent))?;
                    Some((File::create_new(&full).map_err(io_at(&full))?, full))
                }
            };
            let mut hasher = blake3::Hasher::new();
            let mut left = bytes;
            while left > 0 {
                let part = buffer
                    .len()
                    .min(usize::try_from(left).unwrap_or(usize::MAX));
                self.tar.read_exact(&mut buffer[..part]).map_err(&fail)?;
                hasher.update(&buffer[..part]);
                if let Some((file, full)) = &mut out {
                    file.write_all(&buffer[..part]).map_err(io_at(full))?;
                }
                left -= part as u64;
            }
            padding(&mut self.tar, bytes).map_err(&fail)?;
            if hasher.finalize() != hash {
                let why = format!("{path} ne correspond pas à {MANIFEST}");
                return Err(InstallError::Archive(why));
            }
            if let Some((file, full)) = out {
                file.sync_all().map_err(io_at(&full))?;
            }
        }
        self.end(&fail)
    }

    /// Deux blocs vides, puis plus rien, ni dans le tar ni après lui.
    fn end(&mut self, fail: &impl Fn(io::Error) -> InstallError) -> Result<(), InstallError> {
        for _ in 0..2 {
            let found = match self.ahead.take() {
                Some(block) => block,
                None => block(&mut self.tar).map_err(fail)?,
            };
            if found != [0; BLOCK] {
                let why = "un fichier de trop, absent du manifeste ou en double";
                return Err(InstallError::Archive(why.into()));
            }
        }
        // Cette lecture contrôle aussi la somme de gzip.
        let more = self.tar.read(&mut [0]).map_err(fail)?;
        if more > 0 || !self.tar.get_mut().fill_buf().map_err(fail)?.is_empty() {
            return Err(InstallError::Archive("des données après la fin".into()));
        }
        Ok(())
    }
}

fn block(tar: &mut impl Read) -> io::Result<[u8; BLOCK]> {
    let mut block = [0; BLOCK];
    tar.read_exact(&mut block)?;
    Ok(block)
}

/// Contenu d'un petit fichier, dont la taille est déjà bornée.
fn body(tar: &mut impl Read, bytes: u64) -> io::Result<Vec<u8>> {
    let mut body = vec![0; bytes as usize];
    tar.read_exact(&mut body)?;
    padding(tar, bytes)?;
    Ok(body)
}

/// Zéros jusqu'au bloc suivant.
fn padding(tar: &mut impl Read, bytes: u64) -> io::Result<()> {
    let mut rest = [0; BLOCK];
    let rest = &mut rest[..(bytes.wrapping_neg() % BLOCK as u64) as usize];
    tar.read_exact(rest)?;
    if rest.iter().any(|&b| b != 0) {
        return Err(io::Error::new(ErrorKind::InvalidData, "données cachées"));
    }
    Ok(())
}

/// Sépare une archive abîmée d'un disque en panne.
fn broken(path: &Path) -> impl Fn(io::Error) -> InstallError + use<> {
    let path = path.to_path_buf();
    move |e| match e.kind() {
        ErrorKind::UnexpectedEof => InstallError::Archive("elle est coupée".into()),
        ErrorKind::InvalidData | ErrorKind::InvalidInput => {
            InstallError::Archive(format!("elle est abîmée ({e})"))
        }
        _ => InstallError::Io(path.clone(), e),
    }
}
