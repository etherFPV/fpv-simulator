//! Atelier vu des menus : hélices, moteurs et batterie, sans vol ni session. Betaflight et le
//! programme de vol restent séparés, lancés le temps d'une vérification.
use crate::catalog::check_code;
use crate::session::{Failure, text};
use crate::types::*;
use content_id::LOCAL;
use drone_bf_link::EepromStore;
use drone_spec::{Kind, Part};
use hangar_core::Refusal;
use hangar_core::catalog::models;
use hangar_core::flight::{Flight, Problem};
use hangar_core::workspace::{Base, Change, Check, Programs, Report, Workspace};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Emplacements, dans l'ordre de l'API.
const SLOTS: [(&str, Kind); 3] = [
    ("prop", Kind::Prop),
    ("motor", Kind::Motor),
    ("battery", Kind::Battery),
];
/// Une vérification en prend 78 à 88 s [Mesuré] ; au-delà, elle est bloquée. [Supposé]
const MAX_FLIGHT: Duration = Duration::from_secs(240);
const WHY: &str = "atelier du jeu";

enum Order {
    /// La première : le premier modèle, sans changement.
    Open,
    Try {
        drone: usize,
        parts: [u32; 3],
    },
    Keep,
    Validate,
}

struct Shared {
    stop: AtomicBool,
    state: Mutex<State>,
}

struct State {
    view: DsWorkshopView,
    drones: Vec<DsWorkshopDrone>,
    parts: Parts,
    /// Départ du vol automatique.
    started: Option<Instant>,
}

pub struct DsWorkshop {
    shared: Arc<Shared>,
    /// Vide seulement pendant la fermeture : le thread s'arrête quand l'envoi est fermé.
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

impl DsWorkshop {
    pub fn open(data: &Path, programs: Programs, settings: PathBuf) -> Result<Self, Failure> {
        Self::limited(data, programs, settings, MAX_FLIGHT)
    }

    fn limited(
        data: &Path,
        programs: Programs,
        settings: PathBuf,
        limit: Duration,
    ) -> Result<Self, Failure> {
        let (data, mut programs) = (data.to_owned(), Some((programs, settings)));
        let mut bench = None;
        Self::start(move |order, stop| {
            if let Some((programs, settings)) = programs.take() {
                return match Bench::open(&data, programs, settings, limit) {
                    Ok((mut opened, parts)) => {
                        let mut answer = opened.obey(order, stop);
                        answer.parts = Some(parts);
                        bench = Some(opened);
                        answer
                    }
                    Err(problem) => Answer::failed(problem),
                };
            }
            // Ouverture ratée : il reste à fermer.
            let failed = || Answer::failed(DS_WORKSHOP_FILES);
            bench.as_mut().map_or_else(failed, |b| b.obey(order, stop))
        })
    }

    /// Rien n'attend ici : `work` ouvre l'atelier à la première demande, dans son thread.
    fn start(
        work: impl FnMut(&Order, &dyn Fn() -> bool) -> Answer + Send + 'static,
    ) -> Result<Self, Failure> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            state: Mutex::new(State {
                view: empty(),
                drones: vec![],
                parts: Default::default(),
                started: None,
            }),
        });
        let (orders, received) = channel();
        let seen = shared.clone();
        let thread = std::thread::Builder::new()
            .name("atelier".into())
            .spawn(move || run(work, &seen, &received))
            .map_err(|e| Failure::Failed(e.to_string()))?;
        let workshop = Self {
            shared,
            orders: Some(orders),
            thread: Some(thread),
        };
        workshop.send(Order::Open)?;
        Ok(workshop)
    }

    pub fn view(&self) -> DsWorkshopView {
        let state = lock(&self.shared);
        DsWorkshopView {
            flying: state.started.is_some().into(),
            elapsed_s: state.started.map_or(0.0, |t| t.elapsed().as_secs_f64()),
            ..state.view
        }
    }

    pub fn drone(&self, index: u32) -> Result<DsWorkshopDrone, Failure> {
        let found = lock(&self.shared).drones.get(index as usize).copied();
        found.ok_or(Failure::Argument("Drone inconnu"))
    }

    pub fn part(&self, slot: u32, index: u32) -> Result<DsWorkshopPart, Failure> {
        let state = lock(&self.shared);
        let found = state.parts.get(slot as usize);
        let found = found.and_then(|all| all.get(index as usize)).copied();
        found.ok_or(Failure::Argument("Pièce inconnue"))
    }

    pub fn attempt(&self, drone: u32, parts: [u32; 3]) -> Result<(), Failure> {
        self.drone(drone)?;
        for (slot, part) in (0..).zip(parts) {
            if part != DS_WORKSHOP_SAME {
                self.part(slot, part)?;
            }
        }
        let drone = drone as usize;
        self.send(Order::Try { drone, parts })
    }

    pub fn act(&self, action: u32) -> Result<(), Failure> {
        match action {
            DS_WORKSHOP_KEEP => self.send(Order::Keep),
            DS_WORKSHOP_VALIDATE => self.send(Order::Validate),
            DS_WORKSHOP_STOP => {
                let _state = lock(&self.shared);
                self.shared.stop.store(true, Relaxed);
                Ok(())
            }
            _ => Err(Failure::Argument("Action inconnue")),
        }
    }

    fn send(&self, order: Order) -> Result<(), Failure> {
        let mut state = lock(&self.shared);
        if state.view.busy != 0 {
            return Err(Failure::State("L'atelier travaille encore"));
        }
        // Sous verrou : un arrêt demandé juste après n'est jamais effacé.
        self.shared.stop.store(false, Relaxed);
        let flies = matches!(order, Order::Validate);
        let sent = self.orders.as_ref().is_some_and(|o| o.send(order).is_ok());
        if !sent {
            return Err(Failure::State("L'atelier s'est arrêté"));
        }
        state.started = flies.then(Instant::now);
        state.view.busy = 1;
        Ok(())
    }
}

