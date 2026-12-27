//! Drones composés de cette machine, et leur rapport.
use crate::Refusal;
use crate::catalog::{Catalog, model};
use crate::flight::{Flight, flight};
use doc_store::Store;
use drone_calc::{mass, misc, part_mass};
use drone_spec::{Assembly, PartId, Quantity, Sheet, Src, check_id};
use serde::Serialize;
use std::path::Path;

pub struct Workspace {
    pub catalog: Catalog,
    drones: Store,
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
        Ok(Self {
            catalog: Catalog::load(&root.join("catalog"))?,
            drones: Store::open(&root.join("drones"))?,
        })
    }

    pub fn create(&self, id: &str, from: &str) -> Result<u32, Refusal> {
        check_id(id).map_err(Refusal::Refused)?;
        let mut sheet = model(from)?;
        sheet.misc = misc(&self.assemble(sheet.clone())?)?;
        self.report_of(id, 0, sheet.clone())?;
        let why = format!("create --from {from}");
        Ok(self.drones.create(id, &sheet.to_json(), &why)?)
    }

    /// Change toutes les pièces demandées, ou aucune. À blanc : rend seulement le rapport.
    pub fn edit(
        &self,
        id: &str,
        base: u32,
        changes: &[(&str, &str)],
        dry_run: bool,
    ) -> Result<Report, Refusal> {
        let head = self.head(id)?;
        if head != base {
            return Err(doc_store::StoreError::Conflict { head }.into());
        }
        let mut sheet = self.sheet(id, base)?;
        for (slot, part) in changes {
            let part = PartId::new(part)
                .map_err(|e| Refusal::Refused(format!("{slot} : « {part} » : {e}")))?;
            // `motor` seul veut dire les quatre.
            let group = format!("{slot}.");
            let mut found = false;
            for p in &mut sheet.placed {
                if p.slot == *slot || p.slot.starts_with(&group) {
                    p.part = part.clone();
                    found = true;
                }
            }
            if !found {
                return Err(Refusal::Refused(format!("emplacement « {slot} » absent")));
            }
        }
        let mut report = self.report_of(id, 0, sheet.clone())?;
        if !dry_run {
            let list: Vec<_> = changes.iter().map(|(s, p)| format!("{s}={p}")).collect();
            let why = format!("edit {}", list.join(" "));
            report.rev = self.drones.commit(id, base, &sheet.to_json(), &why)?;
        }
        Ok(report)
    }

    pub fn report(&self, id: &str, rev: Option<u32>) -> Result<Report, Refusal> {
        let head = self.head(id)?;
        let rev = rev.unwrap_or(head);
        self.report_of(id, rev, self.sheet(id, rev)?)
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
        check_id(id).map_err(Refusal::Refused)?;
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
        let id = format!("{}/{id}", content_id::LOCAL);
        let (flight, no_flight) = match flight(&a, &self.catalog.parts(), &id, rev) {
            Ok(f) => (Some(f), None),
            Err(e) => (None, Some(e.to_string())),
        };
        Ok(Report {
            schema: 1,
            id,
            rev,
            name: a.sheet().name.clone(),
            from: a.sheet().from.clone(),
            calibrated: false,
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
        })
    }
}
