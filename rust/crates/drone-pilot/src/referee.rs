//! Le côté du jeu d'un duel. Trois fils : la boucle du joueur juge chaque pas ([`Bench`]), un fil à
//! part parle au programme adverse, et le jeu lit le résultat à son rythme ([`Referee`]). Aucun
//! n'attend l'adversaire ; planté ou muet, le duel s'arrête sans résultat.
use crate::message::{self, Message, Told, now_ns};
use crate::opponent::Opponent;
use crate::seat::{Shape, Watcher};
use crate::versus::{POSES, between};
use drone_core::World;
use drone_rules::{
    Cone, Duel, DuelDrone, DuelEnd, DuelEvent, DuelEvents, DuelMode, DuelView, SEATS,
};
use drone_runtime::{
    HISTORY, Orders, Phase, Pose, Session, SimCommand, Snapshot, TickOutput, Umpire,
};
use glam::DVec3;
use std::collections::VecDeque;
use std::io;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{Builder, JoinHandle, sleep};
use std::time::Duration;
use triple_buffer::triple_buffer;

/// Place du joueur, et de l'adversaire.
pub const PLAYER: usize = 0;
pub const RIVAL: usize = 1;
/// Le duel ne commence pas si Betaflight répond à moins de cette part des pas [supposé].
pub const FEWEST_REPLIES: f64 = 0.9;
/// Attente du fil qui parle à l'adversaire, entre deux lectures.
const LISTEN: Duration = Duration::from_millis(1);
/// Messages en attente vers l'adversaire, dont une part que les poses laissent libre.
const TOLD: usize = 256;
const KEPT: usize = 64;
/// Longueur d'une tranche de mesure, en pas.
const MEASURED: u64 = 1_000;
/// Du lancement au moment où les deux drones sont en jeu, hors pause. Au-delà, le duel est refusé
/// [supposé].
const START_NS: u64 = 60_000_000_000;

pub const LOST: &str = "Adversaire perdu, duel sans résultat";

