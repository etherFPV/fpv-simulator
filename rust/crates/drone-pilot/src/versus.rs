//! La course du joueur contre des adversaires, vue du jeu : attend tout le monde, donne le signal,
//! suit chacun. Les règles sont dans [`drone_rules::Contest`] ; ici, rien n'attend jamais.
use crate::clock::{Call, Clock};
use crate::message::{Message, Pose};
use crate::opponent::Opponent;
use drone_rules::{Contest, Standing, TAKEOFF_NS};
use glam::{DQuat, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::collections::VecDeque;
use std::io;
use std::process::Command;

/// Au plus, joueur non compris (décision 44).
pub const MAX_RIVALS: usize = 3;
/// Un adversaire pas prêt si longtemps après le joueur : course sans lui [supposé].
const PATIENCE_NS: u64 = 10_000_000_000;
/// Décompte, puis une attente tirée au sort entre ces bornes [supposé].
const COUNTDOWN_NS: u64 = 3_000_000_000;
const HOLD_NS: [u64; 2] = [500_000_000, 2_000_000_000];
/// Poses gardées : une toutes les 10 ms.
pub(crate) const POSES: usize = 32;
/// Une pose se prolonge à la même vitesse, jamais plus loin : au-delà, il est montré arrêté.
const AHEAD_NS: u64 = 50_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Tout le monde n'est pas prêt.
    Waiting,
    /// Secondes entières à montrer ; 0 pendant l'attente tirée au sort.
    Countdown(u32),
    Running,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Tel que les règles l'annoncent : [`TAKEOFF_NS`] après avoir quitté le sol.
    Takeoff,
    /// Passage attendu franchi.
    Pass,
    /// Réapparition, ou sortie de la carte.
    LapLost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Signal,
    /// Le joueur a décollé avant même le décompte : le remettre au départ.
    TooEarly,
    /// Remettre le joueur au départ : le décompte recommencera, avec des adversaires relancés.
    FalseStart,
    /// Second faux départ : la course continue, il sera dernier.
    Penalty,
    /// Place perdue : abandon, panne ou machine qui refuse, avec la raison.
    Out(usize, String),
    Late(usize),
    Finished(usize),
    Over,
}

struct Rival {
    command: Command,
    opponent: Opponent,
    ready: bool,
    late: bool,
    out: bool,
    poses: VecDeque<Pose>,
}

impl Rival {
    fn launch(mut command: Command) -> io::Result<Self> {
        Ok(Self {
            opponent: Opponent::launch(&mut command)?,
            command,
            ready: false,
            late: false,
            out: false,
            poses: VecDeque::with_capacity(POSES),
        })
    }
}

/// Place 0 : le joueur ; ensuite les adversaires, dans l'ordre de leur ajout.
pub struct Versus {
    contest: Contest,
    passes: u32,
    laps: u32,
    rivals: Vec<Rival>,
    /// Arrêtés par un faux départ ; [`Versus::close`] attend aussi leur fin.
    replaced: Vec<Opponent>,
    clock: Clock,
    phase: Phase,
    /// Le joueur est prêt depuis cette date.
    ready_ns: Option<u64>,
    /// Attente tirée pour le décompte en cours.
    hold_ns: u64,
    draw: ChaCha8Rng,
    false_starts: u32,
}

impl Versus {
    /// Lance les adversaires. À appeler depuis un fil qui dure : sa fin les tue.
    pub fn launch(rivals: Vec<Command>, passes: u32, laps: u32, seed: u64) -> io::Result<Self> {
        let rivals = rivals.into_iter().map(Rival::launch);
        let rivals = rivals.collect::<io::Result<Vec<_>>>()?;
        Ok(Self {
            contest: Contest::new(1 + rivals.len(), passes, laps),
            passes,
            laps,
            rivals,
            replaced: vec![],
            clock: Clock::default(),
            phase: Phase::Waiting,
            ready_ns: None,
            hold_ns: 0,
            draw: ChaCha8Rng::seed_from_u64(seed),
            false_starts: 0,
        })
    }

