//! Drones composés de cette machine, et leur rapport.
use crate::Refusal;
use crate::built::{Built, FAILURE, FailedFlight, PROOF, Validation, own, same_files};
use crate::catalog::{Catalog, model};
use crate::flight::{Files, Flight, Problem, flight};
use doc_store::{Note, Store};
use drone_calc::{mass, misc, mounted_mass, seat};
use drone_params::DroneParams;
use drone_spec::{Assembly, PartId, Placed, Quantity, Sheet, Src, check_id};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::Duration;

/// Code de `drone-headless` quand le système refuse un réseau à part.
const NO_NETWORK: i32 = 4;

/// Programmes du vol automatique.
pub struct Programs {
    /// `drone-headless`.
    pub headless: PathBuf,
    pub betaflight: PathBuf,
}

/// Le vol meurt avec le thread qui l'a lancé, même si son programme est tué net.
fn follow(command: &mut Command) {
    let parent = std::process::id() as i32;
    // SAFETY: entre `fork` et `exec`, seulement des appels système, sans allocation.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(io::Error::last_os_error());
            }
            // Mort juste avant l'appel précédent : le signal ne viendrait pas.
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

/// Attend la fin d'un vol, ou le tue : Betaflight meurt avec lui.
fn finish(
    child: &mut Child,
    stop: &dyn Fn() -> bool,
    stopped: &mut bool,
) -> io::Result<ExitStatus> {
    loop {
        *stopped |= stop();
        if *stopped {
            child.kill()?;
            return child.wait();
        }
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Fin gardée du déroulé d'une partie. Un vol normal en écrit 2 Kio. [Supposé]
const MAX_LOG: u64 = 16 * 1024;

/// Fin d'un déroulé, avec une ligne qui le dit s'il est coupé.
fn end_of(log: &Path) -> io::Result<Vec<String>> {
    let mut file = File::open(log)?;
    let size = file.metadata()?.len();
    let skipped = size.saturating_sub(MAX_LOG);
    file.seek(SeekFrom::Start(skipped))?;
    let mut bytes = vec![];
    file.take(MAX_LOG).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let cut = (skipped > 0).then(|| format!("… début coupé : {skipped} octets de moins"));
    Ok(cut
        .into_iter()
        .chain(text.lines().map(str::to_owned))
        .collect())
}

/// Drone produit : ses fichiers, et ce qu'un vol réussi prouverait.
struct Produced {
    rev: u32,
    proof: Validation,
    files: Vec<(&'static str, Vec<u8>)>,
}

/// Vol automatique terminé ; réussi si `reasons` est vide.
pub struct Validated {
    pub rev: u32,
    pub dir: PathBuf,
    /// Déroulé des deux parties.
    pub lines: Vec<String>,
    pub reasons: Vec<String>,
    /// Batterie pleine, puis faible : parties qui ont volé et raté.
    pub failed: [bool; 2],
}

/// Départ d'un montage.
#[derive(Clone, Debug, PartialEq)]
pub enum Base {
    /// Modèle du programme : le garder en fait une copie.
    Model(&'static str),
    /// Drone de cette machine, à cette révision.
    Drone(String, u32),
}

/// Dernier vol automatique d'un montage exact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    Never,
    Flown,
    /// Batterie pleine, puis faible.
    Failed([bool; 2]),
}

/// Drone produit, prêt à voler dans le jeu.
#[derive(Debug)]
pub struct Playable {
    pub physics: String,
    pub settings: String,
    pub check: Check,
}

/// Ce que `report.json` dit de son montage.
#[derive(Deserialize)]
struct Recorded {
    rev: u32,
    sheet_blake3: String,
    flight: RecordedFlight,
}

#[derive(Deserialize)]
struct RecordedFlight {
    params_blake3: String,
    settings_blake3: String,
}

/// Version prête à publier.
pub struct Ready {
    dir: PathBuf,
    files: Vec<(&'static str, Vec<u8>)>,
    pub published: bool,
}

/// Changement d'un emplacement ; `motor` seul veut dire les quatre.
#[derive(Default)]
pub struct Change {
    pub slot: String,
    pub part: Option<String>,
    pub pos_m: Option<[f64; 3]>,
    pub rot_deg: Option<[f64; 3]>,
}

#[derive(Serialize)]
pub struct PartGap {
    pub slot: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

/// Écarts entre deux rapports, de `a` vers `b`.
#[derive(Serialize)]
pub struct Gap {
    /// Un écart ne vaut pas mieux que le moins sûr des deux rapports.
    pub src: Src,
    pub parts: Vec<PartGap>,
    pub mass_kg: f64,
    pub cg_m: [f64; 3],
    pub inertia_ratio: [f64; 3],
}

pub fn gap(a: &Report, b: &Report) -> Gap {
    let part = |r: &Report, slot: &str| {
        let line = r.parts.iter().find(|l| l.slot == slot);
        line.map(|l| l.part.clone())
    };
    let mut slots: Vec<_> = a.parts.iter().chain(&b.parts).map(|l| &l.slot).collect();
    slots.sort_unstable();
    slots.dedup();
    let parts = slots.into_iter().map(|s| PartGap {
        slot: s.clone(),
        a: part(a, s),
        b: part(b, s),
    });
    let [one, two] = [a, b].map(|r| r.inertia_kg_m2.v);
    Gap {
        src: Src::combine([a.mass_kg.src, b.mass_kg.src]),
        parts: parts.filter(|p| p.a != p.b).collect(),
        mass_kg: b.mass_kg.v - a.mass_kg.v,
        cg_m: std::array::from_fn(|k| b.cg_m.v[k] - a.cg_m.v[k]),
        inertia_ratio: std::array::from_fn(|k| two[k][k] / one[k][k] - 1.0),
    }
}

/// Supposés : bien plus qu'un auteur n'en demande, assez peu pour un disque.
const MAX_DRONES: usize = 1_000;
const MAX_REVISIONS: u32 = 10_000;
/// Longueur du motif d'une modification.
pub const MAX_WHY: usize = 200;

fn check_why(why: &str) -> Result<(), Refusal> {
    if content_id::is_line(why, MAX_WHY) {
        return Ok(());
    }
    let message = format!("une ligne de {MAX_WHY} caractères affichables au plus");
    Err(Refusal::coded("INVALID_OP", "reason", message))
}

/// Trois nombres, comme `1.0.0`.
fn is_version(text: &str) -> bool {
    let number = |n: &str| {
        let digits = (1..=6).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
        digits && (n == "0" || !n.starts_with('0'))
    };
    text.split('.').count() == 3 && text.split('.').all(number)
}

/// Applique tous les changements, ou aucun.
pub(crate) fn changed(
    mut sheet: Sheet,
    changes: &[Change],
    catalog: &Catalog,
) -> Result<Sheet, Refusal> {
    for (k, change) in changes.iter().enumerate() {
        let bad = |message: String| Refusal::coded("INVALID_OP", &format!("changes[{k}]"), message);
        let slot = &change.slot;
        let part = change.part.as_deref();
        let part = part.map(|p| PartId::new(p).map_err(|e| bad(format!("{slot} : « {p} » : {e}"))));
        let part = part.transpose()?;
        let group = format!("{slot}.");
        let here = |p: &&mut Placed| p.slot == *slot || p.slot.starts_with(&group);
        let mut found: Vec<_> = sheet.placed.iter_mut().filter(here).collect();
        let moved = change.pos_m.is_some() || change.rot_deg.is_some();
        match found.len() {
            0 => return Err(bad(format!("emplacement « {slot} » absent"))),
            n if n > 1 && moved => {
                return Err(bad(format!(
                    "« {slot} » : une position vaut pour un seul emplacement"
                )));
            }
            _ if part.is_none() && !moved => {
                return Err(bad(format!("« {slot} » : rien à changer")));
            }
            _ => {}
        }
        for p in &mut found {
            if let Some(new) = &part {
                // Une pièce inconnue est refusée plus loin, avec sa raison.
                match catalog.find(&p.part).zip(catalog.find(new)) {
                    Some((old, new)) => seat(p, &old, &new),
                    None => p.part = new.clone(),
                }
            }
            p.pos_m = change.pos_m.unwrap_or(p.pos_m);
            p.rot_deg = change.rot_deg.unwrap_or(p.rot_deg);
        }
    }
    // Relue comme depuis le disque : mêmes bornes.
    Ok(Sheet::from_json(&sheet.to_json())?)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Workspace {
    root: PathBuf,
    pub catalog: Catalog,
    drones: Store,
    built: Built,
}

#[derive(Serialize)]
pub struct Line {
    pub slot: String,
    pub part: String,
    pub mass_kg: Quantity,
}

/// Vecteur ou matrice, avec la provenance de l'ensemble.
#[derive(Serialize)]
pub struct Labelled<T> {
    pub v: T,
    pub src: Src,
    pub sigma: Option<f64>,
}

#[derive(Serialize)]
pub struct Report {
    pub schema: u32,
    pub id: String,
    /// 0 : essai à blanc, rien n'est écrit.
    pub rev: u32,
    pub name: String,
    pub from: Option<String>,
    /// Toujours faux : aucun vol publié ne confirme un drone composé.
    pub calibrated: bool,
    /// `calcule`, ou `verifie_simulation` si ce montage exact a réussi son vol automatique.
    pub level: &'static str,
    pub sheet_blake3: String,
    pub parts: Vec<Line>,
    pub misc_kg: Option<Quantity>,
    pub mass_kg: Quantity,
    pub cg_m: Labelled<[f64; 3]>,
    pub inertia_kg_m2: Labelled<[[f64; 3]; 3]>,
    pub flight: Option<Flight>,
    /// Pourquoi `flight` manque : une donnée indispensable est absente.
    pub no_flight: Option<String>,
    /// La même raison, si une autre pièce la corrige.
    #[serde(skip)]
    pub blocked: Option<Problem>,
    /// Le montage lui-même : le dessin en vient.
    #[serde(skip)]
    pub assembly: Assembly,
}

#[derive(Serialize)]
pub struct Listed {
    pub id: String,
    pub rev: Option<u32>,
    pub name: Option<String>,
    pub error: Option<String>,
}

impl Workspace {
    pub fn open(root: &Path) -> Result<Self, Refusal> {
        let drones = Store::open(&own(root.join("drones"))?)?;
        // Entier : le vol part d'un autre dossier que celui de l'appelant.
        let root = root.canonicalize();
        let root = root.map_err(|e| Refusal::coded("IO", "", e.to_string()))?;
        Ok(Self {
            catalog: Catalog::load(&root.join("catalog"))?,
            drones,
            built: Built::new(&root),
            root,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn create(&self, id: &str, from: &str, why: &str) -> Result<u32, Refusal> {
        self.add(id, &self.model(from)?, why)
    }

    fn model(&self, from: &str) -> Result<Sheet, Refusal> {
        let mut sheet = model(from)?;
        sheet.misc = misc(&self.assemble(sheet.clone())?)?;
        Ok(sheet)
    }

    /// Identifiant et fiche à garder, avec ces changements. Rien n'est écrit. Un modèle devient
    /// déjà sa copie : le nom compte dans l'empreinte, donc dans le tirage des fourchettes.
    fn draft(&self, base: &Base, changes: &[Change]) -> Result<(String, Sheet), Refusal> {
        let (id, sheet) = match base {
            Base::Model(name) => {
                let mut sheet = self.model(name)?;
                let taken = self.drones.list()?;
                let free = (2..).map(|n| (n, format!("{name}-{n}")));
                let mut free = free.filter(|(_, id)| !taken.contains(id));
                let (n, id) = free.next().expect("il y a moins de drones que de nombres");
                sheet.name = format!("{} {n}", sheet.name);
                (id, sheet)
            }
            Base::Drone(id, rev) => {
                self.is_head(id, *rev)?;
                (id.clone(), self.sheet(id, *rev)?)
            }
        };
        Ok((id, changed(sheet, changes, &self.catalog)?))
    }

    /// Refuse un drone changé depuis cette révision.
    pub fn is_current(&self, base: &Base) -> Result<(), Refusal> {
        match base {
            Base::Model(_) => Ok(()),
            Base::Drone(id, rev) => self.is_head(id, *rev),
        }
    }

    /// Rapport d'un montage, sans rien écrire.
    pub fn preview(&self, base: &Base, changes: &[Change]) -> Result<Report, Refusal> {
        let (id, sheet) = self.draft(base, changes)?;
        self.report_of(&id, 0, sheet)
    }

    /// Écrit un montage en une révision, et ses fichiers du jeu. Impossible, ou fichiers refusés
    /// par le système : rien n'est écrit, aucune copie ne reste.
    /// Rend l'identifiant, nouveau si le départ est un modèle.
    pub fn keep(&self, base: &Base, changes: &[Change], why: &str) -> Result<String, Refusal> {
        let (id, sheet) = self.draft(base, changes)?;
        let (rev, changed) = match base {
            Base::Model(_) => (1, true),
            // Même montage : seuls ses fichiers sont peut-être à refaire.
            Base::Drone(_, rev) if sheet == self.sheet(&id, *rev)? => (*rev, false),
            Base::Drone(_, rev) => (rev.saturating_add(1), true),
        };
        let made = self.produce_of(&id, rev, sheet.clone())?;
        self.publish_built(&id, made, || match base {
            Base::Model(_) => self.add(&id, &sheet, why).map(drop),
            Base::Drone(_, rev) if changed => self.commit(&id, *rev, &sheet, why).map(drop),
            Base::Drone(..) => self.is_current(base),
        })?;
        Ok(id)
    }

    fn commit(&self, id: &str, base: u32, sheet: &Sheet, why: &str) -> Result<u32, Refusal> {
        check_why(why)?;
        if base >= MAX_REVISIONS {
            let message = format!("déjà {MAX_REVISIONS} révisions : copier ce drone");
            return Err(Refusal::coded("LIMIT_EXCEEDED", "", message));
        }
        Ok(self.drones.commit(id, base, &sheet.to_json(), why)?)
    }

    /// Fichiers du jeu, seulement s'ils viennent de la dernière révision et des pièces
    /// d'aujourd'hui. Les raisons sont courtes, sans chemin : le jeu les montre.
    pub fn playable(&self, id: &str) -> Result<Playable, Refusal> {
        let refused = |code, message: &str| Refusal::coded(code, "", message);
        let damaged = || {
            refused(
                "DAMAGED",
                "fichiers abîmés : à garder de nouveau dans l'atelier",
            )
        };
        let current = self.head(id).and_then(|rev| {
            let a = self.assemble(self.sheet(id, rev)?)?;
            Ok((rev, hex(&a.hash())))
        });
        let current =
            current.map_err(|_| refused("UNREADABLE", "fiche ou pièce absente ou illisible"))?;
        let read = |name| self.built.read(id, name);
        let recorded = match read("report.json") {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(refused("NOT_BUILT", "jamais gardé dans l'atelier"));
            }
            report => report.map_err(|_| damaged())?,
        };
        let recorded: Recorded = serde_json::from_slice(&recorded).map_err(|_| damaged())?;
        if (recorded.rev, recorded.sheet_blake3) != current {
            let message = "changé depuis : à garder de nouveau dans l'atelier";
            return Err(refused("OUTDATED", message));
        }
        let text = |name| read(name).ok().and_then(|b| String::from_utf8(b).ok());
        let (physics, settings) = text("physics.toml")
            .zip(text("betaflight.txt"))
            .ok_or_else(damaged)?;
        let build = Validation {
            schema: 1,
            sheet_blake3: current.1,
            params_blake3: recorded.flight.params_blake3,
            settings_blake3: recorded.flight.settings_blake3,
            physics_version: drone_core::PHYSICS_VERSION.into(),
        };
        let params = DroneParams::from_toml(&physics).map_err(|_| damaged())?;
        let own_id = params.identity.drone_id == format!("{}/{id}", content_id::LOCAL);
        if !own_id
            || params.identity.params_blake3 != build.params_blake3
            || blake3::hash(settings.as_bytes()).to_string() != build.settings_blake3
        {
            return Err(damaged());
        }
        Ok(Playable {
            physics,
            settings,
            check: self.check(id, &build),
        })
    }

    fn check(&self, id: &str, build: &Validation) -> Check {
        if self.built.validation(id).is_some_and(|v| v == *build) {
            return Check::Flown;
        }
        let failure = self.built.failure(id).filter(|f| f.build == *build);
        failure.map_or(Check::Never, |f| Check::Failed([f.full, f.low]))
    }

    /// Nouveau drone, copie d'une révision d'un autre.
    pub fn copy(&self, id: &str, from: &str, rev: Option<u32>, why: &str) -> Result<u32, Refusal> {
        let rev = rev.map_or_else(|| self.head(from), Ok)?;
        self.add(id, &self.sheet(from, rev)?, why)
    }

    fn add(&self, id: &str, sheet: &Sheet, why: &str) -> Result<u32, Refusal> {
        check_id(id).map_err(|e| Refusal::coded("INVALID_OP", "drone_id", e))?;
        check_why(why)?;
        if self.drones.list()?.len() >= MAX_DRONES {
            let message = format!("déjà {MAX_DRONES} drones dans ce dossier");
            return Err(Refusal::coded("LIMIT_EXCEEDED", "", message));
        }
        self.report_of(id, 0, sheet.clone())?;
        Ok(self.drones.create(id, &sheet.to_json(), why)?)
    }

    /// Applique tous les changements, ou aucun. À blanc : rend seulement le rapport.
    pub fn edit(
        &self,
        id: &str,
        base: u32,
        changes: &[Change],
        why: &str,
        dry_run: bool,
    ) -> Result<Report, Refusal> {
        self.is_head(id, base)?;
        let sheet = changed(self.sheet(id, base)?, changes, &self.catalog)?;
        let mut report = self.report_of(id, 0, sheet.clone())?;
        if !dry_run {
            report.rev = self.commit(id, base, &sheet, why)?;
        }
        Ok(report)
    }

    /// Refuse une base dépassée avant tout calcul. L'écriture revérifie, sous verrou.
    fn is_head(&self, id: &str, base: u32) -> Result<(), Refusal> {
        match self.head(id)? {
            head if head == base => Ok(()),
            head => Err(doc_store::StoreError::Conflict { head }.into()),
        }
    }

    pub fn history(&self, id: &str) -> Result<Vec<Note>, Refusal> {
        self.head(id)?;
        Ok(self.drones.history(id)?)
    }

    /// Fiche d'une révision, ou de la dernière.
    pub fn read(&self, id: &str, rev: Option<u32>) -> Result<(u32, Sheet), Refusal> {
        let head = self.head(id)?;
        let rev = rev.unwrap_or(head);
        Ok((rev, self.sheet(id, rev)?))
    }

    pub fn report(&self, id: &str, rev: Option<u32>) -> Result<Report, Refusal> {
        let head = self.head(id)?;
        let rev = rev.unwrap_or(head);
        self.report_of(id, rev, self.sheet(id, rev)?)
    }

    /// Écrit les fichiers du jeu, ou rien : l'ancien dossier reste alors intact.
    pub fn build(&self, id: &str) -> Result<PathBuf, Refusal> {
        self.publish_built(id, self.produce(id)?, || Ok(()))
    }

    fn publish_built(
        &self,
        id: &str,
        made: Produced,
        ready: impl FnOnce() -> Result<(), Refusal>,
    ) -> Result<PathBuf, Refusal> {
        let lock = self.built.lock()?;
        let mut files = made.files;
        files.extend(self.built.mark(id, &made.proof)?);
        self.built.publish(&lock, id, &files, ready)
    }

    /// Produit le drone et le fait voler, chaque partie dans son réseau.
    /// `stop`, demandé sans cesse, arrête les vols ; le résultat du vol précédent reste.
    pub fn validate(
        &self,
        id: &str,
        programs: &Programs,
        stop: &dyn Fn() -> bool,
    ) -> Result<Validated, Refusal> {
        // Avant tout : un vol impossible ne retire pas la preuve du précédent.
        for (name, path) in [
            ("Betaflight", &programs.betaflight),
            ("programme de vol", &programs.headless),
        ] {
            if !path.is_file() {
                let message = format!("{name} introuvable : {}", path.display());
                return Err(Refusal::coded("NO_PROGRAM", "", message));
            }
        }
        let made = self.produce(id)?;
        let (flights, _reserved) = self.built.flights(id)?;
        let (dir, before) = {
            let lock = self.built.lock()?;
            let before = self.built.mark(id, &made.proof)?;
            (
                self.built.publish(&lock, id, &made.files, || Ok(()))?,
                before,
            )
        };
        let started = ["plein", "faible"].map(|part| {
            let log = flights.join(format!("{part}.txt"));
            let out = File::create(&log)?;
            let mut command = Command::new(&programs.headless);
            command
                .args(["complet", "--partie", part, "--drone"])
                .arg(dir.join("physics.toml"))
                .arg("--reglages")
                .arg(dir.join("betaflight.txt"))
                .arg("--rapport")
                .arg(dir.join("report.json"))
                .arg("--betaflight")
                .arg(&programs.betaflight)
                .args(["--reseau", "isole", "--dossier"])
                .arg(flights.join(part))
                .stdin(Stdio::null())
                .stderr(out.try_clone()?)
                .stdout(out);
            follow(&mut command);
            Ok((part, log, command.spawn()?))
        });
        let (mut lines, mut reasons, mut isolated) = (vec![], vec![], true);
        let (mut failed, mut launched, mut stopped) = ([false; 2], true, false);
        // Les deux avant tout : une erreur ici ne laisse aucun vol derrière elle.
        let started = started.map(|flight| {
            flight.map(|(part, log, mut child)| {
                let status = finish(&mut child, stop, &mut stopped);
                (part, log, status)
            })
        });
        for (k, flight) in started.into_iter().enumerate() {
            let ended = flight.and_then(|(part, log, status)| {
                let status = status?;
                lines.extend(end_of(&log)?);
                Ok((part, status))
            });
            match ended {
                Ok((_, status)) if status.success() => {}
                Ok((_, status)) if status.code() == Some(NO_NETWORK) => isolated = false,
                Ok((part, status)) => {
                    failed[k] = true;
                    reasons.push(format!("batterie {part}, raté ({status})"));
                }
                Err(e) => {
                    launched = false;
                    let e: io::Error = e;
                    reasons.push(format!("vol impossible à lancer ou à lire : {e}"));
                }
            }
        }
        let note = |mark| self.built.note(id, &made.files, mark);
        if stopped || !isolated || !launched {
            // Aucun vol entier : le résultat d'avant vaut toujours.
            if let Some(mark) = &before {
                note(mark)?;
            }
            failed = [false; 2];
        }
        if stopped {
            return Err(Refusal::coded("STOPPED", "", "vol automatique arrêté"));
        }
        if !isolated {
            let message = "ce système ne permet pas d'isoler le vol automatique du réseau";
            return Err(Refusal::coded("NO_ISOLATION", "", message));
        }
        if reasons.is_empty() {
            note(&(PROOF, serde_json::to_vec_pretty(&made.proof)?))?;
        } else if launched {
            let failure = FailedFlight {
                build: made.proof,
                full: failed[0],
                low: failed[1],
            };
            let mark = (FAILURE, serde_json::to_vec_pretty(&failure)?);
            // Refait pendant le vol : cet échec ne dit rien du nouveau montage.
            if let Err(e) = self.built.note(id, &made.files, &mark) {
                reasons.push(e.to_string());
            }
        }
        Ok(Validated {
            rev: made.rev,
            dir,
            lines,
            reasons,
            failed,
        })
    }

    /// Fichiers à publier : ceux de la dernière révision, seulement si elle a réussi son vol.
    /// Avec le dossier de cette version, et s'il existe déjà à l'identique.
    pub fn ready(&self, id: &str, base: u32, version: &str) -> Result<Ready, Refusal> {
        if !is_version(version) {
            let message = "trois nombres attendus, comme 1.0.0";
            return Err(Refusal::coded("INVALID_OP", "version", message));
        }
        self.is_head(id, base)?;
        let Produced {
            proof, mut files, ..
        } = self.produce(id)?;
        if self.built.validation(id).is_none_or(|v| v != proof) {
            let message = format!("{id} : cette révision n'a pas réussi son vol automatique");
            return Err(Refusal::coded("VALIDATION_FAILED", "", message));
        }
        files.push((PROOF, serde_json::to_vec_pretty(&proof)?));
        let dir = self.built.version(id, version)?;
        let published = match same_files(&dir, &files) {
            None => false,
            Some(true) => true,
            Some(false) => {
                let message = "existe déjà avec un autre contenu : choisir un autre numéro";
                return Err(Refusal::coded("VERSION_EXISTS", "version", message));
            }
        };
        Ok(Ready {
            dir,
            files,
            published,
        })
    }

    pub fn publish(&self, id: &str, base: u32, version: &str) -> Result<PathBuf, Refusal> {
        let lock = self.built.lock()?;
        let ready = self.ready(id, base, version)?;
        if !ready.published {
            self.built.release(&lock, &ready.dir, &ready.files)?;
        }
        Ok(ready.dir)
    }

    /// Fichiers du jeu, et ce qu'un vol réussi prouverait. Leur rapport dit toujours
    /// `calcule` : seule `validation.json`, à côté, prouve un vol.
    fn produce(&self, id: &str) -> Result<Produced, Refusal> {
        let rev = self.head(id)?;
        self.produce_of(id, rev, self.sheet(id, rev)?)
    }

    fn produce_of(&self, id: &str, rev: u32, sheet: Sheet) -> Result<Produced, Refusal> {
        let (mut report, files) = self.compute(id, rev, sheet)?;
        report.level = CALCULATED;
        let refusal = report.refusal();
        match (files, refusal) {
            (Some(files), None) => Ok(Produced {
                rev,
                proof: validation(&report),
                files: vec![
                    ("physics.toml", files.physics.into_bytes()),
                    ("betaflight.txt", files.settings.into_bytes()),
                    ("report.json", serde_json::to_vec_pretty(&report)?),
                ],
            }),
            (_, why) => Err(Refusal::coded("CHECK_FAILED", "", why.unwrap_or_default())),
        }
    }

    /// Un drone illisible reste dans la liste, avec la raison.
    pub fn list(&self) -> Result<Vec<Listed>, Refusal> {
        let line = |id: String| {
            let read = self
                .head(&id)
                .and_then(|rev| Ok((rev, self.sheet(&id, rev)?)));
            let (rev, name, error) = match read {
                Ok((rev, sheet)) => (Some(rev), Some(sheet.name), None),
                Err(e) => (None, None, Some(e.to_string())),
            };
            Listed {
                id,
                rev,
                name,
                error,
            }
        };
        Ok(self.drones.list()?.into_iter().map(line).collect())
    }

    fn head(&self, id: &str) -> Result<u32, Refusal> {
        check_id(id).map_err(|e| Refusal::coded("INVALID_OP", "", e))?;
        Ok(self.drones.head(id)?)
    }

    fn sheet(&self, id: &str, rev: u32) -> Result<Sheet, Refusal> {
        Ok(Sheet::from_json(&self.drones.read(id, rev)?)?)
    }

    fn assemble(&self, sheet: Sheet) -> Result<Assembly, Refusal> {
        for p in &sheet.placed {
            if let Some(why) = self.catalog.broken(&p.part) {
                return Err(Refusal::Refused(format!(
                    "{} : pièce abîmée, {why}",
                    p.slot
                )));
            }
        }
        Ok(Assembly::new(sheet, |id| self.catalog.find(id))?)
    }

    fn report_of(&self, id: &str, rev: u32, sheet: Sheet) -> Result<Report, Refusal> {
        Ok(self.compute(id, rev, sheet)?.0)
    }

    /// Rapport, et fichiers du jeu si la fiche physique est complète.
    fn compute(
        &self,
        id: &str,
        rev: u32,
        sheet: Sheet,
    ) -> Result<(Report, Option<Files>), Refusal> {
        let a = self.assemble(sheet)?;
        let m = mass(&a)?;
        let mut parts = vec![];
        for (placed, part) in a.placed() {
            parts.push(Line {
                slot: placed.slot.clone(),
                part: part.id.to_string(),
                mass_kg: mounted_mass(&a, part)?,
            });
        }
        let hash = hex(&a.hash());
        let full_id = format!("{}/{id}", content_id::LOCAL);
        let mut blocked = None;
        let (flight, files, no_flight) = match flight(&a, &self.catalog.parts(), &full_id, rev) {
            Ok((flight, files)) => (Some(flight), Some(files), None),
            Err(e) => {
                blocked = Problem::blocking(&e);
                (None, None, Some(e.to_string()))
            }
        };
        let mut report = Report {
            schema: 1,
            id: full_id,
            rev,
            name: a.sheet().name.clone(),
            from: a.sheet().from.clone(),
            calibrated: false,
            level: CALCULATED,
            sheet_blake3: hash,
            parts,
            misc_kg: m.misc,
            mass_kg: m.mass,
            cg_m: Labelled {
                v: m.cg_m,
                src: m.mass.src,
                sigma: None,
            },
            inertia_kg_m2: Labelled {
                v: m.inertia_kg_m2,
                src: m.inertia_src,
                sigma: Some(m.inertia_sigma),
            },
            flight,
            no_flight,
            blocked,
            assembly: a,
        };
        if self
            .built
            .validation(id)
            .is_some_and(|v| v == validation(&report))
        {
            report.level = FLOWN;
        }
        Ok((report, files))
    }
}

impl Report {
    /// Pourquoi ce montage ne peut pas voler.
    pub fn refusal(&self) -> Option<String> {
        let flight = self.flight.as_ref();
        flight.map_or(self.no_flight.clone(), Flight::refusal)
    }

    /// Ce montage exact a réussi son vol automatique.
    pub fn flown(&self) -> bool {
        self.level == FLOWN
    }
}

const CALCULATED: &str = "calcule";
const FLOWN: &str = "verifie_simulation";

/// Ce qu'un vol réussi prouve : ces pièces, cette fiche, ces réglages, cette version du noyau.
fn validation(r: &Report) -> Validation {
    let hash = |f: fn(&Flight) -> &String| r.flight.as_ref().map(f).cloned().unwrap_or_default();
    Validation {
        schema: 1,
        sheet_blake3: r.sheet_blake3.clone(),
        params_blake3: hash(|f| &f.params_blake3),
        settings_blake3: hash(|f| &f.settings_blake3),
        physics_version: drone_core::PHYSICS_VERSION.into(),
    }
}