impl Drop for DsWorkshop {
    fn drop(&mut self) {
        self.orders = None;
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(|e| e.into_inner())
}

fn empty() -> DsWorkshopView {
    DsWorkshopView {
        busy: 0,
        done: 0,
        problem: DS_WORKSHOP_OK,
        failed: 0,
        flying: 0,
        drone_count: 0,
        part_counts: [0; 3],
        drone: 0,
        parts: [DS_WORKSHOP_SAME; 3],
        kept: 0,
        has_before: 0,
        has_after: 0,
        finding_count: 0,
        reserved: 0,
        elapsed_s: 0.0,
        before: DsWorkshopReport::default(),
        after: DsWorkshopReport::default(),
        findings: Default::default(),
    }
}

/// Réponse à une demande, avec les listes qui ont pu changer.
struct Answer {
    view: DsWorkshopView,
    drones: Option<Drones>,
    parts: Option<Parts>,
}

impl Answer {
    fn failed(problem: u32) -> Self {
        Self {
            view: DsWorkshopView { problem, ..empty() },
            drones: None,
            parts: None,
        }
    }
}

/// Linux tue les vols avec le thread qui les a lancés : tout se fait dans celui-ci.
fn run(
    mut work: impl FnMut(&Order, &dyn Fn() -> bool) -> Answer,
    shared: &Shared,
    orders: &Receiver<Order>,
) {
    while let Ok(order) = orders.recv() {
        let stop = || shared.stop.load(Relaxed);
        // Un calcul qui panique ne bloque pas l'atelier : la demande suivante repart.
        let made = catch_unwind(AssertUnwindSafe(|| work(&order, &stop)));
        let mut state = lock(shared);
        let mut made = made.unwrap_or_else(|_| {
            let mut failed = Answer::failed(DS_WORKSHOP_INTERNAL);
            (failed.view.drone, failed.view.parts) = (state.view.drone, state.view.parts);
            failed
        });
        if let Some(drones) = made.drones.take() {
            state.drones = drones;
        }
        if let Some(parts) = made.parts.take() {
            state.parts = parts;
        }
        let mut next = made.view;
        next.done = state.view.done + 1;
        next.drone_count = state.drones.len() as u32;
        next.part_counts = [0, 1, 2].map(|k: usize| state.parts[k].len() as u32);
        state.started = None;
        state.view = next;
    }
}

/// Un code, jamais le texte : il peut porter un chemin de la machine.
fn problem(e: &Refusal) -> u32 {
    let Refusal::Coded { code, .. } = e else {
        return DS_WORKSHOP_PART;
    };
    match *code {
        "CHECK_FAILED" => DS_WORKSHOP_IMPOSSIBLE,
        "REV_CONFLICT" | "NOT_FOUND" => DS_WORKSHOP_CONFLICT,
        "NO_ISOLATION" => DS_WORKSHOP_NO_ISOLATION,
        "NO_PROGRAM" => DS_WORKSHOP_NO_PROGRAM,
        "STOPPED" => DS_WORKSHOP_STOPPED,
        "BUSY" => DS_WORKSHOP_BUSY,
        "LIMIT_EXCEEDED" => DS_WORKSHOP_LIMIT,
        _ => DS_WORKSHOP_FILES,
    }
}

struct Bench {
    workspace: Workspace,
    programs: Programs,
    /// Réglages Betaflight du 5 pouces livré, le modèle des copies.
    settings: PathBuf,
    limit: Duration,
    /// Identifiants des pièces, dans l'ordre montré.
    ids: [Vec<String>; 3],
    rows: Vec<Row>,
    /// Le brouillon : un rang de `rows` et des pièces.
    drone: usize,
    wanted: [u32; 3],
}

struct Row {
    base: Base,
    parts: [u32; 3],
    ready: bool,
}

type Drones = Vec<DsWorkshopDrone>;
type Parts = [Vec<DsWorkshopPart>; 3];

impl Bench {
    /// Avec les pièces montrées. La raison d'un échec porterait un chemin de la machine.
    fn open(
        data: &Path,
        programs: Programs,
        settings: PathBuf,
        limit: Duration,
    ) -> Result<(Self, Parts), u32> {
        let workspace = Workspace::open(data).map_err(|_| DS_WORKSHOP_FILES)?;
        let ids = SLOTS.map(|(_, kind)| {
            let all = workspace.catalog.entries();
            let all = all.filter(|e| e.part.kind == kind);
            all.map(|e| e.part.id.to_string()).collect::<Vec<_>>()
        });
        let parts = SLOTS.map(|(_, kind)| {
            let all = workspace.catalog.entries();
            let all = all.filter(|e| e.part.kind == kind);
            all.map(|e| part(&e.part, e.file.is_some())).collect()
        });
        let bench = Self {
            workspace,
            programs,
            settings,
            limit,
            ids,
            rows: vec![],
            drone: 0,
            wanted: [DS_WORKSHOP_SAME; 3],
        };
        Ok((bench, parts))
    }

