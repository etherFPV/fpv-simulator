//! Thread de lecture : attend l'appareil, le lit, et le retrouve après un débranchement.

use crate::ARM_CHANNEL;
use crate::assembler::{Assembler, Feed};
use crate::calibration::Calibration;
use crate::device::{DeviceId, scan};
use crate::link::Link;
use crate::mapper::{Mapper, Owner};
use crate::shared::{Ack, RadioStatus, Shared};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Délai maximal avant de voir une demande ou un arrêt. Les manches, eux, réveillent le thread.
const POLL_MS: i32 = 2;
const SEARCH_PERIOD: Duration = Duration::from_millis(500);

/// Demandes de l'appelant. Chaque changement incrémente un compteur : le thread voit même
/// une demande aussitôt annulée.
#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Bit 0 : 1 pour le drone. Le reste compte les demandes.
    owner: AtomicU32,
    /// Impair : désarmement forcé.
    disarm: AtomicU32,
}

/// Lecture d'une radio en arrière-plan. S'arrête quand cette valeur est détruite.
pub struct RadioThread {
    shared: Arc<Shared>,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl RadioThread {
    /// Lit l'appareil désigné par `calibration.device`, dès qu'il est branché.
    pub fn spawn(calibration: Calibration) -> io::Result<Self> {
        calibration
            .validate()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let shared = Arc::new(Shared::default());
        let control = Arc::new(Control::default());
        let worker = Worker {
            id: calibration.device.clone(),
            gamepad: false,
            mapper: Mapper::new(calibration),
            assembler: Assembler::default(),
            status: RadioStatus::default(),
            ack: Ack::default(),
            start: Instant::now(),
            shared: shared.clone(),
            control: control.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("radio".into())
            .spawn(move || worker.run())?;
        Ok(Self {
            shared,
            control,
            thread: Some(thread),
        })
    }

    /// Dernier état, sans verrou ni attente : utilisable dans la boucle à 1 kHz.
    pub fn status(&self) -> RadioStatus {
        let disarm = self.control.disarm.load(Ordering::Acquire);
        let owner = self.control.owner.load(Ordering::Acquire);
        let (mut status, ack) = self.shared.read();
        if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            // Thread mort : son dernier état ne doit pas continuer à piloter.
            return RadioStatus::default();
        }
        status.owner_pending = ack.owner != owner;
        // Le désarmement forcé agit tout de suite, sans attendre le thread.
        if (disarm % 2 == 1 || ack.disarm != disarm)
            && let Some(channels) = &mut status.channels
        {
            channels[ARM_CHANNEL] = 1000;
        }
        status
    }

    /// Demande un changement de destinataire. Le résultat se lit dans [`RadioStatus`] :
    /// `owner_pending` retombe, puis `owner` a changé ou `owner_refusal` dit pourquoi.
    pub fn request_owner(&self, owner: Owner) {
        let next = |n: u32| Some((n | 1).wrapping_add(1) | u32::from(owner == Owner::Drone));
        let _ = self
            .control
            .owner
            .try_update(Ordering::AcqRel, Ordering::Acquire, next);
        self.wake();
    }

    /// Force la voie d'armement au repos, avec effet immédiat, puis la libère.
    pub fn force_disarm(&self, forced: bool) {
        let next = |n: u32| ((n % 2 == 1) != forced).then(|| n.wrapping_add(1));
        let _ = self
            .control
            .disarm
            .try_update(Ordering::AcqRel, Ordering::Acquire, next);
        self.wake();
    }

    /// Arrête le thread et rend l'appareil au système.
    pub fn stop(self) {}

    fn wake(&self) {
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for RadioThread {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Release);
        self.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    id: DeviceId,
    gamepad: bool,
    mapper: Mapper,
    assembler: Assembler,
    status: RadioStatus,
    ack: Ack,
    start: Instant,
    shared: Arc<Shared>,
    control: Arc<Control>,
}

impl Worker {
    fn run(mut self) {
        while !self.stopped() {
            if let Some(link) = self.connect() {
                // La fin de session est un débranchement ou une demande d'arrêt.
                let _ = self.session(link);
                self.mapper.device_lost();
                self.assembler = Assembler::default();
                self.status = RadioStatus::default();
            }
            self.publish();
            self.pause_before_search();
        }
    }

    fn stopped(&self) -> bool {
        self.control.stop.load(Ordering::Acquire)
    }

    fn connect(&mut self) -> Option<Link> {
        let device = scan().ok()?.into_iter().find(|d| d.id == self.id);
        let opened: Option<io::Result<Link>> = device.map(|mut d| {
            let link = Link::open(&d.path)?;
            d.axes = link.axes()?;
            self.gamepad = d.is_gamepad();
            Ok(link)
        });
        self.status.access_denied = matches!(
            &opened,
            Some(Err(e)) if e.kind() == io::ErrorKind::PermissionDenied
        );
        opened?.ok()
    }

    fn pause_before_search(&mut self) {
        let start = Instant::now();
        while !self.stopped() && start.elapsed() < SEARCH_PERIOD {
            std::thread::park_timeout(SEARCH_PERIOD.saturating_sub(start.elapsed()));
            if self.handle_requests() {
                self.publish();
            }
        }
    }

    fn session(&mut self, mut link: Link) -> io::Result<()> {
        // Une manette sert aussi aux menus et à la pause : le jeu doit la lire en vol.
        self.status.grabbed = !self.gamepad && link.grab();
        self.status.fuzz_cleared = link.clear_fuzz();
        self.assembler.raw = link.read_state()?;
        self.status.connected = true;
        self.publish();
        while !self.stopped() {
            let ready = link.wait(POLL_MS)?;
            if ready {
                self.read_events(&mut link)?;
            }
            if self.handle_requests() || ready {
                self.publish();
            }
        }
        Ok(())
    }

    fn read_events(&mut self, link: &mut Link) -> io::Result<()> {
        let mut resync = false;
        link.drain(
            |kind, code, value| match self.assembler.feed(kind, code, value) {
                // Chaque rapport passe par le mapper : un appui bref ne se perd pas.
                Feed::Report => {
                    self.mapper.channels(&self.assembler.raw);
                    let time_s = self.start.elapsed().as_secs_f64();
                    self.mapper.count_presses(&self.assembler.raw, time_s);
                }
                Feed::Resync => resync = true,
                Feed::Pending => {}
            },
        )?;
        if resync {
            self.assembler.raw = link.read_state()?;
        }
        Ok(())
    }

    /// Vrai si une demande a été traitée.
    fn handle_requests(&mut self) -> bool {
        let now = Ack {
            owner: self.control.owner.load(Ordering::Acquire),
            disarm: self.control.disarm.load(Ordering::Acquire),
        };
        if now == self.ack {
            return false;
        }
        if now.disarm != self.ack.disarm {
            // Passer par « forcé » même si la demande est déjà relâchée.
            self.mapper.force_disarm(true);
            self.mapper.force_disarm(now.disarm % 2 == 1);
        }
        if now.owner != self.ack.owner {
            let owner = if now.owner % 2 == 1 {
                Owner::Drone
            } else {
                Owner::Menu
            };
            self.status.owner_refusal = self.mapper.set_owner(owner).err();
        }
        self.ack = now;
        true
    }

    fn publish(&mut self) {
        let raw = self.assembler.raw;
        self.status.raw = raw;
        if self.status.connected {
            let time_s = self.start.elapsed().as_secs_f64();
            self.mapper.count_presses(&raw, time_s);
        }
        self.status.channels = self.status.connected.then(|| self.mapper.channels(&raw));
        self.status.owner = self.mapper.owner();
        self.status.arm_block = self.mapper.arm_block();
        self.status.throttle_us = self.mapper.throttle().unwrap_or(0);
        self.status.held_throttle_us = self.mapper.held_throttle().unwrap_or(0);
        self.status.pilot = self.mapper.pilot();
        self.status.resume_block = self.mapper.resume_block();
        self.status.resume_disarms = self.mapper.resume_disarms();
        [self.status.pause_presses, self.status.respawn_presses] = self.mapper.presses();
        self.shared.publish(&self.status, self.ack);
    }
}
