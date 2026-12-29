//! Réglages Betaflight vus des menus, sans vol ni session. Betaflight reste un programme séparé,
//! lancé le temps de chaque demande.
use crate::catalog::World;
use crate::session::{Failure, check_drone, isolated, text};
use crate::types::*;
use drone_bf_link::{
    AngleSwitch, AxisRates, EepromStore, LinkError, Network, Prepared, Preset, Rates, RatesType,
    Required, SitlPaths, ThrottleLimit, Tuning, TuningError, TuningState, VersionReason,
};
use drone_runtime::catalog::DroneContent;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

enum Order {
    Apply(Tuning),
    Do { action: u32, value: u32 },
}

struct Shared {
    stop: AtomicBool,
    view: Mutex<DsTunerView>,
}

pub struct DsTuner {
    shared: Arc<Shared>,
    /// Vide seulement pendant la fermeture : le thread s'arrête quand l'envoi est fermé.
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

impl DsTuner {
    /// Réglages d'un autre monde, dans le même dossier que `start`.
    pub fn open_on(
        world: World,
        drone: &[u8],
        elf: PathBuf,
        mut workdir: PathBuf,
    ) -> Result<Self, Failure> {
        check_drone(&world, drone)?;
        workdir.push(&world.planet.id);
        // Comme au départ d'un vol. Un échec reviendra à la lecture, qui le dit au pilote.
        let _ = EepromStore::new(&workdir).follow_preset(&world.drone.settings, false);
        Self::open(world.drone, elf, workdir)
    }

    pub fn open(drone: DroneContent, elf: PathBuf, workdir: PathBuf) -> Result<Self, Failure> {
        let forced = isolated(std::env::var_os("DRONE_RESEAU").as_deref())?;
        let bench = Bench {
            // Sans isolement, l'écran le dit.
            network: match Network::own() {
                Ok(own) => Some(own),
                Err(_) if forced => None,
                Err(_) => Some(Network::Shared),
            },
            hardware: drone.params.physics_hash(),
            required: Required {
                yaw_motors_reversed: drone.params.bf_required.yaw_motors_reversed,
            },
            paths: SitlPaths {
                elf,
                settings: drone.settings,
                workdir,
            },
            state: None,
        };
        let (orders, received) = channel();
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            view: Mutex::new(bench.nothing()),
        });
        let seen = shared.clone();
        let thread = std::thread::Builder::new()
            .name("reglages".into())
            .spawn(move || run(bench, &seen, &received))
            .map_err(|e| Failure::Failed(e.to_string()))?;
        let tuner = Self {
            shared,
            orders: Some(orders),
            thread: Some(thread),
        };
        tuner.act(DS_TUNER_READ, 0)?;
        Ok(tuner)
    }

    pub fn view(&self) -> DsTunerView {
        *lock(&self.shared.view)
    }

    pub fn apply(&self, wanted: &DsTuning) -> Result<(), Failure> {
        self.send(Order::Apply(from_c(wanted)?))
    }

    pub fn act(&self, action: u32, value: u32) -> Result<(), Failure> {
        if action > DS_TUNER_REPAIR {
            return Err(Failure::Argument("Action inconnue"));
        }
        self.send(Order::Do { action, value })
    }

    fn send(&self, order: Order) -> Result<(), Failure> {
        let mut view = lock(&self.shared.view);
        if view.busy != 0 {
            return Err(Failure::State("Betaflight travaille encore"));
        }
        let sent = self.orders.as_ref().is_some_and(|o| o.send(order).is_ok());
        if !sent {
            return Err(Failure::State("La lecture des réglages s'est arrêtée"));
        }
        view.busy = 1;
        Ok(())
    }
}

/// `DS_PREPARED_*`. `own` : montage du pilote, dont les pièces changent. `world` : comme
/// `DsTuner::open_on`. Ne lit que deux petits fichiers.
pub fn prepared(drone: &DroneContent, own: bool, workdir: PathBuf, world: Option<&World>) -> u32 {
    let workdir = world.map_or(workdir.clone(), |w| workdir.join(&w.planet.id));
    let hardware = own.then(|| drone.params.physics_hash());
    match EepromStore::new(&workdir).prepared(hardware.as_deref()) {
        Prepared::Never => DS_PREPARED_NEVER,
        Prepared::Ready => DS_PREPARED_READY,
        Prepared::HardwareChanged => DS_PREPARED_CHANGED,
        Prepared::Damaged => DS_PREPARED_DAMAGED,
        Prepared::Unknown => DS_PREPARED_UNKNOWN,
    }
}

impl Drop for DsTuner {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.orders = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn lock(view: &Mutex<DsTunerView>) -> MutexGuard<'_, DsTunerView> {
    view.lock().unwrap_or_else(|e| e.into_inner())
}