    /// Demande, puis brouillon recalculé.
    fn obey(&mut self, order: &Order, stop: &dyn Fn() -> bool) -> Answer {
        let (mut failed, mut view, mut drones) = (0, empty(), None);
        let mut done = match *order {
            Order::Open => Ok(()),
            Order::Try { drone, parts } => {
                (self.drone, self.wanted) = (drone, parts);
                self.report(&mut view)
            }
            Order::Keep => self.keep(),
            Order::Validate => self.validate(stop).map(|parts| failed = parts),
        };
        let conflict = done == Err(DS_WORKSHOP_CONFLICT);
        if conflict {
            self.wanted = [DS_WORKSHOP_SAME; 3];
        }
        if conflict || !matches!(order, Order::Try { .. }) {
            match self.reload() {
                Ok(list) => drones = Some(list),
                Err(e) => done = done.and(Err(problem(&e))),
            }
            view = empty();
            let shown = self.report(&mut view);
            // Montage impossible faute de calcul : sa raison, pas un refus muet.
            done = match done {
                Err(DS_WORKSHOP_IMPOSSIBLE) => shown.and(done),
                _ => done.and(shown),
            };
        }
        view.problem = done.err().unwrap_or(DS_WORKSHOP_OK);
        if failed != 0 {
            (view.problem, view.failed) = (DS_WORKSHOP_FAILED, failed);
        }
        Answer {
            view,
            drones,
            parts: None,
        }
    }

    /// Relit les drones de la machine et garde le même choisi, s'il existe encore.
    fn reload(&mut self) -> Result<Drones, Refusal> {
        let chosen = self.rows.get(self.drone).map(|r| r.base.clone());
        let listed = self.workspace.list()?;
        let (mut rows, mut shown) = (vec![], vec![]);
        for name in models() {
            let sheet = hangar_core::catalog::model(name)?;
            let parts = self.ranks(&sheet);
            rows.push(Row {
                base: Base::Model(name),
                parts,
                ready: false,
            });
            shown.push(row(String::new(), &sheet.name, parts, None));
        }
        for d in listed {
            // Illisible : le menu des drones le montre, avec la raison.
            let Ok((rev, sheet)) = self.workspace.read(&d.id, None) else {
                continue;
            };
            let parts = self.ranks(&sheet);
            let check = self.workspace.playable(&d.id).ok().map(|p| p.check);
            let id = format!("{LOCAL}/{}", d.id);
            shown.push(row(id, &sheet.name, parts, check));
            rows.push(Row {
                base: Base::Drone(d.id, rev),
                parts,
                ready: check.is_some(),
            });
        }
        let same = |r: &Row| match (&r.base, &chosen) {
            (Base::Drone(a, _), Some(Base::Drone(b, _))) => a == b,
            (a, Some(b)) => a == b,
            _ => false,
        };
        self.drone = rows.iter().position(same).unwrap_or(0);
        self.rows = rows;
        Ok(shown)
    }

    /// Rang des pièces de cette fiche ; quatre moteurs différents n'en ont pas.
    fn ranks(&self, sheet: &drone_spec::Sheet) -> [u32; 3] {
        std::array::from_fn(|k| {
            let kind = SLOTS[k].1;
            let mut all = sheet.placed.iter().map(|p| &p.part);
            let mut all = all.by_ref().filter(|p| p.kind() == kind);
            let Some(first) = all.next() else {
                return DS_WORKSHOP_SAME;
            };
            let known = self.ids[k].iter().position(|id| id == first.as_str());
            let known = known.filter(|_| all.all(|p| p == first));
            known.map_or(DS_WORKSHOP_SAME, |rank| rank as u32)
        })
    }

    /// Seules les pièces qui changent.
    fn changes(&self) -> Vec<Change> {
        let now = self.rows[self.drone].parts;
        let wanted = self.wanted.into_iter().zip(now).enumerate();
        let wanted = wanted.filter(|(_, (w, now))| *w != DS_WORKSHOP_SAME && w != now);
        let change = |(k, (w, _)): (usize, (u32, u32))| Change {
            slot: SLOTS[k].0.into(),
            part: Some(self.ids[k][w as usize].clone()),
            ..Change::default()
        };
        wanted.map(change).collect()
    }

