//! Drones composés de cette machine, et leur rapport.
use crate::Refusal;
use crate::built::{Built, Validation, own, same_files};
use crate::catalog::{Catalog, model};
use crate::flight::{Files, Flight, flight};
use doc_store::{Note, Store};
use drone_calc::{mass, misc, part_mass};
use drone_spec::{Assembly, PartId, Placed, Quantity, Sheet, Src, check_id};
use serde::Serialize;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
        let mut sheet = model(from)?;
        sheet.misc = misc(&self.assemble(sheet.clone())?)?;
        self.add(id, &sheet, why)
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
        let mut sheet = self.sheet(id, base)?;
        for (k, change) in changes.iter().enumerate() {
            let bad =
                |message: String| Refusal::coded("INVALID_OP", &format!("changes[{k}]"), message);
            let slot = &change.slot;
            let part = change.part.as_deref();
            let part =
                part.map(|p| PartId::new(p).map_err(|e| bad(format!("{slot} : « {p} » : {e}"))));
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
                p.part = part.clone().unwrap_or_else(|| p.part.clone());
                p.pos_m = change.pos_m.unwrap_or(p.pos_m);
                p.rot_deg = change.rot_deg.unwrap_or(p.rot_deg);
            }
        }
        // Relue comme depuis le disque : mêmes bornes.
        let bytes = sheet.to_json();
        let mut report = self.report_of(id, 0, Sheet::from_json(&bytes)?)?;
        if !dry_run {
            check_why(why)?;
            if base >= MAX_REVISIONS {
                let message = format!("déjà {MAX_REVISIONS} révisions : copier ce drone");
                return Err(Refusal::coded("LIMIT_EXCEEDED", "", message));
            }
            report.rev = self.drones.commit(id, base, &bytes, why)?;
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
        let lock = self.built.lock()?;
        let made = self.produce(id)?;
        let mut files = made.files;
        if self.built.validation(id).is_some_and(|v| v == made.proof) {
            files.push(("validation.json", serde_json::to_vec_pretty(&made.proof)?));
        }
        self.built.publish(&lock, id, &files)
    }

    /// Produit le drone et le fait voler, chaque partie dans son réseau.
    pub fn validate(&self, id: &str, programs: &Programs) -> Result<Validated, Refusal> {
        // Avant tout : un vol impossible ne retire pas la preuve du précédent.
        if !programs.betaflight.is_file() {
            let message = format!("Betaflight introuvable : {}", programs.betaflight.display());
            return Err(Refusal::coded("NO_PROGRAM", "", message));
        }
        let made = self.produce(id)?;
        let (flights, _reserved) = self.built.flights(id)?;
        let (dir, flown_before) = {
            let lock = self.built.lock()?;
            let before = self.built.validation(id).is_some_and(|v| v == made.proof);
            (self.built.publish(&lock, id, &made.files)?, before)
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
        for flight in started {
            let ended = flight.and_then(|(part, log, mut child)| {
                let status = child.wait()?;
                lines.extend(end_of(&log)?);
                Ok((part, status))
            });
            match ended {
                Ok((_, status)) if status.success() => {}
                Ok((_, status)) if status.code() == Some(NO_NETWORK) => isolated = false,
                Ok((part, status)) => reasons.push(format!("batterie {part}, raté ({status})")),
                Err(e) => {
                    let e: io::Error = e;
                    reasons.push(format!("vol impossible à lancer ou à lire : {e}"));
                }
            }
        }
        let prove = || self.built.prove(id, &made.files, &made.proof);
        if !isolated {
            // Rien n'a volé : la preuve d'avant vaut toujours.
            if flown_before {
                prove()?;
            }
            let message = "ce système ne permet pas d'isoler le vol automatique du réseau";
            return Err(Refusal::coded("NO_ISOLATION", "", message));
        }
        if reasons.is_empty() {
            prove()?;
        }
        Ok(Validated {
            rev: made.rev,
            dir,
            lines,
            reasons,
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
        files.push(("validation.json", serde_json::to_vec_pretty(&proof)?));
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
        let (mut report, files) = self.compute(id, rev, self.sheet(id, rev)?)?;
        report.level = CALCULATED;
        let refusal = report
            .flight
            .as_ref()
            .map_or(report.no_flight.clone(), Flight::refusal);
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
                mass_kg: part_mass(part)?,
            });
        }
        let hash = a.hash().iter().map(|b| format!("{b:02x}")).collect();
        let full_id = format!("{}/{id}", content_id::LOCAL);
        let (flight, files, no_flight) = match flight(&a, &self.catalog.parts(), &full_id, rev) {
            Ok((flight, files)) => (Some(flight), Some(files), None),
            Err(e) => (None, None, Some(e.to_string())),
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
