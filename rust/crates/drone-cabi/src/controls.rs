//! Commandes vues des menus : appareils branchés, étalonnage guidé et axes. Sans vol ni session.
//!
//! Une radio est réservée tant que cet objet est ouvert : le fermer avant un vol.
use crate::session::{Failure, text};
use crate::types::*;
use drone_radio::{
    Calibration, CalibrationError, CalibrationWizard, DeviceChoice, DeviceId, DeviceInfo,
    RadioStatus, RadioThread, Switch, WizardError, WizardStep, choose_device, default_calibration,
    list_devices,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{JoinHandle, park_timeout};
use std::time::{Duration, Instant};

const SEARCH_EVERY: Duration = Duration::from_secs(1);
/// Un appareil branché répond avant [supposé].
const SILENT_S: f64 = 2.0;
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// Nom gardé dans les réglages du joueur : court, sans guillemet ni retour à la ligne.
pub fn key(id: &DeviceId) -> String {
    let plain = |c: char| {
        if c.is_control() || matches!(c, '"' | '\\') {
            '?'
        } else {
            c
        }
    };
    let name: String = id.name.chars().map(plain).take(40).collect();
    format!("{:04x}:{:04x}:{name}", id.vendor, id.product)
}

/// Ce que le joueur doit savoir (`DS_NOTE_*`), et le détail en français pour le journal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    code: u32,
    detail: String,
}

fn note(code: u32, detail: impl ToString) -> Note {
    let detail = detail.to_string();
    Note { code, detail }
}

impl From<Note> for String {
    fn from(note: Note) -> Self {
        note.detail
    }
}

/// Appareil à lire. `Ok(None)` : rien n'est branché. Jamais un autre que celui du joueur.
pub fn pick<'a>(
    devices: &'a [DeviceInfo],
    wanted: Option<&str>,
) -> Result<Option<&'a DeviceInfo>, Note> {
    let absent = || {
        Err(note(
            DS_NOTE_ABSENT,
            "Ton appareil habituel n'est pas branché : branche-le, ou choisis-en un autre dans Réglages, Commandes",
        ))
    };
    let id = match wanted {
        Some(wanted) => match devices.iter().find(|d| key(&d.id) == wanted) {
            Some(d) => Some(&d.id),
            None if devices.is_empty() => return Ok(None),
            None => return absent(),
        },
        None => {
            // Sans choix gardé, un appareil illisible ne gêne pas le seul qui se lit.
            let mut readable = devices.iter().filter(|d| d.problem.is_none());
            if let (Some(only), None) = (readable.next(), readable.next()) {
                return Ok(Some(only));
            }
            None
        }
    };
    match choose_device(devices, id) {
        DeviceChoice::Ready(d) => Ok(Some(d)),
        DeviceChoice::Nothing => Ok(None),
        DeviceChoice::Absent => absent(),
        DeviceChoice::Several => Err(note(
            DS_NOTE_SEVERAL,
            "Plusieurs appareils branchés : choisis-en un dans Réglages, Commandes",
        )),
        DeviceChoice::Twins => Err(note(
            DS_NOTE_TWINS,
            "Deux appareils du même modèle : débranches-en un",
        )),
        DeviceChoice::Unreadable(d) => Err(note(
            DS_NOTE_UNREADABLE,
            d.problem.as_deref().unwrap_or_default(),
        )),
    }
}

enum Order {
    Choose(Option<String>),
    Do { action: u32, value: u32 },
}

struct Shared {
    stop: AtomicBool,
    view: Mutex<DsControlsView>,
}

pub struct DsControls {
    shared: Arc<Shared>,
    orders: Sender<Order>,
    thread: Option<JoinHandle<()>>,
}

