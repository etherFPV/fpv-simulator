//! Le côté du jeu d'un duel : l'arbitre, sur l'horloge du joueur, et le programme de l'adversaire. Le
//! jeu n'attend jamais l'adversaire ; planté ou muet, le duel s'arrête sans résultat.
use crate::message::{self, Message, Told, now_ns};
use crate::opponent::Opponent;
use crate::seat::Shape;
use drone_core::World;
use drone_rules::{
    Cone, Duel, DuelDrone, DuelEnd, DuelEvent, DuelEvents, DuelMode, DuelView, SEATS,
};
use drone_runtime::{Phase, Session, Snapshot};
use glam::DVec3;
use std::sync::Arc;

/// Place du joueur, et de l'adversaire.
pub const PLAYER: usize = 0;
pub const RIVAL: usize = 1;
/// Le duel ne commence pas si Betaflight répond à moins de cette part des pas [supposé].
pub const FEWEST_REPLIES: f64 = 0.9;
/// Mesurée sur tant de pas au moins.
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
    /// Dernier appel de [`Self::late`], et temps passé avant le début, hors pause.
    clock_ns: Option<u64>,
    waited_ns: u64,
}

impl Court {
    pub fn new(mode: Arc<DuelMode>, cone: Cone, seed: u64, world: World, camera: DVec3) -> Self {
        Self {
            duel: Duel::new(mode.clone(), cone, seed),
            mode,
            world,
            camera,
            begun: false,
            clock_ns: None,
            waited_ns: 0,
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

    /// Un duel qui ne commence pas s'arrête, avec sa raison. À appeler à chaque image.
    pub fn late(&mut self, now_ns: u64, paused: bool) -> Option<Refusal> {
        if self.settled() {
            return None;
        }
        let since = self.clock_ns.replace(now_ns).unwrap_or(now_ns);
        if !paused {
            self.waited_ns += now_ns.saturating_sub(since);
        }
        let missing = self.duel.view().seats.iter().position(|s| s.protected);
        (self.waited_ns > START_NS).then(|| Refusal::NotReady(missing.unwrap_or(RIVAL)))
    }

    /// Commencé ou fini : il n'est plus temps de refuser.
    fn settled(&self) -> bool {
        self.begun || self.duel.end().is_some()
    }
}

pub struct Referee {
    court: Court,
    rival: Opponent,
    pose: Option<message::Pose>,
    shape: Shape,
    last_step: u64,
    paused: bool,
    /// Touches envoyées, avec leur date et le total attendu, puis leur délai d'arrivée.
    sent: Vec<(u64, u32)>,
    pub delays_ns: Vec<u64>,
}

impl Referee {
    pub fn new(
        mode: Arc<DuelMode>,
        cone: Cone,
        seed: u64,
        world: World,
        camera: DVec3,
        rival: Opponent,
    ) -> Self {
        Self {
            court: Court::new(mode, cone, seed, world, camera),
            rival,
            pose: None,
            shape: Shape::default(),
            last_step: 0,
            paused: false,
            sent: vec![],
            delays_ns: vec![],
        }
    }

    /// À appeler à chaque image, ou plus souvent. `me` : état du joueur, `session` : son vol, où ses
    /// hélices sont bridées. Les événements s'ajoutent à `news` ; reposer le joueur à son départ
    /// revient à l'appelant.
    pub fn step(
        &mut self,
        session: &mut Session,
        me: &Shape,
        news: &mut Vec<DuelEvent>,
    ) -> Result<Outcome, Refusal> {
        let s = *session.snapshot();
        let mut gone = false;
        for m in self.rival.poll() {
            match m {
                Message::Pose(p) => self.pose = Some(p),
                Message::Shape(s) => self.shape = s,
                Message::Impossible(why) => return Err(Refusal::Rival(why)),
                Message::Abandoned(_) => gone = true,
                _ => {}
            }
        }
        // Le joueur s'arrête : l'autre aussi, sinon il viserait un drone immobile.
        let paused = s.phase == Phase::Paused;
        if paused != self.paused {
            self.paused = paused;
            self.rival
                .tell(if paused { &Told::Pause } else { &Told::Resume });
        }
        self.fit(session, &s, me)?;
        self.arrived();
        let mut out = DuelEvents::new();
        if gone || self.rival.lost().is_some() {
            self.court.duel.lose(&mut out);
        } else if s.phase == Phase::Flying || s.phase == Phase::Respawning {
            self.judge(&s, me, session, news);
        }
        news.extend(out);
        Ok(match self.court.duel.end() {
            Some(end) => Outcome::Ended(end),
            None => Outcome::Running,
        })
    }

    /// Cette machine peut-elle tenir ce duel ? Jugé une fois, avant le premier tir possible.
    fn fit(&mut self, session: &Session, s: &Snapshot, me: &Shape) -> Result<(), Refusal> {
        if self.court.settled() {
            return Ok(());
        }
        if let Some(refusal) = self.court.late(now_ns(), self.paused) {
            return Err(refusal);
        }
        if s.phase == Phase::Flying
            && session.priorities() != [drone_bf_link::Priority::Realtime; 2]
        {
            return Err(Refusal::Priority);
        }
        let stats = session.stats();
        if stats.steps >= MEASURED && me.ready {
            let share = stats.replies as f64 / stats.steps as f64;
            if share < FEWEST_REPLIES {
                return Err(Refusal::Busy);
            }
        }
        Ok(())
    }

    /// Chaque pas nouveau du joueur, contre la dernière pose reçue.
    fn judge(
        &mut self,
        s: &Snapshot,
        me: &Shape,
        session: &mut Session,
        news: &mut Vec<DuelEvent>,
    ) {
        let now = now_ns();
        let count = s.poses.len();
        for (k, p) in s.poses.iter().enumerate() {
            if p.step <= self.last_step {
                continue;
            }
            self.last_step = p.step;
            // Une pose par pas de 1 ms, la dernière étant d'à peu près maintenant.
            let at_ns = now.saturating_sub(1_000_000 * (count - 1 - k) as u64);
            let mine = message::Pose {
                at_ns,
                position: p.position,
                attitude: p.attitude,
            };
            // Deux cents poses par seconde.
            if p.step.is_multiple_of(5) {
                self.rival.tell(&Told::Pose(mine));
            }
            let Some(rival) = self.pose else {
                continue;
            };
            let mut out = DuelEvents::new();
            self.court
                .step((me, &mine), (&self.shape, &rival), &mut out);
            if self.court.duel.view().seats[RIVAL].fallen {
                self.court.duel.ask(RIVAL);
            }
            for e in out {
                self.apply(&e, p.position, session);
                news.push(e);
            }
        }
    }

    fn apply(&mut self, e: &DuelEvent, me: DVec3, session: &mut Session) {
        match *e {
            DuelEvent::Hit { seat, rotor } => {
                if seat == RIVAL {
                    self.rival.tell(&Told::Shot(me));
                }
                if let Some((rotor, hits)) = rotor {
                    self.laser(seat, rotor, hits, session);
                }
            }
            DuelEvent::Repaired { seat, .. } => {
                (0..4).for_each(|rotor| self.laser(seat, rotor, 0, session));
            }
            DuelEvent::Respawn { seat, start } => {
                if seat == RIVAL {
                    self.rival.tell(&Told::Respawn(start));
                }
            }
            DuelEvent::End(_) => {}
        }
    }

    fn laser(&mut self, seat: usize, rotor: u8, hits: u8, session: &mut Session) {
        if seat == PLAYER {
            session.set_laser(rotor, hits);
            return;
        }
        self.rival.tell(&Told::Laser { rotor, hits });
        self.sent
            .push((now_ns(), total(&self.court.duel.view().seats[RIVAL].laser)));
    }

    /// L'adversaire dit ses hélices : la touche est donc subie.
    fn arrived(&mut self) {
        let felt = total(&self.shape.laser);
        let now = now_ns();
        if let Some(k) = self.sent.iter().position(|s| s.1 == felt) {
            self.delays_ns.push(now - self.sent[k].0);
            self.sent.drain(..=k);
        }
    }

    /// Une demande de réapparition du joueur.
    pub fn ask(&mut self) -> bool {
        self.court.duel.ask(PLAYER)
    }

    pub fn view(&self) -> DuelView {
        self.court.duel.view()
    }

    pub fn rival(&self) -> Option<message::Pose> {
        self.pose
    }

    pub fn rival_shape(&self) -> &Shape {
        &self.shape
    }

    pub fn rival_pid(&self) -> Option<u32> {
        self.rival.pid()
    }

    /// Pour le journal du jeu.
    pub fn why_lost(&self) -> Option<&'static str> {
        self.rival.lost()
    }
}