fn empty() -> DsTunerView {
    DsTunerView {
        versions: Default::default(),
        version_count: 0,
        busy: 0,
        has_tuning: 0,
        tuning: DsTuning::default(),
        problem: DS_TUNING_OK,
        value: 0,
        min: 0,
        max: 0,
        done: 0,
        name: [0; 32],
        open_network: 0,
    }
}

/// Linux tue Betaflight avec le thread qui l'a lancé : tout se fait dans celui-ci.
fn run(mut bench: Bench, shared: &Shared, orders: &Receiver<Order>) {
    let stop = || shared.stop.load(Relaxed);
    while let Ok(order) = orders.recv() {
        if stop() {
            return;
        }
        let changes = !matches!(
            order,
            Order::Do {
                action: DS_TUNER_READ,
                ..
            }
        );
        let restoring = matches!(
            order,
            Order::Do {
                action: DS_TUNER_RESTORE,
                ..
            }
        );
        let result = bench.obey(order, &stop);
        let mut next = bench.view(result.as_ref().err());
        // « Réparer » n'y ferait rien : c'est la version qui ne convient pas.
        if restoring && [DS_TUNING_REQUIRED, DS_TUNING_ARM].contains(&next.problem) {
            next.problem = DS_TUNING_UNFIT_VERSION;
        }
        let mut view = lock(&shared.view);
        next.done = view.done + u32::from(changes && result.is_ok());
        *view = next;
    }
}

struct Bench {
    /// Rien : l'isolement a échoué, et `DRONE_RESEAU=isole` interdit de s'en passer.
    network: Option<Network>,
    paths: SitlPaths,
    required: Required,
    /// Empreinte du drone tel qu'il est monté.
    hardware: String,
    state: Option<TuningState>,
}

impl Bench {
    /// Rien de lu ; l'accès au réseau se sait déjà.
    fn nothing(&self) -> DsTunerView {
        DsTunerView {
            open_network: matches!(self.network, Some(Network::Shared)).into(),
            ..empty()
        }
    }

    fn obey(&mut self, order: Order, stop: &dyn Fn() -> bool) -> Result<(), LinkError> {
        let Some(network) = &self.network else {
            return Err(LinkError::Cancelled);
        };
        let (paths, required) = (&self.paths, &self.required);
        let state = match order {
            Order::Apply(wanted) => match &self.state {
                Some(state) => state.apply(network, paths, required, &wanted, stop),
                None => Err(LinkError::SettingsChanged),
            },
            Order::Do { action, value } => match action {
                DS_TUNER_RESET => TuningState::reset(network, paths, required, stop),
                DS_TUNER_RESTORE => self.restore(network, value, stop),
                DS_TUNER_REPAIR => TuningState::repair(network, paths, required, stop),
                _ => TuningState::read(network, paths, stop),
            },
        };
        match state {
            Ok(state) => {
                self.state = Some(state);
                // Le pilote voit ces réglages. Raté : le drone reste à contrôler, rien de plus.
                let _ = EepromStore::new(&self.paths.workdir).note_hardware(&self.hardware);
                Ok(())
            }
            // L'écran montre alors les vraies valeurs, et le pilote peut recommencer.
            Err(LinkError::SettingsChanged) => {
                self.state = None;
                self.state = Some(TuningState::read(network, paths, stop)?);
                Err(LinkError::SettingsChanged)
            }
            Err(e) => Err(e),
        }
    }

    fn restore(
        &self,
        network: &Network,
        number: u32,
        stop: &dyn Fn() -> bool,
    ) -> Result<TuningState, LinkError> {
        let store = EepromStore::new(&self.paths.workdir);
        let versions = store.versions()?;
        let version = versions.iter().find(|v| v.number == number);
        TuningState::restore(
            network,
            &self.paths,
            &self.required,
            version.ok_or(LinkError::SettingsChanged)?,
            stop,
        )
    }

    fn view(&self, error: Option<&LinkError>) -> DsTunerView {
        let mut out = self.nothing();
        if let Some(state) = &self.state {
            out.has_tuning = 1;
            out.tuning = to_c(&state.tuning);
        }
        let versions = EepromStore::new(&self.paths.workdir).versions();
        for (place, v) in out.versions.iter_mut().zip(versions.unwrap_or_default()) {
            let (unix_s, reason) = v.note.map_or((0, 0), |(date, why)| (date, reason(why)));
            *place = DsTuningVersion {
                unix_s,
                number: v.number,
                reason,
            };
            out.version_count += 1;
        }
        if let Some(e) = error {
            explain(e, &mut out);
            if matches!(e, LinkError::Io { .. }) && !self.paths.elf.is_file() {
                out.problem = DS_TUNING_MISSING;
            }
            if self.network.is_none() {
                out.problem = DS_TUNING_NETWORK;
            }
        }
        out
    }
}