impl DsControls {
    pub fn open(dir: PathBuf, wanted: Option<String>) -> Result<Self, Failure> {
        let (orders, received) = channel();
        let desk = Desk::new(dir, wanted);
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            view: Mutex::new(desk.view(&RadioStatus::default())),
        });
        let seen = shared.clone();
        let thread = std::thread::Builder::new()
            .name("commandes".into())
            .spawn(move || run(desk, &seen, &received))
            .map_err(|e| Failure::Failed(e.to_string()))?;
        Ok(Self {
            shared,
            orders,
            thread: Some(thread),
        })
    }

    pub fn choose(&self, wanted: Option<String>) -> Result<(), Failure> {
        self.send(Order::Choose(wanted))
    }

    pub fn act(&self, action: u32, value: u32) -> Result<(), Failure> {
        if action > DS_CONTROL_MODE || (action == DS_CONTROL_INVERT && value > 3) {
            return Err(Failure::Argument("Action inconnue"));
        }
        self.send(Order::Do { action, value })
    }

    fn send(&self, order: Order) -> Result<(), Failure> {
        let gone = |_| Failure::State("La lecture des commandes s'est arrêtée");
        self.orders.send(order).map_err(gone)?;
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
        Ok(())
    }

    pub fn view(&self) -> DsControlsView {
        *lock(&self.shared.view)
    }
}

impl Drop for DsControls {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

fn lock(view: &Mutex<DsControlsView>) -> MutexGuard<'_, DsControlsView> {
    view.lock().unwrap_or_else(|e| e.into_inner())
}

fn run(mut desk: Desk, shared: &Shared, orders: &Receiver<Order>) {
    let start = Instant::now();
    let mut searched: Option<Instant> = None;
    let mut reading: Option<(Calibration, RadioThread)> = None;
    while !shared.stop.load(Relaxed) {
        if searched.is_none_or(|t| t.elapsed() >= SEARCH_EVERY) {
            searched = Some(Instant::now());
            match list_devices() {
                Ok(devices) => desk.found(devices),
                Err(e) => desk.note = note(DS_NOTE_SEARCH, e),
            }
        }
        for order in orders.try_iter() {
            desk.obey(order);
        }
        let wanted = desk.using.as_ref().map(|u| &u.calibration);
        if reading.as_ref().map(|(c, _)| c) != wanted {
            // L'ancien rend l'appareil avant que le nouveau ne le prenne.
            drop(reading.take());
            reading = wanted.and_then(|c| Some((c.clone(), RadioThread::spawn(c.clone()).ok()?)));
        }
        let status = reading.as_ref().map(|(_, r)| r.status());
        let status = status.unwrap_or_default();
        desk.look(&status, start.elapsed().as_secs_f64());
        *lock(&shared.view) = desk.view(&status);
        park_timeout(LOOK_EVERY);
    }
}

struct Using {
    device: DeviceInfo,
    calibration: Calibration,
    /// Étalonnage du joueur ; sinon, celui par défaut.
    saved: bool,
}

/// Tout ce qui se décide, sans thread ni appareil.
struct Desk {
    dir: PathBuf,
    wanted: Option<String>,
    devices: Vec<(DeviceInfo, u32)>,
    using: Option<Using>,
    wizard: Option<CalibrationWizard>,
    /// `DS_GESTURE_*`
    error: u32,
    connected: bool,
    /// Depuis quand l'appareil choisi ne répond pas.
    silent_since: Option<f64>,
    saves: u32,
    note: Note,
}

impl Desk {
    fn new(dir: PathBuf, wanted: Option<String>) -> Self {
        Self {
            dir,
            wanted,
            devices: Vec::new(),
            using: None,
            wizard: None,
            error: DS_GESTURE_OK,
            connected: false,
            silent_since: None,
            saves: 0,
            note: Note::default(),
        }
    }