    /// À chaque image. `ready` : le joueur est posé au départ et Betaflight l'armerait. `moves` :
    /// ce qu'il a fait depuis, avec les dates de [`crate::message::now_ns`].
    pub fn update(&mut self, ready: bool, moves: &[(u64, Move)], now: u64) -> Vec<News> {
        let mut news = vec![];
        for k in 0..self.rivals.len() {
            self.hear(k, &mut news);
        }
        match self.phase {
            Phase::Waiting => self.wait(ready, now, &mut news),
            Phase::Countdown(_) => {
                let left = -self.clock.time_ns(now).unwrap_or(0);
                if left <= 0 {
                    self.phase = Phase::Running;
                    news.push(News::Signal);
                } else {
                    let left = (left as u64).saturating_sub(self.hold_ns);
                    self.phase = Phase::Countdown(left.div_ceil(1_000_000_000) as u32);
                }
            }
            Phase::Running | Phase::Over => {}
        }
        for (at, what) in moves {
            self.player(*at, *what, &mut news);
        }
        let time = self.time_ns(now);
        if self.phase == Phase::Running && self.contest.is_over(time) {
            self.phase = Phase::Over;
            news.push(News::Over);
            for r in &mut self.rivals {
                r.opponent.stop();
                r.out = true;
            }
        }
        news
    }

    fn wait(&mut self, ready: bool, now: u64, news: &mut Vec<News>) {
        if !ready || self.clock.is_paused() {
            // Betaflight qui redémarre ne doit pas user la patience.
            self.ready_ns = None;
            return;
        }
        let since = now - *self.ready_ns.get_or_insert(now);
        if since > PATIENCE_NS {
            for k in 0..self.rivals.len() {
                if !self.rivals[k].ready {
                    self.drop_out(k, "pas prêt après 10 s".into(), news);
                }
            }
        }
        if self.rivals.iter().all(|r| r.ready || r.out) {
            let share = f64::from(self.draw.next_u32()) / f64::from(u32::MAX);
            self.hold_ns = HOLD_NS[0] + (share * (HOLD_NS[1] - HOLD_NS[0]) as f64) as u64;
            self.tell(Call::Start(now + COUNTDOWN_NS + self.hold_ns));
            self.phase = Phase::Countdown((COUNTDOWN_NS / 1_000_000_000) as u32);
        }
    }

    fn player(&mut self, at: u64, what: Move, news: &mut Vec<News>) {
        let Some(time) = self.clock.time_ns(at) else {
            if what == Move::Takeoff {
                news.push(News::TooEarly);
            }
            return;
        };
        match what {
            Move::Takeoff if time < TAKEOFF_NS as i64 && self.false_starts < 2 => {
                self.false_starts += 1;
                if self.false_starts == 1 {
                    // Déjà annoncé si le signal tombe dans la même image : rien de cette course
                    // ne compte plus, sauf les abandons.
                    news.retain(|n| matches!(n, News::Out(..)));
                    self.start_again(news);
                    news.push(News::FalseStart);
                } else {
                    self.contest.penalize(0);
                    news.push(News::Penalty);
                }
            }
            Move::Takeoff => {}
            Move::Pass => {
                let before = self.contest.standing(0);
                self.contest.pass(0, time.max(0) as u64);
                if self.contest.standing(0) != before {
                    news.push(News::Finished(0));
                }
            }
            Move::LapLost => self.contest.lose_lap(0),
        }
    }

    /// Un faux départ se voit après le signal : les adversaires volent peut-être déjà. Relancés,
    /// ils repartent tous du sol, sans avance.
    fn start_again(&mut self, news: &mut Vec<News>) {
        self.clock.cancel();
        self.phase = Phase::Waiting;
        self.ready_ns = None;
        self.contest = Contest::new(1 + self.rivals.len(), self.passes, self.laps);
        for k in 0..self.rivals.len() {
            let rival = &mut self.rivals[k];
            if rival.out {
                self.contest.abandon(k + 1);
                continue;
            }
            rival.opponent.stop();
            match Opponent::launch(&mut rival.command) {
                Ok(new) => {
                    let old = std::mem::replace(&mut rival.opponent, new);
                    self.replaced.push(old);
                    (rival.ready, rival.late) = (false, false);
                    rival.poses.clear();
                }
                Err(e) => self.drop_out(k, format!("pas relancé : {e}"), news),
            }
        }
    }