fn reason(why: VersionReason) -> u32 {
    match why {
        VersionReason::Seen => 1,
        VersionReason::Tuning => 2,
        VersionReason::Repair => 3,
        VersionReason::Restore => 4,
        VersionReason::Reset => 5,
        VersionReason::Copied => 6,
        VersionReason::Configurator => 7,
    }
}

/// Un code et des nombres : le texte d'une erreur peut porter un chemin de la machine.
fn explain(e: &LinkError, out: &mut DsTunerView) {
    let mut name = "";
    out.problem = match e {
        LinkError::Tuning(e) => match e {
            TuningError::OutOfRange {
                name: which,
                value,
                min,
                max,
            } => {
                name = which;
                [out.value, out.min, out.max] = [*value, *min, *max].map(u32::from);
                DS_TUNING_OUT_OF_RANGE
            }
            TuningError::RatesOfAnotherType => DS_TUNING_OTHER_TYPE,
            TuningError::AngleSwitch => DS_TUNING_ANGLE_SWITCH,
            TuningError::AngleOnArm => DS_TUNING_ANGLE_ON_ARM,
            TuningError::NoFreeRange => DS_TUNING_NO_FREE_RANGE,
        },
        LinkError::Eeprom { .. } | LinkError::SettingsReset { .. } => DS_TUNING_DAMAGED,
        LinkError::Required(all) => match all.iter().find(|p| p.repairable) {
            Some(first) => {
                name = first.name;
                DS_TUNING_REQUIRED
            }
            None => DS_TUNING_ARM,
        },
        // Le port du jeu est aussi un réglage, que la réparation remet.
        LinkError::MspPortClosed => DS_TUNING_REQUIRED,
        LinkError::SettingsChanged => DS_TUNING_CHANGED,
        LinkError::SettingsBusy | LinkError::PortBusy { .. } | LinkError::FolderInUse { .. } => {
            DS_TUNING_IN_USE
        }
        LinkError::SettingNotKept { name: which, .. } => {
            name = which;
            DS_TUNING_NOT_KEPT
        }
        LinkError::ConfigRejected { .. }
        | LinkError::Crashed { .. }
        | LinkError::NotResponding
        | LinkError::Cancelled
        | LinkError::Msp(_) => DS_TUNING_BETAFLIGHT,
        LinkError::Io { .. } => DS_TUNING_FILES,
    };
    out.name = text(name);
}

fn kind(rates_type: u32) -> Result<RatesType, Failure> {
    let kind = RatesType::ALL.get(rates_type as usize).copied();
    kind.ok_or(Failure::Argument("Type de rates inconnu"))
}

pub fn preset(rates_type: u32, preset: u32, mut out: DsTuning) -> Result<DsTuning, Failure> {
    let presets = [Preset::Soft, Preset::Normal, Preset::Sharp];
    let preset = presets.get(preset as usize).copied();
    let preset = preset.ok_or(Failure::Argument("Préréglage inconnu"))?;
    out.rates_type = rates_type;
    out.axes = axes_to_c(&Rates::preset(kind(rates_type)?, preset));
    Ok(out)
}

/// Vitesse demandée manche à fond, limite comprise.
pub fn full_stick(t: &DsTuning) -> Result<[f64; 3], Failure> {
    let rates = from_c(t)?.rates;
    Ok([0, 1, 2].map(|axis| rates.deg_s(axis, 1.0)))
}

pub fn bounds(rates_type: u32) -> Result<[DsTuning; 2], Failure> {
    Ok(Tuning::bounds(kind(rates_type)?).map(|t| to_c(&t)))
}

fn axes_to_c(rates: &Rates) -> [[u32; 4]; 3] {
    let axis = |a: AxisRates| [a.rc_rate, a.srate, a.expo, a.limit].map(u32::from);
    rates.axes.map(axis)
}

fn to_c(t: &Tuning) -> DsTuning {
    let rank = |found: Option<usize>| found.unwrap_or(0) as u32;
    let switch = t.angle_switch;
    DsTuning {
        rates_type: rank(RatesType::ALL.iter().position(|k| *k == t.rates.kind)),
        axes: axes_to_c(&t.rates),
        angle_limit: t.angle_limit.into(),
        angle_gain: t.angle_p_gain.into(),
        throttle_type: rank(
            ThrottleLimit::ALL
                .iter()
                .position(|l| *l == t.throttle_limit),
        ),
        throttle_percent: t.throttle_percent.into(),
        angle_aux: switch.map_or(0, |s| s.aux.into()),
        angle_min_us: switch.map_or(0, |s| s.min_us.into()),
        angle_max_us: switch.map_or(0, |s| s.max_us.into()),
    }
}