    /// Liste relue. Pendant un étalonnage, l'appareil ne change pas, même débranché.
    fn found(&mut self, devices: Vec<DeviceInfo>) {
        // Une recherche ratée, puis réussie : la note s'en va, même pendant un étalonnage.
        let recovered = self.note.code == DS_NOTE_SEARCH;
        if recovered {
            self.note = Note::default();
        }
        let changed = !devices.iter().eq(self.devices.iter().map(|(d, _)| d));
        if changed {
            let state = |d: &DeviceInfo| match Calibration::load(&self.dir, d) {
                _ if d.problem.is_some() => DS_DEVICE_UNREADABLE,
                Ok(Some(_)) => DS_DEVICE_CALIBRATED,
                _ => DS_DEVICE_DEFAULT,
            };
            self.devices = devices
                .into_iter()
                .map(|d| {
                    let state = state(&d);
                    (d, state)
                })
                .collect();
            self.settle();
        } else if recovered {
            // La note d'avant la panne revient.
            self.settle();
        }
    }

    /// Choisit l'appareil à lire et charge son étalonnage.
    fn settle(&mut self) {
        if self.wizard.is_some() {
            return;
        }
        self.note = Note::default();
        self.silent_since = None;
        self.using = None;
        let devices: Vec<_> = self.devices.iter().map(|(d, _)| d.clone()).collect();
        let device = match pick(&devices, self.wanted.as_deref()) {
            Ok(Some(device)) => device,
            Ok(None) => return,
            Err(why) => {
                self.note = why;
                return;
            }
        };
        let saved = Calibration::load(&self.dir, device).unwrap_or_else(|e| {
            self.note = note(DS_NOTE_BAD_CALIBRATION, e);
            None
        });
        let is_saved = saved.is_some();
        match saved.map_or_else(|| default_calibration(device), Ok) {
            Ok(calibration) => {
                self.using = Some(Using {
                    device: device.clone(),
                    calibration,
                    saved: is_saved,
                });
            }
            Err(e) => self.note = note(DS_NOTE_NO_STICKS, e),
        }
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Choose(wanted) => {
                self.wizard = None;
                self.wanted = wanted;
                self.settle();
            }
            Order::Do { action, value } => self.act(action, value),
        }
    }

    fn act(&mut self, action: u32, value: u32) {
        let step = match (action, &mut self.wizard) {
            (DS_CONTROL_START, _) => {
                self.error = DS_GESTURE_OK;
                // Sans appareil lu, la note dit pourquoi : elle reste.
                if let Some(u) = &self.using {
                    self.wizard = Some(CalibrationWizard::new(&u.device, &u.calibration));
                    self.note = Note::default();
                }
                return;
            }
            (DS_CONTROL_INVERT, None) => {
                return self.change(|c| {
                    let sticks = [&mut c.roll, &mut c.pitch, &mut c.throttle, &mut c.yaw];
                    if let Some(stick) = sticks.into_iter().nth(value as usize) {
                        stick.inverted = !stick.inverted;
                    }
                });
            }
            (DS_CONTROL_DEADZONE, None) => {
                return self.change(|c| c.deadzone_percent = value.min(255) as u8);
            }
            (DS_CONTROL_MODE, None) => {
                // Une radio a son propre mode : ses axes ne sont pas ceux d'une manette.
                if self.using.as_ref().is_some_and(|u| u.device.is_gamepad()) {
                    self.change(|c| {
                        c.set_stick_mode(u8::try_from(value).unwrap_or(0));
                    });
                }
                return;
            }
            (DS_CONTROL_CANCEL, Some(_)) => {
                self.wizard = None;
                self.settle();
                return;
            }
            (DS_CONTROL_SAVE, Some(w)) => {
                if let Some(calibration) = w.calibration()
                    && self.save(&calibration, Calibration::save)
                {
                    self.wizard = None;
                    self.settle();
                }
                return;
            }
            (DS_CONTROL_CONFIRM, Some(w)) => w.confirm(),
            (DS_CONTROL_SKIP, Some(w)) if w.step().is_optional() => Ok(w.skip()),
            _ => return,
        };
        self.error = step.err().map_or(DS_GESTURE_OK, gesture);
    }

    /// Change l'étalonnage du joueur et l'enregistre. Rien ne change en cas de refus.
    fn change(&mut self, f: impl FnOnce(&mut Calibration)) {
        let Some(using) = &self.using else { return };
        if !using.saved && !using.device.is_gamepad() {
            self.note = note(DS_NOTE_CALIBRATE_FIRST, "Radio jamais étalonnée");
            return;
        }
        let mut calibration = using.calibration.clone();
        f(&mut calibration);
        if self.save(&calibration, Calibration::save_adjustment) {
            self.settle();
        }
    }

    fn save(
        &mut self,
        calibration: &Calibration,
        write: fn(&Calibration, &Path) -> Result<PathBuf, CalibrationError>,
    ) -> bool {
        if let Err(e) = write(calibration, &self.dir) {
            self.note = note(DS_NOTE_NOT_SAVED, e);
            return false;
        }
        self.saves += 1;
        for (d, state) in &mut self.devices {
            if d.id == calibration.device {
                *state = DS_DEVICE_CALIBRATED;
            }
        }
        true
    }

    /// Appareil dans la liste, mais impossible à ouvrir : le dire, jusqu'à ce qu'il réponde.
    fn listen(&mut self, connected: bool, time_s: f64) {
        if connected || self.using.is_none() {
            if connected && self.note.code == DS_NOTE_UNREADABLE {
                self.note = Note::default();
            }
            self.silent_since = None;
        } else if self.note.code == DS_NOTE_NONE
            && time_s - *self.silent_since.get_or_insert(time_s) > SILENT_S
        {
            self.note = note(DS_NOTE_UNREADABLE, "appareil branché, mais muet");
        }
    }

    /// Fait avancer l'étalonnage avec la position lue.
    fn look(&mut self, status: &RadioStatus, time_s: f64) {
        let was = std::mem::replace(&mut self.connected, status.connected);
        let Some(wizard) = &mut self.wizard else {
            return self.listen(status.connected, time_s);
        };
        if !status.connected {
            if was {
                wizard.device_lost();
                self.error = DS_GESTURE_UNPLUGGED;
            }
            return;
        }
        wizard.observe(&status.raw);
        let step = wizard.step();
        match wizard.advance(time_s) {
            Ok(next) if next != step => self.error = DS_GESTURE_OK,
            Ok(_) => {}
            Err(e) => self.error = gesture(e),
        }
    }

    fn view(&self, status: &RadioStatus) -> DsControlsView {
        let mut out = DsControlsView {
            devices: [DsDevice {
                key: [0; 176],
                name: [0; 128],
                gamepad: 0,
                state: DS_DEVICE_UNREADABLE,
            }; 8],
            device_count: self.devices.len().min(8) as u32,
            used: u32::MAX,
            has_sticks: 0,
            sticks: [0; 4],
            inverted: [0; 4],
            deadzone_percent: 0,
            stick_mode: 0,
            hands: [0; 4],
            buttons: [u32::MAX; 2],
            held: [0; 2],
            wizard_active: self.wizard.is_some().into(),
            wizard_step: DS_STEP_REST,
            wizard_optional: 0,
            wizard_error: self.error,
            saves: self.saves,
            note: self.note.code,
            detail: text(&self.note.detail),
        };
        for (i, (place, (d, state))) in out.devices.iter_mut().zip(&self.devices).enumerate() {
            *place = DsDevice {
                key: text(&key(&d.id)),
                name: text(&d.id.name),
                gamepad: d.is_gamepad().into(),
                state: *state,
            };
            if self.using.as_ref().is_some_and(|u| u.device.id == d.id) {
                out.used = i as u32;
            }
        }
        if let Some(Using {
            calibration: c,
            device,
            ..
        }) = &self.using
        {
            if device.is_gamepad() {
                out.stick_mode = c.stick_mode().unwrap_or(0).into();
                if status.connected {
                    out.hands = device
                        .hands(&status.raw)
                        .map(|v| (1000.0 * v).round() as i32);
                }
            }
            let angle = c.aux.iter().find(|a| a.number == 2).map(|a| a.source);
            for (i, switch) in [Some(c.arm), angle].into_iter().enumerate() {
                let Some(switch) = switch else { continue };
                if let Switch::Button { button } | Switch::Toggle { button } = switch {
                    out.buttons[i] = button.into();
                }
                out.held[i] = (status.connected && switch.held(&status.raw)).into();
            }
            out.inverted = [&c.roll, &c.pitch, &c.throttle, &c.yaw].map(|s| s.inverted.into());
            out.deadzone_percent = c.deadzone_percent.into();
        }
        if let Some(pilot) = status.pilot.filter(|_| status.connected) {
            let side = |us: u16| 2 * (i32::from(us) - 1500);
            out.has_sticks = 1;
            out.sticks = [
                side(pilot[0]),
                side(pilot[1]),
                i32::from(pilot[2]) - 1000,
                side(pilot[3]),
            ];
        }
        if let Some(w) = &self.wizard {
            out.wizard_step = step(w.step());
            out.wizard_optional = w.step().is_optional().into();
        }
        out
    }
}