    fn hear(&mut self, k: usize, news: &mut Vec<News>) {
        if self.rivals[k].out {
            return;
        }
        for m in self.rivals[k].opponent.poll() {
            let rival = &mut self.rivals[k];
            match m {
                Message::Pose(p) => {
                    if rival.poses.len() == POSES {
                        rival.poses.pop_front();
                    }
                    rival.poses.push_back(p);
                }
                Message::Ready => rival.ready = true,
                Message::Late { .. } => {
                    rival.late = true;
                    news.push(News::Late(k + 1));
                }
                Message::Pass { time_s, .. } => {
                    self.contest.pass(k + 1, (time_s * 1e9).round() as u64);
                }
                Message::Arrived { .. } if self.finished(k + 1) => {
                    news.push(News::Finished(k + 1));
                }
                // Un autre parcours que le nôtre, ou après la fin de la course.
                Message::Arrived { .. } => {
                    self.drop_out(k, "arrivée hors course".into(), news);
                }
                Message::Abandoned(why) | Message::Impossible(why) => self.drop_out(k, why, news),
                // `Shape` : pour un duel seulement.
                Message::Hello(_) | Message::Flying | Message::Shape(_) => {}
            }
        }
        if let Some(why) = self.rivals[k].opponent.lost() {
            self.drop_out(k, why.into(), news);
        }
    }

    fn drop_out(&mut self, k: usize, why: String, news: &mut Vec<News>) {
        if std::mem::replace(&mut self.rivals[k].out, true) {
            return;
        }
        // Encore au sol sans être prêt : il ne partira pas tout seul plus tard.
        self.rivals[k].opponent.stop();
        self.contest.abandon(k + 1);
        news.push(News::Out(k + 1, why));
    }

    fn tell(&mut self, call: Call) {
        self.clock.hear(call);
        for r in self.rivals.iter_mut().filter(|r| !r.out) {
            r.opponent.call(call);
        }
    }