/// Seulement la forme : les limites sont contrôlées par `Tuning::validate`, qui les explique.
fn from_c(t: &DsTuning) -> Result<Tuning, Failure> {
    let small = |v: u32| u16::try_from(v).map_err(|_| Failure::Argument("Réglage illisible"));
    let axis = |[rc_rate, srate, expo, limit]: [u32; 4]| {
        Ok(AxisRates {
            rc_rate: small(rc_rate)?,
            srate: small(srate)?,
            expo: small(expo)?,
            limit: small(limit)?,
        })
    };
    let [roll, pitch, yaw] = t.axes;
    let limit = ThrottleLimit::ALL.get(t.throttle_type as usize).copied();
    let aux = u8::try_from(t.angle_aux).map_err(|_| Failure::Argument("Voie inconnue"))?;
    let switch = AngleSwitch {
        aux,
        min_us: small(t.angle_min_us)?,
        max_us: small(t.angle_max_us)?,
    };
    Ok(Tuning {
        rates: Rates {
            kind: kind(t.rates_type)?,
            axes: [axis(roll)?, axis(pitch)?, axis(yaw)?],
        },
        angle_limit: small(t.angle_limit)?,
        angle_p_gain: small(t.angle_gain)?,
        throttle_limit: limit.ok_or(Failure::Argument("Limite de gaz inconnue"))?,
        throttle_percent: small(t.throttle_percent)?,
        angle_switch: (aux > 0).then_some(switch),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning() -> DsTuning {
        let rest = DsTuning {
            angle_limit: 45,
            angle_gain: 50,
            throttle_type: 2,
            throttle_percent: 80,
            angle_aux: 2,
            angle_min_us: 1700,
            angle_max_us: 2100,
            ..Default::default()
        };
        preset(3, 1, rest).ok().unwrap()
    }

    #[test]
    fn every_number_keeps_its_place() {
        let mut t = tuning();
        for (axis, first) in t.axes.iter_mut().zip([10, 20, 30]) {
            *axis = [first, first + 1, first + 2, first + 200];
        }
        assert_eq!(to_c(&from_c(&t).ok().unwrap()), t);
        t.angle_aux = 0;
        assert!(from_c(&t).ok().unwrap().angle_switch.is_none());
        for bad in [
            DsTuning { rates_type: 5, ..t },
            DsTuning {
                throttle_type: 3,
                ..t
            },
            DsTuning {
                angle_aux: 256,
                ..t
            },
            DsTuning {
                angle_limit: 65_536,
                ..t
            },
        ] {
            assert!(from_c(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_refused_value_comes_with_its_bounds() {
        let mut t = tuning();
        t.angle_limit = 81;
        let e = from_c(&t).ok().unwrap().validate().unwrap_err();
        let mut view = empty();
        explain(&LinkError::Tuning(e), &mut view);
        assert_eq!(view.problem, DS_TUNING_OUT_OF_RANGE);
        assert_eq!([view.value, view.min, view.max], [81, 10, 80]);
        assert_eq!(view.name, text("angle_limit"));
        // La même borne que celle proposée par l'écran.
        assert_eq!(bounds(3).ok().unwrap()[1].angle_limit, 80);
    }

    /// Le nom du fichier abîmé ne sort jamais d'ici.
    #[test]
    fn a_machine_path_never_reaches_the_menus() {
        let secret = PathBuf::from("/ailleurs/quelqu-un/eeprom.bin");
        let errors = [
            LinkError::Io {
                what: format!("Lecture de {}", secret.display()),
                source: std::io::Error::other("refusé"),
            },
            LinkError::Crashed {
                detail: secret.display().to_string(),
                log: secret.clone(),
            },
            LinkError::ConfigRejected {
                log: secret.clone(),
                lines: vec![secret.display().to_string()],
            },
        ];
        for e in errors {
            let mut view = empty();
            explain(&e, &mut view);
            assert_ne!(view.problem, DS_TUNING_OK);
            assert_eq!(view.name, [0; 32], "{e}");
        }
    }

    /// Sans Betaflight, l'écran s'ouvre quand même et dit pourquoi rien n'est lu.
    #[test]
    fn a_missing_program_is_a_problem_not_a_crash() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/tmp/reglages-absent"
        );
        let mut bench = Bench {
            network: Some(Network::Shared),
            paths: SitlPaths {
                elf: "/absent".into(),
                settings: String::new(),
                workdir: dir.into(),
            },
            hardware: String::new(),
            required: Required {
                yaw_motors_reversed: false,
            },
            state: None,
        };
        let read = Order::Do {
            action: DS_TUNER_READ,
            value: 0,
        };
        let e = bench.obey(read, &|| false).unwrap_err();
        let view = bench.view(Some(&e));
        assert_eq!((view.problem, view.has_tuning), (DS_TUNING_MISSING, 0));
    }
}