/// Pourquoi ce duel ne peut pas se jouer ici. Le vol libre, lui, continue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// La boucle du joueur n'a pas la priorité temps réel.
    Priority,
    /// Betaflight du joueur ne répond pas assez souvent.
    Busy,
    /// Cette place n'est jamais entrée en jeu.
    NotReady(usize),
    /// Raison donnée par l'adversaire.
    Rival(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Duel indisponible : ")?;
        match self {
            Self::Priority => write!(
                f,
                "le système ne donne pas la priorité temps réel à ce programme"
            ),
            Self::Busy => write!(f, "l'ordinateur est trop chargé pour deux drones"),
            Self::NotReady(PLAYER) => write!(f, "votre drone n'est pas prêt après une minute"),
            Self::NotReady(_) => write!(f, "le drone adverse n'est pas prêt après une minute"),
            Self::Rival(why) => write!(f, "{why}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Running,
    Ended(DuelEnd),
}

fn total(laser: &[u8; 4]) -> u32 {
    laser.iter().map(|n| u32::from(*n)).sum()
}

/// Les règles et le décor, sans les programmes.
pub struct Court {
    pub duel: Duel,
    mode: Arc<DuelMode>,
    world: World,
    /// Place de la caméra dans chaque drone : le même modèle pour les deux.
    camera: DVec3,
    /// Les deux drones ont été en jeu : plus aucun refus.
    begun: bool,
}

impl Court {
    pub fn new(mode: Arc<DuelMode>, cone: Cone, seed: u64, world: World, camera: DVec3) -> Self {
        Self {
            duel: Duel::new(mode.clone(), cone, seed),
            mode,
            world,
            camera,
            begun: false,
        }
    }

    /// Un pas du joueur, contre la dernière pose reçue de l'adversaire : un mur cache, une pose
    /// ancienne ne sert plus.
    pub fn step(
        &mut self,
        me: (&Shape, &message::Pose),
        rival: (&Shape, &message::Pose),
        out: &mut DuelEvents,
    ) {
        let drone = |(shape, at): (&Shape, &message::Pose)| {
            shape.drone(&self.mode, self.camera, at.position, at.attitude)
        };
        let drones: [DuelDrone; SEATS] = [drone(me), drone(rival)];
        let clear = |a, b| self.world.ray(a, b).is_none();
        let age_ns = me.1.at_ns.saturating_sub(rival.1.at_ns);
        self.duel.step(&drones, age_ns, clear, out);
        self.begun |= self.duel.view().seats.iter().all(|s| !s.protected);
    }
}

/// Cadence de Betaflight avant le duel, par tranches de pas.
#[derive(Default)]
pub struct Pace {
    /// Pas et réponses au début de la tranche.
    from: (u64, u64),
    /// Tranches trop lentes de suite.
    slow: u32,
}

impl Pace {
    /// Vrai après deux tranches trop lentes de suite : un hoquet au lancement ne dit rien de la suite.
    /// `steps` et `replies` : comptés depuis le début du vol.
    pub fn too_slow(&mut self, steps: u64, replies: u64) -> bool {
        let (done, heard) = (steps - self.from.0, replies - self.from.1);
        if done >= MEASURED {
            let slow = (heard as f64) < FEWEST_REPLIES * done as f64;
            self.slow = if slow { self.slow + 1 } else { 0 };
            self.from = (steps, replies);
        }
        self.slow >= 2
    }
}

/// Temps passé avant le début, hors pause.
#[derive(Default)]
pub struct Start {
    clock_ns: Option<u64>,
    waited_ns: u64,
}

impl Start {
    /// Un duel qui ne commence pas s'arrête. À appeler à chaque image.
    pub fn late(&mut self, now_ns: u64, paused: bool) -> bool {
        let since = self.clock_ns.replace(now_ns).unwrap_or(now_ns);
        if !paused {
            self.waited_ns += now_ns.saturating_sub(since);
        }
        self.waited_ns > START_NS
    }
}

/// Vu d'un pas à l'autre par la boucle, puis lu par le jeu.
#[derive(Clone, Copy)]
struct Seen {
    duel: DuelView,
    /// Le joueur.
    me: Shape,
    begun: bool,
}

/// Demandes d'un fil aux autres.
#[derive(Default)]
struct Shared {
    /// Plus de duel : la boucle ne juge plus, l'autre fil s'arrête.
    stop: AtomicBool,
    /// L'adversaire est perdu.
    lost: AtomicBool,
    ask: AtomicBool,
    down: AtomicBool,
}

/// Dernière nouvelle de l'adversaire.
type Heard = (Option<message::Pose>, Shape);

/// L'arbitre dans la boucle du joueur : ni attente ni allocation.
struct Bench {
    court: Court,
    watcher: Watcher,
    last_step: u64,
    phase: Phase,
    rival: triple_buffer::Output<Heard>,
    /// Avec leur date.
    told: rtrb::Producer<(u64, Told)>,
    news: rtrb::Producer<DuelEvent>,
    seen: triple_buffer::Input<Seen>,
    shared: Arc<Shared>,
    /// Fini, et les hélices du joueur déjà débridées.
    freed: bool,
}

impl Umpire for Bench {
    fn step(&mut self, now: &Snapshot, out: &TickOutput, orders: &mut Orders) {
        if self.shared.stop.load(Relaxed) {
            // Gagné, refusé ou quitté : le vol libre reprend avec un drone normal.
            if !std::mem::replace(&mut self.freed, true) {
                orders.extend((0..4).map(|rotor| SimCommand::Laser { rotor, hits: 0 }));
            }
            return;
        }
        let before = std::mem::replace(&mut self.phase, now.phase);
        // Le joueur s'arrête : l'autre aussi, sinon il viserait un drone immobile.
        match (before == Phase::Paused, now.phase == Phase::Paused) {
            (false, true) => self.tell(Told::Pause),
            (true, false) => self.tell(Told::Resume),
            _ => {}
        }
        if now.phase == Phase::Respawning && before != Phase::Respawning {
            self.watcher.respawned();
        }
        if let Some(i) = out.impact {
            self.watcher.shock(i.speed);
        }
        let in_play = !self.court.duel.view().seats[PLAYER].protected;
        if self.shared.down.swap(false, Relaxed) && in_play {
            self.watcher.crash();
        }
        let me = self.watcher.shape(now, &self.court.world);
        let mut events = DuelEvents::new();
        if self.shared.lost.load(Relaxed) {
            self.court.duel.lose(&mut events);
        } else if matches!(now.phase, Phase::Flying | Phase::Respawning) {
            self.judge(now, &me, &mut events);
        }
        for e in events {
            self.apply(&e, now, orders);
            let _ = self.news.push(e);
        }
        self.seen.write(Seen {
            duel: self.court.duel.view(),
            me,
            begun: self.court.begun,
        });
        // Fini : l'adversaire et son Betaflight s'arrêtent, même si le jeu ne lit plus rien.
        if self.court.duel.view().end.is_some() {
            self.shared.stop.store(true, Relaxed);
        }
    }
}

impl Bench {
    fn judge(&mut self, now: &Snapshot, me: &Shape, events: &mut DuelEvents) {
        let p = &now.poses[HISTORY - 1];
        if p.step <= self.last_step {
            return;
        }
        self.last_step = p.step;
        let mine = message::Pose {
            at_ns: now_ns(),
            position: p.position,
            attitude: p.attitude,
        };
        // Deux cents poses par seconde ; une pose peut se perdre, jamais le reste.
        if p.step.is_multiple_of(5) && self.told.slots() > KEPT {
            self.tell(Told::Pose(mine));
        }
        let (Some(pose), shape) = *self.rival.read() else {
            return;
        };
        self.court.step((me, &mine), (&shape, &pose), events);
        if self.shared.ask.swap(false, Relaxed) {
            self.court.duel.ask(PLAYER);
        }
        if self.court.duel.view().seats[RIVAL].fallen {
            self.court.duel.ask(RIVAL);
        }
    }

    fn tell(&mut self, what: Told) {
        let _ = self.told.push((now_ns(), what));
    }

    fn apply(&mut self, e: &DuelEvent, now: &Snapshot, orders: &mut Orders) {
        match *e {
            DuelEvent::Hit { seat, rotor } => {
                if seat == RIVAL {
                    self.tell(Told::Shot(now.poses[HISTORY - 1].position));
                }
                if let Some((rotor, hits)) = rotor {
                    self.laser(seat, rotor, hits, orders);
                }
            }
            DuelEvent::Repaired { seat, .. } => {
                (0..4).for_each(|rotor| self.laser(seat, rotor, 0, orders));
            }
            DuelEvent::Respawn {
                seat: PLAYER,
                start,
            } => {
                let place = self.court.mode.starts[start];
                orders.push(SimCommand::ResetTo(Pose {
                    ground: place.ground,
                    yaw: place.yaw,
                }));
            }
            DuelEvent::Respawn { start, .. } => self.tell(Told::Respawn(start)),
            // Un point ne change rien aux drones ; la fin les débride au pas suivant.
            DuelEvent::Idle { .. } | DuelEvent::End(_) => {}
        }
    }

    fn laser(&mut self, seat: usize, rotor: u8, hits: u8, orders: &mut Orders) {
        if seat == PLAYER {
            orders.push(SimCommand::Laser { rotor, hits });
        } else {
            self.tell(Told::Laser { rotor, hits });
        }
    }
}

/// Ce que l'adversaire a dit, pour le jeu.
#[derive(Default)]
struct Status {
    heard: Heard,
    /// Les dernières, pour un mouvement fluide.
    poses: VecDeque<message::Pose>,
    refusal: Option<String>,
    why_lost: Option<&'static str>,
    pid: Option<u32>,
    delays_ns: Vec<u64>,
}

/// Le fil qui lance l'adversaire et lui parle.
struct Talk {
    rival: Opponent,
    shared: Arc<Shared>,
    status: Arc<Mutex<Status>>,
    told: rtrb::Consumer<(u64, Told)>,
    heard: triple_buffer::Input<Heard>,
    /// Hélices demandées, puis touches envoyées avec leur date et le total attendu.
    laser: [u8; 4],
    sent: Vec<(u64, u32)>,
}

impl Talk {
    fn run(mut self) {
        while !self.shared.stop.load(Relaxed) && !self.shared.lost.load(Relaxed) {
            self.listen();
            while let Ok((at_ns, what)) = self.told.pop() {
                if let Told::Laser { rotor, hits } = what {
                    self.laser[usize::from(rotor)] = hits;
                    self.sent.push((at_ns, total(&self.laser)));
                }
                self.rival.tell(&what);
            }
            sleep(LISTEN);
        }
        self.rival.close();
    }

    fn listen(&mut self) {
        let mut status = lock(&self.status);
        for m in self.rival.poll() {
            match m {
                Message::Pose(p) => {
                    status.heard.0 = Some(p);
                    if status.poses.len() == POSES {
                        status.poses.pop_front();
                    }
                    status.poses.push_back(p);
                }
                Message::Shape(s) => status.heard.1 = s,
                Message::Impossible(why) => status.refusal = Some(why),
                Message::Abandoned(_) => status.why_lost = Some("abandon"),
                _ => {}
            }
        }
        status.why_lost = status.why_lost.or(self.rival.lost());
        self.heard.write(status.heard);
        // Il dit ses hélices : la touche est donc subie.
        let felt = total(&status.heard.1.laser);
        if let Some(k) = self.sent.iter().position(|s| s.1 == felt) {
            status.delays_ns.push(now_ns() - self.sent[k].0);
            self.sent.drain(..=k);
        }
        if status.why_lost.is_some() {
            self.shared.lost.store(true, Relaxed);
        }
    }
}

fn lock(status: &Mutex<Status>) -> MutexGuard<'_, Status> {
    status.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un duel vu du jeu, qui le consulte à son rythme.
pub struct Referee {
    shared: Arc<Shared>,
    status: Arc<Mutex<Status>>,
    seen: triple_buffer::Output<Seen>,
    news: rtrb::Consumer<DuelEvent>,
    start: Start,
    pace: Pace,
    refused: Option<Refusal>,
    talk: Option<JoinHandle<()>>,
}

impl Referee {
    /// Lance l'adversaire et confie la partie à la boucle de ce vol. `rival` : son programme et ses
    /// options ; `camera` : sa place dans chaque drone.
    pub fn new(
        session: &mut Session,
        mode: Arc<DuelMode>,
        cone: Cone,
        seed: u64,
        world: World,
        camera: DVec3,
        mut rival: Command,
    ) -> io::Result<Self> {
        let court = Court::new(mode, cone, seed, world, camera);
        let first = Seen {
            duel: court.duel.view(),
            me: Shape::default(),
            begun: false,
        };
        let shared = Arc::new(Shared::default());
        let status = Arc::new(Mutex::new(Status::default()));
        let (heard_tx, heard) = triple_buffer(&Heard::default());
        let (seen_tx, seen) = triple_buffer(&first);
        let (told_tx, told) = rtrb::RingBuffer::new(TOLD);
        let (news_tx, news) = rtrb::RingBuffer::new(TOLD);
        let (tell, launched) = sync_channel(1);
        let (theirs, ours) = (shared.clone(), status.clone());
        // Le programme meurt avec le fil qui l'a lancé : celui-ci dure autant que le duel.
        let talk = Builder::new().name("adversaire".into()).spawn(move || {
            let rival = match Opponent::launch(&mut rival) {
                Ok(rival) => rival,
                Err(e) => return drop(tell.send(Err(e))),
            };
            lock(&ours).pid = rival.pid();
            let _ = tell.send(Ok(()));
            let talk = Talk {
                rival,
                shared: theirs,
                status: ours,
                told,
                heard: heard_tx,
                laser: [0; 4],
                sent: vec![],
            };
            talk.run();
        })?;
        let mut referee = Self {
            shared: shared.clone(),
            status,
            seen,
            news,
            start: Start::default(),
            pace: Pace::default(),
            refused: None,
            talk: Some(talk),
        };
        let gone = |_| io::Error::other("fil de l'adversaire arrêté");
        launched.recv().map_err(gone)??;
        let bench = Bench {
            court,
            watcher: Watcher::default(),
            last_step: 0,
            phase: Phase::Starting,
            rival: heard,
            told: told_tx,
            news: news_tx,
            seen: seen_tx,
            shared,
            freed: false,
        };
        if !session.set_umpire(Box::new(bench)) {
            referee.stop();
            return Err(io::Error::other("trop de demandes en attente"));
        }
        Ok(referee)
    }

    /// À appeler à chaque image, au rythme qu'on veut. Les événements s'ajoutent à `news` ; le joueur
    /// est déjà reposé et ses hélices bridées. Après un refus, le vol continue sans duel.
    pub fn step(
        &mut self,
        session: &mut Session,
        news: &mut Vec<DuelEvent>,
    ) -> Result<Outcome, Refusal> {
        if self.refused.is_none() {
            self.refused = self.fit(session);
        }
        if let Some(refusal) = &self.refused {
            self.shared.stop.store(true, Relaxed);
            return Err(refusal.clone());
        }
        // Lu avant les événements : la fin y est donc déjà.
        let end = self.seen.read().duel.end;
        news.extend(std::iter::from_fn(|| self.news.pop().ok()));
        Ok(end.map_or(Outcome::Running, Outcome::Ended))
    }

    /// Cette machine peut-elle tenir ce duel ? Jugé avant qu'il commence.
    fn fit(&mut self, session: &mut Session) -> Option<Refusal> {
        {
            let mut status = lock(&self.status);
            if let Some(why) = status.refusal.take() {
                return Some(Refusal::Rival(why));
            }
            // Perdu avant sa première pose.
            if status.heard.0.is_none() && status.why_lost.is_some() {
                return Some(Refusal::Rival("l'adversaire n'a pas démarré".into()));
            }
        }
        let seen = *self.seen.read();
        if seen.begun || seen.duel.end.is_some() {
            return None;
        }
        let phase = session.snapshot().phase;
        let missing = seen.duel.seats.iter().position(|s| s.protected);
        if self.start.late(now_ns(), phase == Phase::Paused) {
            return Some(Refusal::NotReady(missing.unwrap_or(RIVAL)));
        }
        if phase == Phase::Flying && session.priorities() != [drone_bf_link::Priority::Realtime; 2]
        {
            return Some(Refusal::Priority);
        }
        let stats = session.stats();
        let slow = self.pace.too_slow(stats.steps, stats.replies);
        (slow && seen.me.ready).then_some(Refusal::Busy)
    }

    /// Une demande de réapparition du joueur, suivie seulement s'il est tombé.
    pub fn ask(&self) {
        self.shared.ask.store(true, Relaxed);
    }

    /// Le joueur se dit tombé, sans choc : coincé, par exemple. Sans effet sous protection.
    pub fn crashed(&self) {
        self.shared.down.store(true, Relaxed);
    }

    pub fn view(&mut self) -> DuelView {
        self.seen.read().duel
    }

    /// État du joueur vu par l'arbitre.
    pub fn player(&mut self) -> Shape {
        self.seen.read().me
    }

    pub fn rival(&self) -> Option<message::Pose> {
        lock(&self.status).heard.0
    }

    /// Sa place et sa vitesse à cette date, pour l'image. `None` avant sa première pose.
    pub fn rival_at(&self, at_ns: u64) -> Option<(message::Pose, DVec3)> {
        between(&lock(&self.status).poses, at_ns)
    }

    pub fn rival_shape(&self) -> Shape {
        lock(&self.status).heard.1
    }

    pub fn rival_pid(&self) -> Option<u32> {
        lock(&self.status).pid
    }

    /// Délais entre une touche et l'aveu de l'adversaire.
    pub fn delays_ns(&self) -> Vec<u64> {
        lock(&self.status).delays_ns.clone()
    }

    /// Pour le journal du jeu.
    pub fn why_lost(&self) -> Option<&'static str> {
        lock(&self.status).why_lost
    }

    /// Fin du duel, et du programme adverse : une demi-seconde au plus.
    fn stop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.talk.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Referee {
    fn drop(&mut self) {
        self.stop();
    }
}