    /// Arrête ou reprend tous les drones et l'horloge. Le vol du joueur est arrêté par l'appelant.
    pub fn set_paused(&mut self, paused: bool, now: u64) {
        if paused != self.clock.is_paused() {
            self.tell(if paused {
                Call::Pause(now)
            } else {
                Call::Resume(now)
            });
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn contest(&self) -> &Contest {
        &self.contest
    }

    /// Depuis le signal, pauses exclues ; 0 avant.
    pub fn time_ns(&self, now: u64) -> u64 {
        self.clock.time_ns(now).unwrap_or(0).max(0) as u64
    }

    /// Sa machine n'a pas suivi : son temps ne vaut pas grand-chose.
    pub fn is_late(&self, seat: usize) -> bool {
        seat.checked_sub(1).is_some_and(|k| self.rivals[k].late)
    }

    /// Arrête tout et attend : aucun programme ni fil ne reste.
    pub fn close(mut self) {
        for r in &mut self.rivals {
            r.opponent.stop();
        }
        let all = self.rivals.into_iter().map(|r| r.opponent);
        all.chain(self.replaced).for_each(Opponent::close);
    }

    fn finished(&self, seat: usize) -> bool {
        matches!(self.contest.standing(seat), Standing::Finished(_))
    }

    /// Place et vitesse d'un adversaire à cette date. `None` : rien à montrer, avant sa première
    /// pose et après son arrivée ou son abandon.
    pub fn pose(&self, seat: usize, at: u64) -> Option<(Pose, DVec3)> {
        let r = &self.rivals[seat.checked_sub(1)?];
        if r.out || self.finished(seat) {
            return None;
        }
        between(&r.poses, at)
    }
}

/// Entre les deux poses qui entourent `at`, ou un peu après la dernière.
pub(crate) fn between(poses: &VecDeque<Pose>, at: u64) -> Option<(Pose, DVec3)> {
    let last = *poses.back()?;
    let after = poses.partition_point(|p| p.at_ns <= at);
    let k = after.clamp(1, poses.len().max(2) - 1);
    let Some((a, b)) = poses.get(k - 1).zip(poses.get(k)) else {
        return Some((last, DVec3::ZERO));
    };
    let at = at.clamp(a.at_ns, b.at_ns + AHEAD_NS);
    let gap_s = (b.at_ns - a.at_ns) as f64 * 1e-9;
    let velocity = (b.position - a.position) / gap_s;
    let since_s = (at - a.at_ns) as f64 * 1e-9;
    let attitude: DQuat = a.attitude.slerp(b.attitude, (since_s / gap_s).min(1.0));
    let pose = Pose {
        at_ns: at,
        position: a.position + velocity * since_s,
        attitude,
    };
    Some((pose, velocity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::now_ns;
    use std::thread::sleep;
    use std::time::Duration;

    const S: u64 = 1_000_000_000;

    fn pose(at_ns: u64, x: f64) -> Pose {
        Pose {
            at_ns,
            position: DVec3::X * x,
            attitude: DQuat::IDENTITY,
        }
    }

    #[test]
    fn a_rival_moves_smoothly_and_stops_when_its_poses_stop() {
        assert_eq!(between(&VecDeque::new(), 5), None);
        let one = VecDeque::from([pose(10, 1.0)]);
        assert_eq!(between(&one, 99).unwrap().0.position.x, 1.0);
        // 20 m/s, une pose tous les centièmes de seconde.
        let ms = 1_000_000;
        let poses = (0..5).map(|k| pose(k * 10 * ms, 0.2 * k as f64)).collect();
        for (at_ms, x) in [
            (0, 0.0),
            (15, 0.3),
            (40, 0.8),
            (55, 1.1),
            (90, 1.8),
            (900, 1.8),
        ] {
            let (p, v) = between(&poses, at_ms * ms).unwrap();
            assert!((p.position.x - x).abs() < 1e-9, "{at_ms} ms : {p:?}");
            assert!((v.x - 20.0).abs() < 1e-9);
        }
    }

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]);
        c
    }

    /// Une image toutes les 2 ms de temps vrai, sur une horloge avancée de `ahead`.
    fn until(
        v: &mut Versus,
        ahead: &mut u64,
        all: &mut Vec<News>,
        what: &str,
        ok: impl Fn(&Versus, &[News]) -> bool,
    ) {
        let limit = now_ns() + 3 * S;
        while !ok(v, all) {
            assert!(now_ns() < limit, "{what} : {all:?}, {:?}", v.phase());
            all.extend(v.update(true, &[], now_ns() + *ahead));
            sleep(Duration::from_millis(2));
        }
    }

    const READY: &str = "echo PILOTE 2; echo POSE 5 0 0 0 0 0 0 1; echo PRET;";

    /// Un adversaire arrive, un autre abandonne, le dernier plante : la course finit quand même.
    #[test]
    fn the_race_starts_together_and_survives_its_rivals() {
        let flies = |rest: &str| {
            sh(&format!(
                "{READY} read a b; test $a = DEPART && echo VOL; {rest}"
            ))
        };
        let rivals = vec![
            flies(
                "echo RETARD 1.2; echo PASSAGE 1 1; echo PASSAGE 2 2; echo PASSAGE 3 3; echo ARRIVEE 3; read c",
            ),
            flies("echo PASSAGE 1 1.5; echo ABANDON panne; read c"),
            flies("exit 1"),
        ];
        let (mut v, mut ahead, mut all) = (Versus::launch(rivals, 2, 1, 7).unwrap(), 0, vec![]);
        until(&mut v, &mut ahead, &mut all, "décompte", |v, _| {
            v.phase() != Phase::Waiting
        });
        assert_eq!(v.phase(), Phase::Countdown(3));
        ahead = 5 * S;
        until(&mut v, &mut ahead, &mut all, "nouvelles", |_, n| {
            n.len() == 5
        });
        assert!(
            all.contains(&News::Signal) && all.contains(&News::Finished(1)),
            "{all:?}"
        );
        assert!(all.contains(&News::Out(2, "panne".into())));
        assert!(all.contains(&News::Out(3, "programme arrêté".into())));
        assert!(all.contains(&News::Late(1)), "{all:?}");
        assert_eq!([0, 1, 2].map(|k| v.is_late(k)), [false, true, false]);
        let shown = [1, 2, 3].map(|k| v.pose(k, now_ns()).is_some());
        assert_eq!(shown, [false; 3], "arrivé ou sorti : plus montré");
        assert_eq!(v.phase(), Phase::Running, "le joueur vole encore");
        // Trois passages, le dernier avant 3 s : premier.
        let now = now_ns() + ahead;
        let zero = now - v.time_ns(now);
        let moves = [1, 2, 3].map(|k| (zero + k * S - S / 2, Move::Pass));
        let last = v.update(true, &moves, zero + 3 * S);
        assert_eq!(last, [News::Finished(0), News::Over]);
        assert_eq!([0, 1, 2, 3].map(|k| v.contest().rank(k)), [1, 2, 3, 4]);
        assert_eq!(v.contest().gap(1, 0), Some(S as i64 / 2));
    }

    #[test]
    fn a_rival_never_ready_is_left_behind_and_said_so() {
        let rivals = vec![
            sh("echo PILOTE 2; exec sleep 60"),
            sh(&format!("{READY} read a")),
        ];
        let mut v = Versus::launch(rivals, 2, 1, 7).unwrap();
        let (mut ahead, mut all) = (0, vec![]);
        until(&mut v, &mut ahead, &mut all, "second prêt", |v, _| {
            v.rivals[1].ready
        });
        assert_eq!(v.phase(), Phase::Waiting);
        ahead = 11 * S;
        until(&mut v, &mut ahead, &mut all, "départ sans lui", |v, _| {
            v.phase() != Phase::Waiting
        });
        assert_eq!(all, [News::Out(1, "pas prêt après 10 s".into())]);
    }

    #[test]
    fn a_false_start_begins_again_once_then_costs_the_last_place() {
        let mut v = Versus::launch(vec![sh(&format!("{READY} cat >&2"))], 2, 1, 7).unwrap();
        let (mut ahead, mut all) = (0, vec![]);
        until(&mut v, &mut ahead, &mut all, "décompte", |v, _| {
            v.phase() != Phase::Waiting
        });
        let now = now_ns();
        assert_eq!(
            v.update(true, &[(now, Move::Takeoff)], now),
            [News::FalseStart]
        );
        assert_eq!(v.phase(), Phase::Waiting);
        // Encore en l'air avant le nouveau décompte : renvoyé au départ, sans compter une faute.
        let early = v.update(false, &[(now, Move::Takeoff)], now);
        assert_eq!(early, [News::TooEarly]);
        until(&mut v, &mut ahead, &mut all, "nouveau décompte", |v, _| {
            v.phase() != Phase::Waiting
        });
        // Annoncé juste après le signal, mais le sol a été quitté avant.
        let now = now_ns();
        let signal = now + (-v.clock.time_ns(now).unwrap()) as u64;
        assert!(
            (COUNTDOWN_NS + HOLD_NS[0] - S / 10..=COUNTDOWN_NS + HOLD_NS[1])
                .contains(&(signal - now))
        );
        let early = (signal + TAKEOFF_NS - 1, Move::Takeoff);
        assert_eq!(
            v.update(true, &[early], signal + TAKEOFF_NS),
            [News::Signal, News::Penalty]
        );
        assert_eq!(v.contest().rank(0), 2);
        // Deux programmes, un seul ordre chacun : le second n'a jamais volé.
        assert_eq!(v.replaced.len(), 1);
        until(&mut v, &mut ahead, &mut all, "ordres", |v, _| {
            let heard = v.rivals[0].opponent.errors();
            let names: Vec<_> = heard
                .lines()
                .map(|l| l.split(' ').next().unwrap().to_owned())
                .collect();
            names == ["DEPART"]
        });
    }

    #[test]
    fn a_pause_reaches_everyone_and_stops_the_clock() {
        let mut v = Versus::launch(vec![sh(&format!("{READY} cat >&2"))], 2, 1, 7).unwrap();
        let (mut ahead, mut all) = (0, vec![]);
        until(&mut v, &mut ahead, &mut all, "décompte", |v, _| {
            v.phase() != Phase::Waiting
        });
        let now = now_ns();
        v.set_paused(true, now);
        v.set_paused(true, now + S);
        assert_eq!(v.update(false, &[], now + 100 * S), []);
        v.set_paused(false, now + 100 * S);
        assert!(matches!(v.phase(), Phase::Countdown(1..)));
        assert_eq!(v.update(true, &[], now + 106 * S), [News::Signal]);
        until(&mut v, &mut ahead, &mut all, "ordres", |v, _| {
            let heard = v.rivals[0].opponent.errors();
            heard.contains("\nPAUSE ") && heard.contains("\nREPRISE ") && heard.lines().count() == 3
        });
    }
}