    fn keep(&mut self) -> Result<(), u32> {
        let base = &self.rows[self.drone].base;
        let kept = self.workspace.keep(base, &self.changes(), WHY);
        let id = kept.map_err(|e| problem(&e))?;
        if matches!(base, Base::Model(_)) {
            let mut own = self.settings.clone().into_os_string();
            own.push(format!("-{LOCAL}/{id}"));
            // Raté : la copie part avec les réglages calculés pour elle, et reste « jamais réglée ».
            let _ = EepromStore::new(Path::new(&own)).adopt(&EepromStore::new(&self.settings));
        }
        // Retrouvé par `reload`, à sa nouvelle révision.
        self.rows[self.drone].base = Base::Drone(id, 0);
        self.wanted = [DS_WORKSHOP_SAME; 3];
        Ok(())
    }

    /// Parties ratées : 1 batterie pleine, 2 faible.
    fn validate(&self, stop: &dyn Fn() -> bool) -> Result<u32, u32> {
        let row = &self.rows[self.drone];
        let id = match &row.base {
            Base::Drone(id, _) if row.ready && self.changes().is_empty() => id,
            _ => return Err(DS_WORKSHOP_NOT_KEPT),
        };
        // Changé ailleurs : ce n'est pas le montage montré qui volerait.
        let same = self.workspace.is_current(&row.base);
        same.map_err(|e| problem(&e))?;
        let start = Instant::now();
        let late = || start.elapsed() > self.limit;
        let flown = self
            .workspace
            .validate(id, &self.programs, &|| stop() || late());
        let flown = flown.map_err(|e| match problem(&e) {
            DS_WORKSHOP_STOPPED if !stop() => DS_WORKSHOP_TIMEOUT,
            code => code,
        })?;
        match flown.failed {
            [false, false] if !flown.reasons.is_empty() => Err(DS_WORKSHOP_NO_PROGRAM),
            [full, low] => Ok(u32::from(full) + 2 * u32::from(low)),
        }
    }

    /// Avant et après, avec ce qui ne va pas.
    fn report(&self, view: &mut DsWorkshopView) -> Result<(), u32> {
        let row = &self.rows[self.drone];
        let changes = self.changes();
        view.drone = self.drone as u32;
        view.parts = std::array::from_fn(|k| match self.wanted[k] {
            DS_WORKSHOP_SAME => row.parts[k],
            wanted => wanted,
        });
        view.kept = u32::from(row.ready && changes.is_empty());
        let preview = |changes: &[Change]| {
            let made = self.workspace.preview(&row.base, changes);
            made.map_err(|e| problem(&e))
        };
        let before = preview(&[]);
        if let Ok((b, f)) = before.as_ref().map(|b| (b, &b.flight))
            && let Some(f) = f
        {
            (view.has_before, view.before) = (1, figures(b, f));
        }
        let after = match before {
            // Une pièce manque au drone gardé : le nouveau montage s'en passe peut-être.
            Ok(_) | Err(DS_WORKSHOP_PART) if !changes.is_empty() => preview(&changes)?,
            before => before?,
        };
        let Some(flight) = after.flight.as_ref() else {
            let why = after.blocked.as_ref().ok_or(DS_WORKSHOP_PART)?;
            (view.findings[0], view.finding_count) = (self.finding(why, 1), 1);
            return Ok(());
        };
        (view.has_after, view.after) = (1, figures(&after, flight));
        let all = flight.refusals.iter().map(|p| (p, 1));
        for (p, refusal) in all.chain(flight.warnings.iter().map(|p| (p, 0))) {
            let found = self.finding(p, refusal);
            let n = view.finding_count as usize;
            // Quatre moteurs ont souvent la même raison.
            let same = |f: &DsWorkshopFinding| f.code == found.code && f.refusal == refusal;
            if n < view.findings.len() && !view.findings[..n].iter().any(same) {
                view.findings[n] = found;
                view.finding_count += 1;
            }
        }
        Ok(())
    }