fn step(s: WizardStep) -> u32 {
    match s {
        WizardStep::Rest => DS_STEP_REST,
        WizardStep::Extremes => DS_STEP_EXTREMES,
        WizardStep::ThrottleUp => DS_STEP_THROTTLE,
        WizardStep::YawRight => DS_STEP_YAW,
        WizardStep::PitchForward => DS_STEP_PITCH,
        WizardStep::RollRight => DS_STEP_ROLL,
        WizardStep::ArmOn => DS_STEP_ARM,
        WizardStep::AngleOn => DS_STEP_ANGLE,
        WizardStep::PauseOn => DS_STEP_PAUSE,
        WizardStep::RespawnOn => DS_STEP_RESPAWN,
        WizardStep::Done => DS_STEP_DONE,
    }
}

fn gesture(e: WizardError) -> u32 {
    match e {
        WizardError::NothingObserved => DS_GESTURE_NOTHING,
        WizardError::NotEnoughTravel => DS_GESTURE_TRAVEL,
        WizardError::NoMovement => DS_GESTURE_NONE,
        WizardError::SeveralMovements => DS_GESTURE_SEVERAL,
        WizardError::SticksNotBack => DS_GESTURE_NOT_BACK,
        WizardError::CenterTooCloseToEdge => DS_GESTURE_OFF_CENTER,
        WizardError::ArmSwitchAlreadyHigh => DS_GESTURE_ARM_HIGH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drone_radio::{AxisInfo, RawState};

    /// Radio de modèle inconnu : huit axes, seize boutons.
    fn radio(name: &str) -> DeviceInfo {
        DeviceInfo {
            id: DeviceId {
                name: name.into(),
                vendor: 0x1234,
                product: 0x5678,
            },
            path: PathBuf::new(),
            axes: (0..8)
                .map(|code| AxisInfo {
                    code,
                    min: 0,
                    max: 2047,
                })
                .collect(),
            buttons: (0x120..0x130).collect(),
            problem: None,
        }
    }

    fn folder(name: &str) -> PathBuf {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tmp/commandes");
        let dir = Path::new(root).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let entries = std::fs::read_dir(dir).into_iter().flatten();
        let mut all: Vec<_> = entries
            .map(|e| e.unwrap().path())
            .map(|p| (p.clone(), std::fs::read(p).unwrap()))
            .collect();
        all.sort();
        all
    }

    fn act(desk: &mut Desk, action: u32, value: u32) {
        desk.obey(Order::Do { action, value });
    }

    /// Montre une position puis valide.
    fn gesture(desk: &mut Desk, axes: &[(u16, i32)]) {
        show(desk, axes);
        act(desk, DS_CONTROL_CONFIRM, 0);
    }

    fn show(desk: &mut Desk, axes: &[(u16, i32)]) {
        let mut raw = RawState::default();
        // Gaz sur l'axe 0, en bas ; les trois autres manches au centre.
        for (axis, value) in [(1, 1024), (2, 1024), (3, 1024)].iter().chain(axes) {
            raw.set_axis(*axis, *value);
        }
        let status = RadioStatus {
            connected: true,
            raw,
            ..Default::default()
        };
        desk.look(&status, 0.0);
    }

    /// Radio à l'ordre inhabituel, jusqu'à la dernière étape.
    fn learned(desk: &mut Desk) {
        act(desk, DS_CONTROL_START, 0);
        gesture(desk, &[]);
        for value in [0, 2047] {
            show(desk, &[(0, value), (1, value), (2, value), (3, value)]);
        }
        gesture(desk, &[]);
        // Gaz, lacet, tangage, roulis, puis armement.
        for one in [(0, 2047), (1, 2047), (3, 2047), (2, 0), (6, 2047)] {
            gesture(desk, &[one]);
        }
        for _ in 0..3 {
            act(desk, DS_CONTROL_SKIP, 0);
        }
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.wizard_step, view.wizard_error), (DS_STEP_DONE, 0));
    }

    #[test]
    fn nothing_is_written_before_saving_and_the_axes_are_the_ones_shown() {
        let dir = folder("assistant");
        let device = radio("Radio inconnue");
        let mut desk = Desk::new(dir.clone(), None);
        desk.found(vec![device.clone()]);
        learned(&mut desk);
        assert!(files(&dir).is_empty());
        act(&mut desk, DS_CONTROL_CANCEL, 0);
        assert!(files(&dir).is_empty(), "annulé");

        learned(&mut desk);
        act(&mut desk, DS_CONTROL_SAVE, 0);
        let saved = Calibration::load(&dir, &device).unwrap().unwrap();
        let axes = [saved.roll, saved.pitch, saved.throttle, saved.yaw].map(|a| a.axis);
        assert_eq!(axes, [2, 3, 0, 1]);
        assert!(saved.roll.inverted && !saved.pitch.inverted);
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.wizard_active, view.saves), (0, 1));
        assert_eq!(view.devices[0].state, DS_DEVICE_CALIBRATED);
        assert_eq!(
            desk.using.as_ref().unwrap().calibration,
            saved,
            "lu aussitôt"
        );

        // Un second étalonnage abandonné garde le premier, au bit près.
        let before = files(&dir);
        learned(&mut desk);
        act(&mut desk, DS_CONTROL_CANCEL, 0);
        assert_eq!(files(&dir), before);
    }

    #[test]
    fn a_refused_save_says_so_and_can_be_retried() {
        let dir = folder("refus");
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&dir);
        std::fs::write(&dir, "pas un dossier").unwrap();
        let mut desk = Desk::new(dir.clone(), None);
        desk.found(vec![radio("Radio")]);
        learned(&mut desk);
        act(&mut desk, DS_CONTROL_SAVE, 0);
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.wizard_active, view.saves), (1, 0));
        assert_eq!(view.note, DS_NOTE_NOT_SAVED);
        std::fs::remove_file(&dir).unwrap();
        act(&mut desk, DS_CONTROL_SAVE, 0);
        assert_eq!(desk.view(&RadioStatus::default()).saves, 1);
    }

    #[test]
    fn an_axis_is_turned_over_only_once_known() {
        let dir = folder("axes");
        let mut desk = Desk::new(dir.clone(), None);
        desk.found(vec![radio("Radio")]);
        act(&mut desk, DS_CONTROL_INVERT, 1);
        assert!(files(&dir).is_empty());
        assert_eq!(desk.note.code, DS_NOTE_CALIBRATE_FIRST);
        learned(&mut desk);
        act(&mut desk, DS_CONTROL_SAVE, 0);
        act(&mut desk, DS_CONTROL_INVERT, 1);
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.inverted, view.note), ([1, 1, 0, 0], DS_NOTE_NONE));
        // Un autre axe, puis le premier remis à l'endroit : l'étalonnage d'origine reste à côté.
        act(&mut desk, DS_CONTROL_INVERT, 3);
        act(&mut desk, DS_CONTROL_INVERT, 1);
        let mut all = files(&dir).into_iter();
        let (_, kept) = all
            .find(|(p, _)| p.to_string_lossy().ends_with(".precedent.toml"))
            .unwrap();
        let kept = Calibration::from_toml(&String::from_utf8(kept).unwrap()).unwrap();
        assert!(kept.roll.inverted && !kept.pitch.inverted && !kept.yaw.inverted);
        // Zone morte trop grande : rien ne change.
        let before = files(&dir);
        act(&mut desk, DS_CONTROL_DEADZONE, 200);
        assert_eq!(files(&dir), before);
        assert_eq!(desk.note.code, DS_NOTE_NOT_SAVED);
    }

    #[test]
    fn a_gamepad_changes_mode_at_once_and_a_radio_never_does() {
        let dir = folder("mode");
        let mut pad = radio("Manette");
        for a in &mut pad.axes {
            a.max = 255;
        }
        pad.buttons = (0x130..=0x13e).collect();
        for code in [16, 17] {
            let (min, max) = (-1, 1);
            pad.axes.push(AxisInfo { code, min, max });
        }
        assert!(pad.is_gamepad());
        let mut desk = Desk::new(dir.clone(), None);
        desk.found(vec![pad.clone()]);
        let mode = |desk: &Desk| desk.view(&RadioStatus::default()).stick_mode;
        assert_eq!(mode(&desk), 2);
        act(&mut desk, DS_CONTROL_MODE, 1);
        assert_eq!(mode(&desk), 1);
        let saved = Calibration::load(&dir, &pad).unwrap().unwrap();
        assert_eq!((saved.throttle.axis, saved.pitch.axis), (4, 1));
        for wrong in [0, 5, 258] {
            act(&mut desk, DS_CONTROL_MODE, wrong);
            assert_eq!(mode(&desk), 1, "{wrong}");
        }
        // Triangle arme, Carré met en Angle : montrés tant qu'ils sont tenus.
        let mut status = RadioStatus {
            connected: true,
            ..Default::default()
        };
        status.raw.set_button(0x134, true);
        // Manche droit à fond vers le haut : montré là où il est, quoi qu'il commande.
        for (axis, value) in [(0, 255), (1, 255), (4, 0)] {
            status.raw.set_axis(axis, value);
        }
        let view = desk.view(&status);
        assert_eq!(view.hands, [1000, -1000, -1000, 1000]);
        assert_eq!((view.buttons, view.held), ([0x133, 0x134], [0, 1]));

        let dir = folder("mode-radio");
        let mut desk = Desk::new(dir.clone(), None);
        desk.found(vec![radio("Radio")]);
        learned(&mut desk);
        act(&mut desk, DS_CONTROL_SAVE, 0);
        // Même rangée comme une manette en mode 2, une radio garde le sien.
        desk.change(|c| {
            for (stick, axis) in [
                (&mut c.roll, 3),
                (&mut c.pitch, 4),
                (&mut c.throttle, 1),
                (&mut c.yaw, 0),
            ] {
                stick.axis = axis;
            }
            assert_eq!(c.stick_mode(), Some(2));
        });
        let before = files(&dir);
        act(&mut desk, DS_CONTROL_MODE, 1);
        assert_eq!((mode(&desk), files(&dir)), (0, before));
        // Interrupteur sur un axe : levé, sans numéro de bouton.
        status.raw.set_axis(6, 2047);
        let view = desk.view(&status);
        assert_eq!((view.buttons, view.held), ([u32::MAX; 2], [1, 0]));
    }

    /// Branché mais muet : le joueur le sait, et la note part dès que l'appareil répond.
    #[test]
    fn a_device_that_never_answers_is_told() {
        let mut desk = Desk::new(folder("muette"), None);
        desk.found(vec![radio("Radio")]);
        let silent = RadioStatus::default();
        desk.look(&silent, 10.0);
        desk.look(&silent, 11.0);
        assert_eq!(desk.note.code, DS_NOTE_NONE, "le temps de l'ouvrir");
        desk.look(&silent, 12.5);
        assert_eq!(desk.note.code, DS_NOTE_UNREADABLE);
        show(&mut desk, &[]);
        assert_eq!(desk.note.code, DS_NOTE_NONE);
        // Rien de branché : ce n'est pas une panne.
        desk.found(vec![]);
        desk.look(&silent, 20.0);
        desk.look(&silent, 30.0);
        assert_eq!(desk.note.code, DS_NOTE_NONE);
    }

    #[test]
    fn calibrating_nothing_keeps_the_reason_shown() {
        let mut desk = Desk::new(folder("absente"), Some("0000:0000:absent".into()));
        desk.found(vec![radio("Radio")]);
        let why = desk.note.clone();
        assert_eq!(why.code, DS_NOTE_ABSENT);
        act(&mut desk, DS_CONTROL_START, 0);
        assert_eq!((desk.wizard.is_none(), &desk.note), (true, &why));
    }

    /// La note cache les consignes : elle ne dure que le temps de la panne.
    #[test]
    fn a_failed_search_during_the_wizard_is_forgotten_at_the_next_one() {
        for next in ["Radio", "Autre"] {
            let mut desk = Desk::new(folder("recherche"), None);
            desk.found(vec![radio("Radio")]);
            act(&mut desk, DS_CONTROL_START, 0);
            desk.note = note(DS_NOTE_SEARCH, "panne");
            desk.found(vec![radio(next)]);
            assert_eq!((desk.wizard.is_some(), desk.note.code), (true, 0), "{next}");
        }
    }

    #[test]
    fn unplugging_during_the_wizard_starts_again_on_the_same_device() {
        let mut desk = Desk::new(folder("debranchee"), None);
        desk.found(vec![radio("Radio")]);
        act(&mut desk, DS_CONTROL_START, 0);
        gesture(&mut desk, &[]);
        assert_eq!(
            desk.view(&RadioStatus::default()).wizard_step,
            DS_STEP_EXTREMES
        );
        desk.look(&RadioStatus::default(), 1.0);
        desk.found(vec![radio("Autre")]);
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.wizard_active, view.wizard_step), (1, DS_STEP_REST));
        assert_eq!(view.wizard_error, DS_GESTURE_UNPLUGGED);
        show(&mut desk, &[]);
        let view = desk.view(&RadioStatus::default());
        assert_eq!(
            view.wizard_error, DS_GESTURE_UNPLUGGED,
            "rebranché : dit encore"
        );
        gesture(&mut desk, &[]);
        let view = desk.view(&RadioStatus::default());
        assert_eq!((view.wizard_step, view.wizard_error), (DS_STEP_EXTREMES, 0));
        assert_eq!(desk.using.as_ref().unwrap().device.id.name, "Radio");
    }

    #[test]
    fn the_chosen_device_is_never_replaced_in_silence() {
        let (a, b) = (radio("A"), radio("B \"x\"\n"));
        let both = [a.clone(), b.clone()];
        let wanted = key(&b.id);
        assert!(!wanted.contains(['"', '\n', '\\']), "{wanted}");
        assert_eq!(pick(&both, Some(&wanted)), Ok(Some(&b)));
        assert!(pick(&both, None).is_err(), "deux appareils : demander");
        assert!(pick(&both[..1], Some(&wanted)).is_err(), "absent");
        assert_eq!(pick(&[], Some(&wanted)), Ok(None), "la recherche continue");
        assert!(pick(&[a.clone(), a.clone()], Some(&key(&a.id))).is_err());
        let mut closed = a.clone();
        closed.problem = Some("accès refusé".into());
        assert_eq!(pick(&[closed.clone(), b.clone()], None), Ok(Some(&b)));
        assert_eq!(
            pick(&[closed], None),
            Err(note(DS_NOTE_UNREADABLE, "accès refusé"))
        );
    }
}