    fn finding(&self, p: &Problem, refusal: u32) -> DsWorkshopFinding {
        let [value, limit] = p.shown();
        let advice = p.suggest.as_ref().and_then(|id| {
            let slot = self.ids.iter().position(|all| all.contains(id))?;
            let part = self.ids[slot].iter().position(|known| known == id)?;
            Some((slot as u32, part as u32))
        });
        let (try_slot, try_part) = advice.unwrap_or((DS_WORKSHOP_SAME, DS_WORKSHOP_SAME));
        DsWorkshopFinding {
            value,
            limit,
            code: finding_code(p.code),
            refusal,
            try_slot,
            try_part,
        }
    }
}

fn row(id: String, name: &str, parts: [u32; 3], check: Option<Check>) -> DsWorkshopDrone {
    DsWorkshopDrone {
        model: id.is_empty().into(),
        id: text(&id),
        name: text(name),
        parts,
        ready: check.is_some().into(),
        check: check.map_or(DS_CHECK_NEVER, check_code),
    }
}

fn part(p: &Part, local: bool) -> DsWorkshopPart {
    let value = |name: &str| p.params.get(name).map_or(0.0, |v| v.v);
    let names = match p.kind {
        Kind::Prop => ["diameter_m", "pitch_m", "blades"],
        Kind::Motor => ["kv_rpm_v", "", ""],
        _ => ["cells", "capacity_ah", ""],
    };
    DsWorkshopPart {
        id: text(p.id.as_str()),
        local: local.into(),
        reserved: 0,
        mass_kg: value("mass_kg"),
        values: names.map(value),
    }
}

fn figures(r: &Report, f: &Flight) -> DsWorkshopReport {
    let endurance = f.endurance_s.as_ref().map(|e| {
        let all = [&e.hover, &e.cruise, &e.freestyle, &e.race];
        all.map(|t| [t.p05, t.p95])
    });
    let hover = f.hover_command_low.zip(f.hover_command_high);
    let source = |name: &str| match name {
        "suppose" => DS_SOURCE_SUPPOSED,
        "a_caler" => DS_SOURCE_TO_CALIBRATE,
        _ => DS_SOURCE_COMPUTED,
    };
    DsWorkshopReport {
        mass_kg: r.mass_kg.v,
        thrust: f.thrust_to_weight,
        max_current_a: f.max_current_a,
        hover: hover.map_or([0.0; 2], |(low, high)| [low, high]),
        endurance_s: endurance.unwrap_or_default(),
        cells: f.cells,
        source: source(f.src).min(source(r.mass_kg.src.name())),
    }
}

/// 0 : contrôle que cette API ne connaît pas encore.
fn finding_code(code: &str) -> u32 {
    match code {
        "PROPS_TOUCH" => DS_FINDING_PROPS_TOUCH,
        "PROP_HITS" => DS_FINDING_PROP_HITS,
        "MOUNT" => DS_FINDING_MOUNT,
        "VOLTAGE" => DS_FINDING_VOLTAGE,
        "TILTED" => DS_FINDING_TILTED,
        "THRUST" => DS_FINDING_THRUST,
        "HOVER" => DS_FINDING_HOVER,
        "BATTERY_MASS" => DS_FINDING_BATTERY_MASS,
        "MOTOR_CURRENT" => DS_FINDING_MOTOR_CURRENT,
        "ESC_CURRENT" => DS_FINDING_ESC_CURRENT,
        "BATTERY_CURRENT" => DS_FINDING_BATTERY_CURRENT,
        "BALANCE" => DS_FINDING_BALANCE,
        "MACH" => DS_FINDING_MACH,
        "PROP_UNTESTED" => DS_FINDING_PROP_UNTESTED,
        "DUCTED" => DS_FINDING_DUCTED,
        "PARTS_CROSS" => DS_FINDING_PARTS_CROSS,
        "NO_BENCH" => DS_FINDING_NO_BENCH,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    /// Dossier du joueur, avec un faux programme de vol.
    struct Player(PathBuf);

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Player {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("atelier-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("betaflight"), "").unwrap();
            let p = Self(dir);
            p.flies("exit 0");
            p
        }

        fn flies(&self, script: &str) {
            let path = self.0.join("vol");
            fs::write(
                &path,
                format!("#!/bin/sh\ncd '{}'\n{script}\n", self.0.display()),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn open(&self, limit: Duration) -> DsWorkshop {
            let programs = Programs {
                headless: self.0.join("vol"),
                betaflight: self.0.join("betaflight"),
            };
            let w = DsWorkshop::limited(&self.0.join("data"), programs, "/absent".into(), limit);
            let w = w.unwrap_or_else(|e| panic!("{}", e.explain().1));
            assert_eq!(done(&w).problem, DS_WORKSHOP_OK);
            w
        }

        fn pids(&self) -> Vec<String> {
            let list = fs::read_to_string(self.0.join("pids")).unwrap_or_default();
            list.lines().map(str::to_owned).collect()
        }
    }

    const LONG: Duration = Duration::from_secs(60);
    /// Vol qui ne finit jamais.
    const ENDLESS: &str = "echo $$ >> pids\nexec sleep 60";

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < limit, "trop long : {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn done(w: &DsWorkshop) -> DsWorkshopView {
        until("demande", || w.view().busy == 0);
        w.view()
    }

    fn ask(w: &DsWorkshop, action: u32) -> DsWorkshopView {
        w.act(action).ok().unwrap();
        done(w)
    }

    fn rank(w: &DsWorkshop, slot: u32, id: &str) -> u32 {
        let all = 0..w.view().part_counts[slot as usize];
        let mut all = all.filter(|k| w.part(slot, *k).ok().unwrap().id == text(id));
        all.next().unwrap()
    }

    fn with(w: &DsWorkshop, slot: u32, id: &str) -> DsWorkshopView {
        let mut parts = [DS_WORKSHOP_SAME; 3];
        parts[slot as usize] = rank(w, slot, id);
        w.attempt(w.view().drone, parts).ok().unwrap();
        done(w)
    }

    fn alive(pid: &str) -> bool {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        !stat.is_empty() && !stat.contains(") Z ")
    }

    #[test]
    fn before_and_after_then_kept() {
        let p = Player::new("garder");
        let w = p.open(LONG);
        let v = with(&w, DS_WORKSHOP_BATTERY, "battery/generic-2200");
        assert_eq!((v.has_before, v.has_after, v.kept), (1, 1, 0));
        assert!(v.after.mass_kg > v.before.mass_kg + 0.1, "{v:?}");
        // Essayer n'écrit rien, et un brouillon ne se vérifie pas.
        assert_eq!(fs::read_dir(p.0.join("data/drones")).unwrap().count(), 0);
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).problem, DS_WORKSHOP_NOT_KEPT);
        assert_eq!(w.view().after, v.after, "le brouillon reste");

        let kept = ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!((kept.problem, kept.kept, kept.drone_count), (0, 1, 2));
        assert_eq!((kept.before, kept.after), (v.after, v.after));
        let d = w.drone(kept.drone).ok().unwrap();
        assert_eq!(d.id, text("local/generic-5in-2"));
        assert_eq!(d.name, text("5 pouces générique 2"));
        assert_eq!((d.model, d.ready, d.check), (0, 1, DS_CHECK_NEVER));
        // Le modèle n'a pas changé : une autre copie en repart.
        w.attempt(0, [DS_WORKSHOP_SAME; 3]).ok().unwrap();
        assert_eq!(done(&w).before.mass_kg, v.before.mass_kg);
        let again = ask(&w, DS_WORKSHOP_KEEP);
        let d = w.drone(again.drone).ok().unwrap();
        assert_eq!((again.drone_count, d.id), (3, text("local/generic-5in-3")));
    }

    #[test]
    fn an_impossible_build_is_never_written() {
        let p = Player::new("refus");
        let catalog = p.0.join("data/catalog");
        fs::create_dir_all(&catalog).unwrap();
        let big = include_str!("../../hangar-core/catalog/generic-prop-122.toml")
            .replace("prop/generic-122", "prop/geante")
            .replace("v = 0.127,", "v = 0.134,")
            .replace("radius_m = 0.0635", "radius_m = 0.067");
        fs::write(catalog.join("geante.toml"), big).unwrap();
        let w = p.open(LONG);
        let v = with(&w, DS_WORKSHOP_PROP, "prop/geante");
        let f = &v.findings[0];
        assert_eq!((f.refusal, f.limit), (1, 0.0), "{v:?}");
        assert!(f.code == DS_FINDING_PROP_HITS || f.code == DS_FINDING_PROPS_TOUCH);
        assert!(f.value < -1.0 && f.value > -40.0, "en mm : {f:?}");
        let advice = w.part(f.try_slot, f.try_part).ok().unwrap();
        assert!(f.try_slot == DS_WORKSHOP_PROP && advice.id != text("prop/geante"));
        let kept = ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!((kept.problem, kept.kept), (DS_WORKSHOP_IMPOSSIBLE, 0));
        assert_eq!(kept.after, v.after, "le brouillon reste");
        assert_eq!(fs::read_dir(p.0.join("data/drones")).unwrap().count(), 0);
        assert!(!p.0.join("data/built").exists());
    }

    /// Bipale : aucune hélice essayée ne lui ressemble. La raison, et une pièce qui convient.
    #[test]
    fn a_propeller_without_a_bench_says_so() {
        let p = Player::new("bipale");
        let catalog = p.0.join("data/catalog");
        fs::create_dir_all(&catalog).unwrap();
        let two = include_str!("../../hangar-core/catalog/generic-prop-122.toml")
            .replace("prop/generic-122", "prop/bipale")
            .replace("blades = { v = 3", "blades = { v = 2");
        fs::write(catalog.join("bipale.toml"), two).unwrap();
        let w = p.open(LONG);
        let tried = with(&w, DS_WORKSHOP_PROP, "prop/bipale");
        let kept = ask(&w, DS_WORKSHOP_KEEP);
        for (v, problem) in [(tried, DS_WORKSHOP_OK), (kept, DS_WORKSHOP_IMPOSSIBLE)] {
            assert_eq!((v.problem, v.kept, v.finding_count), (problem, 0, 1));
            let f = &v.findings[0];
            assert_eq!((f.code, f.refusal), (DS_FINDING_NO_BENCH, 1));
            assert_eq!(f.try_slot, DS_WORKSHOP_PROP);
            let mut parts = [DS_WORKSHOP_SAME; 3];
            parts[0] = f.try_part;
            w.attempt(0, parts).ok().unwrap();
            assert_eq!(done(&w).has_after, 1, "la pièce conseillée se calcule");
        }
        assert_eq!(fs::read_dir(p.0.join("data/drones")).unwrap().count(), 0);
    }

    /// Fichiers du jeu refusés par le système : ni copie laissée, ni drone existant changé.
    #[test]
    fn a_failed_build_leaves_nothing_behind() {
        let p = Player::new("disque");
        let w = p.open(LONG);
        ask(&w, DS_WORKSHOP_KEEP);
        let (built, aside) = (p.0.join("data/built"), p.0.join("data/cote"));
        fs::rename(&built, &aside).unwrap();
        fs::write(&built, "").unwrap();
        for _ in 0..3 {
            w.attempt(0, [DS_WORKSHOP_SAME; 3]).ok().unwrap();
            done(&w);
            let v = ask(&w, DS_WORKSHOP_KEEP);
            assert_eq!((v.problem, v.drone_count), (DS_WORKSHOP_FILES, 2));
        }
        let changed = |w: &DsWorkshop| {
            let mut parts = [DS_WORKSHOP_SAME; 3];
            parts[2] = rank(w, DS_WORKSHOP_BATTERY, "battery/generic-2200");
            w.attempt(1, parts).ok().unwrap();
            done(w);
            ask(w, DS_WORKSHOP_KEEP)
        };
        assert_eq!(changed(&w).problem, DS_WORKSHOP_FILES);
        fs::remove_file(&built).unwrap();
        fs::rename(&aside, &built).unwrap();
        let other = Workspace::open(&p.0.join("data")).unwrap();
        assert_eq!(other.read("generic-5in-2", None).unwrap().0, 1);
        assert!(other.playable("generic-5in-2").is_ok(), "il vole encore");
        // Le système accepte de nouveau : le même changement passe.
        assert_eq!((changed(&w).problem, w.view().kept), (0, 1));
        assert!(other.playable("generic-5in-2").is_ok());
    }

    #[test]
    fn a_sheet_changed_elsewhere_is_shown_not_overwritten() {
        let p = Player::new("conflit");
        let w = p.open(LONG);
        ask(&w, DS_WORKSHOP_KEEP);
        with(&w, DS_WORKSHOP_BATTERY, "battery/generic-2200");
        let other = Workspace::open(&p.0.join("data")).unwrap();
        let change = Change {
            slot: "motor".into(),
            part: Some("motor/generic-1700".into()),
            ..Change::default()
        };
        let edited = other.edit("generic-5in-2", 1, &[change], "ailleurs", false);
        assert_eq!(edited.unwrap().rev, 2);
        let v = ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!((v.problem, v.kept), (DS_WORKSHOP_CONFLICT, 0));
        assert_eq!(
            v.parts[1],
            rank(&w, DS_WORKSHOP_MOTOR, "motor/generic-1700")
        );
        assert_eq!(v.parts[2], rank(&w, DS_WORKSHOP_BATTERY, "battery/generic"));
        assert_eq!(other.read("generic-5in-2", None).unwrap().0, 2);
        // Jamais l'ancien montage en vol : à garder de nouveau.
        let old = other.playable("generic-5in-2").unwrap_err().to_string();
        assert!(old.contains("garder de nouveau"), "{old}");
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).problem, DS_WORKSHOP_NOT_KEPT);
        assert_eq!(ask(&w, DS_WORKSHOP_KEEP).kept, 1);
        assert!(other.playable("generic-5in-2").is_ok());
        // Vu dès l'essai suivant, sans attendre « Garder ».
        let edited = other.edit("generic-5in-2", 2, &[], "ailleurs", false);
        assert_eq!(edited.unwrap().rev, 3);
        let v = with(&w, DS_WORKSHOP_BATTERY, "battery/generic-1100");
        assert_eq!(v.problem, DS_WORKSHOP_CONFLICT);
    }

    #[test]
    fn a_failure_is_remembered_for_this_build_only() {
        let p = Player::new("rate");
        let w = p.open(LONG);
        ask(&w, DS_WORKSHOP_KEEP);
        let check = |w: &DsWorkshop| w.drone(w.view().drone).ok().unwrap().check;
        p.flies("case \"$*\" in *faible*) exit 1;; esac");
        let v = ask(&w, DS_WORKSHOP_VALIDATE);
        assert_eq!((v.problem, v.failed, v.kept), (DS_WORKSHOP_FAILED, 2, 1));
        assert_eq!(check(&w), DS_CHECK_FAILED);
        with(&w, DS_WORKSHOP_BATTERY, "battery/generic-1480");
        ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!(check(&w), DS_CHECK_NEVER, "autre montage");
        p.flies("exit 1");
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).failed, 3);
        p.flies("exit 0");
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).problem, DS_WORKSHOP_OK);
        assert_eq!(check(&w), DS_CHECK_FLOWN);
        // Rien n'a volé : la preuve reste.
        p.flies("exit 4");
        let v = ask(&w, DS_WORKSHOP_VALIDATE);
        assert_eq!(v.problem, DS_WORKSHOP_NO_ISOLATION);
        fs::remove_file(p.0.join("vol")).unwrap();
        let v = ask(&w, DS_WORKSHOP_VALIDATE);
        assert_eq!(v.problem, DS_WORKSHOP_NO_PROGRAM);
        assert_eq!(check(&w), DS_CHECK_FLOWN);
    }

    /// Arrêt demandé, délai, fermeture : aucun vol ne reste, et la preuve d'avant est gardée.
    #[test]
    fn no_flight_survives_the_workshop() {
        let p = Player::new("arret");
        let w = p.open(LONG);
        ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).problem, DS_WORKSHOP_OK);
        p.flies(ENDLESS);
        let proof = || {
            let built = Workspace::open(&p.0.join("data")).unwrap();
            built.playable("generic-5in-2").unwrap().check
        };
        let gone = |n: usize| {
            let pids = p.pids();
            assert_eq!(pids.len(), n);
            assert!(!pids.iter().any(|pid| alive(pid)), "un vol reste");
            assert_eq!(proof(), Check::Flown);
        };

        w.act(DS_WORKSHOP_VALIDATE).ok().unwrap();
        until("départ", || p.pids().len() == 2);
        let v = w.view();
        assert!(v.flying == 1 && v.elapsed_s > 0.0 && v.busy == 1);
        assert!(w.act(DS_WORKSHOP_KEEP).is_err(), "une demande à la fois");
        let v = ask(&w, DS_WORKSHOP_STOP);
        assert_eq!((v.problem, v.flying), (DS_WORKSHOP_STOPPED, 0));
        gone(2);

        w.act(DS_WORKSHOP_VALIDATE).ok().unwrap();
        until("départ", || p.pids().len() == 4);
        drop(w);
        gone(4);

        // Dix fois le calcul qui précède le vol : une machine chargée lance quand même les deux.
        let w = p.open(Duration::from_secs(2));
        w.attempt(1, [DS_WORKSHOP_SAME; 3]).ok().unwrap();
        done(&w);
        assert_eq!(ask(&w, DS_WORKSHOP_VALIDATE).problem, DS_WORKSHOP_TIMEOUT);
        gone(6);
    }

    #[test]
    fn a_machine_path_never_reaches_the_menus() {
        let p = Player::new("chemin");
        fs::write(p.0.join("data"), "").unwrap();
        let programs = Programs {
            headless: "/absent".into(),
            betaflight: "/absent".into(),
        };
        let w = DsWorkshop::open(&p.0.join("data"), programs, "/absent".into())
            .ok()
            .unwrap();
        let v = done(&w);
        assert_eq!((v.problem, v.drone_count), (DS_WORKSHOP_FILES, 0));
        assert_eq!(ask(&w, DS_WORKSHOP_KEEP).problem, DS_WORKSHOP_FILES);
    }

    /// La comparaison est impossible, le nouveau montage non.
    #[test]
    fn a_missing_part_can_be_replaced() {
        let p = Player::new("manque");
        let catalog = p.0.join("data/catalog");
        fs::create_dir_all(&catalog).unwrap();
        let own = include_str!("../../hangar-core/catalog/generic-battery-2200.toml")
            .replace("battery/generic-2200", "battery/perso");
        fs::write(catalog.join("perso.toml"), own).unwrap();
        let w = p.open(LONG);
        with(&w, DS_WORKSHOP_BATTERY, "battery/perso");
        assert_eq!(ask(&w, DS_WORKSHOP_KEEP).kept, 1);
        drop(w);
        fs::remove_file(catalog.join("perso.toml")).unwrap();

        let w = p.open(LONG);
        w.attempt(1, [DS_WORKSHOP_SAME; 3]).ok().unwrap();
        let v = done(&w);
        assert_eq!((v.problem, v.has_after), (DS_WORKSHOP_PART, 0));
        let v = with(&w, DS_WORKSHOP_BATTERY, "battery/generic-1480");
        assert_eq!((v.problem, v.has_before, v.has_after), (0, 0, 1), "{v:?}");
        let v = ask(&w, DS_WORKSHOP_KEEP);
        assert_eq!((v.problem, v.kept, v.has_before), (0, 1, 1));
    }

    #[test]
    fn a_panic_does_not_lock_the_workshop() {
        let mut calls = 0;
        let work = move |_: &Order, _: &dyn Fn() -> bool| {
            calls += 1;
            assert_ne!(calls, 2, "panique voulue");
            Answer::failed(DS_WORKSHOP_OK)
        };
        let w = DsWorkshop::start(work).ok().unwrap();
        assert_eq!(done(&w).problem, DS_WORKSHOP_OK);
        assert_eq!(ask(&w, DS_WORKSHOP_KEEP).problem, DS_WORKSHOP_INTERNAL);
        assert_eq!(ask(&w, DS_WORKSHOP_KEEP).problem, DS_WORKSHOP_OK);
    }
}
