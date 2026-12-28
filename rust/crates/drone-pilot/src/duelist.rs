//! Ce que décide un adversaire de duel : approcher, viser, fuir. Il ne sait que ce qu'un joueur
//! saurait : ce que montre sa caméra, le tir qu'il vient de recevoir, et le décor.
use crate::aim::Eyes;
use crate::pilot::Order;
use crate::route::{ROOM_M, Routes, free};
use crate::sight::{Camera, Seen, Watch};
use drone_core::World;
use glam::{DQuat, DVec3};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::collections::VecDeque;

/// Une décision tous les dixièmes de seconde.
const DECIDE_S: f64 = 0.1;
/// Il vise entre ces distances, et veut rester à celle-ci [supposé].
const AIM_M: [f64; 2] = [5.0, 18.0];
const RANGE_M: f64 = 10.0;
/// Il approche une place à cette distance de la cible, avec cette place libre autour [supposé].
const NEAR_M: [f64; 2] = [8.0, 15.0];
const WIDE_M: f64 = 1.6;
/// Il cesse de viser si le décor est plus près que cela, là où il sera dans ce temps [supposé].
const SAFE_M: f64 = 1.0;
const AHEAD_S: f64 = 0.8;
/// Une cible vue il y a plus longtemps, en plus de sa réaction, est cachée ; puis oubliée [supposé].
const HIDDEN_S: f64 = 0.3;
const FORGET_S: f64 = 6.0;
/// Il se cache pendant ce temps [supposé].
const HIDE_S: f64 = 3.0;
/// Une étape est passée à cette distance si la suite est libre d'ici, sinon à la seconde : tourner trop
/// tôt couperait le coin d'un mur.
const PASSED_M: f64 = 0.5;
const REACHED_M: f64 = 0.1;
/// La cible a bougé : le chemin est à refaire.
const MOVED_M: f64 = 4.0;
/// En ronde, il va au moins aussi loin que cela.
const ROAM_M: f64 = 15.0;

/// Allure d'approche, en m/s [supposé].
pub fn pace(level: &str) -> Option<f64> {
    Some(match level {
        "debutant" => 3.0,
        "moyen" => 5.0,
        "bon" => 7.0,
        _ => return None,
    })
}

/// Ce qui l'entoure à cet instant.
#[derive(Clone, Copy, Debug)]
pub struct Around {
    pub time_s: f64,
    pub position: DVec3,
    pub attitude: DQuat,
    pub velocity: DVec3,
    /// Vraie place de l'autre drone : ne sert qu'à savoir si la caméra le montre.
    pub other: Option<DVec3>,
    /// D'où est venu le tir reçu, montré pendant une seconde.
    pub shot_from: Option<DVec3>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    /// Vers une place d'où voir la cible, vue ici.
    Approach(DVec3),
    Aim,
    /// Caché de ce tireur, jusqu'à cette date.
    Flee(f64),
    Roam,
}

pub struct Duelist {
    delay_s: f64,
    pace: f64,
    camera: Camera,
    world: World,
    routes: Routes,
    watch: Watch,
    rng: ChaCha8Rng,
    goal: Goal,
    path: VecDeque<DVec3>,
    decided_s: f64,
    /// D'où il croit que vient le tir reçu, et sa date : il ne réagit qu'après son retard.
    shot: Option<(DVec3, f64)>,
    shown: bool,
}

impl Duelist {
    pub fn new(
        eyes: &Eyes,
        pace: f64,
        camera: Camera,
        world: World,
        routes: Routes,
        seed: u64,
    ) -> Self {
        Self {
            delay_s: eyes.delay_s,
            pace,
            camera,
            world,
            routes,
            watch: Watch::new(eyes.delay_s),
            rng: ChaCha8Rng::seed_from_u64(seed),
            goal: Goal::Roam,
            path: VecDeque::new(),
            decided_s: f64::NEG_INFINITY,
            shot: None,
            shown: false,
        }
    }

    /// Nouveau vol : il ne sait plus où est l'autre.
    pub fn restart(&mut self) {
        self.watch.forget();
        (self.goal, self.shot) = (Goal::Roam, None);
        self.path.clear();
    }

    /// Consigne du moment ; à appeler quelques centaines de fois par seconde.
    pub fn decide(&mut self, a: &Around) -> Order {
        let sees = |t: &DVec3| self.camera.sees(&self.world, a.position, a.attitude, *t);
        self.watch.look(a.time_s, a.other.filter(sees));
        if let Some(from) = a.shot_from.filter(|_| !self.shown) {
            // L'image ne montre qu'une direction : il suppose le tireur à sa propre distance de tir.
            let toward = (from - a.position).normalize_or(DVec3::X);
            self.shot = Some((a.position + toward * RANGE_M, a.time_s));
        }
        self.shown = a.shot_from.is_some();
        let known = self.watch.known(a.time_s);
        if a.time_s - self.decided_s >= DECIDE_S {
            self.decided_s = a.time_s;
            self.choose(a, known);
        }
        if let (Goal::Aim, Some(seen)) = (self.goal, known) {
            // Le sol juste dessous ; sans sol, sa propre hauteur.
            let down = self.world.ray(a.position, a.position - DVec3::Z * 50.0);
            return Order::Aim {
                seen,
                range_m: RANGE_M,
                floor_m: a.position.z - down.unwrap_or(0.0) + SAFE_M + ROOM_M,
            };
        }
        while self.path.len() > 1 {
            let gap = a.position.distance(self.path[0]);
            let open = || free(&self.world, a.position, self.path[1], ROOM_M);
            if gap >= REACHED_M && (gap >= PASSED_M || !open()) {
                break;
            }
            self.path.pop_front();
        }
        let to = self.path.front().copied().unwrap_or(a.position);
        let recent = known.filter(|k| a.time_s - k.at_s < FORGET_S);
        Order::Go {
            to,
            pace_mps: self.pace,
            look: recent.map_or(to, |k| k.position),
        }
    }

    pub fn doing(&self) -> String {
        format!("{:?}, {} étapes", self.goal, self.path.len())
    }

    fn arrived(&self, a: &Around) -> bool {
        let last = self.path.back();
        last.is_none_or(|p| self.path.len() == 1 && a.position.distance(*p) < PASSED_M)
    }

    fn safe(&self, a: &Around) -> bool {
        free(
            &self.world,
            a.position,
            a.position + a.velocity * AHEAD_S,
            SAFE_M,
        )
    }

    fn choose(&mut self, a: &Around, known: Option<Seen>) {
        if let Some((from, _)) = self.shot.filter(|s| a.time_s - s.1 >= self.delay_s) {
            self.shot = None;
            let hidden = |p: DVec3| self.world.ray(from, p).is_some();
            let path = self.routes.path(&self.world, a.position, hidden);
            if !path.is_empty() {
                (self.goal, self.path) = (Goal::Flee(a.time_s + HIDE_S), path.into());
                return;
            }
        }
        if let Goal::Flee(until) = self.goal
            && a.time_s < until
        {
            return;
        }
        let Some(seen) = known else {
            return self.roam(a);
        };
        let age = a.time_s - seen.at_s;
        let far = a.position.distance(seen.position);
        let [near, most] = AIM_M;
        let shown = age < self.delay_s + HIDDEN_S && (near..most).contains(&far);
        if shown && self.safe(a) {
            self.goal = Goal::Aim;
            return;
        }
        if age > FORGET_S && self.arrived(a) {
            self.watch.forget();
            return self.roam(a);
        }
        if let Goal::Approach(place) = self.goal
            && place.distance(seen.position) < MOVED_M
            && !self.arrived(a)
        {
            return;
        }
        let [near, most] = NEAR_M;
        let good = |p: DVec3| {
            (near..most).contains(&p.distance(seen.position))
                && p.distance(a.position) > PASSED_M
                && self.world.is_clear(p, WIDE_M)
                && self.world.ray(p, seen.position).is_none()
        };
        let path = self.routes.path(&self.world, a.position, good);
        if path.is_empty() {
            return self.roam(a);
        }
        (self.goal, self.path) = (Goal::Approach(seen.position), path.into());
    }

    /// Fait une ronde, d'un point tiré au sort à un autre.
    fn roam(&mut self, a: &Around) {
        if self.goal == Goal::Roam && !self.arrived(a) {
            return;
        }
        self.goal = Goal::Roam;
        self.path.clear();
        for _ in 0..20 {
            let Some(count) = Some(self.routes.points.len() as u32).filter(|n| *n > 0) else {
                return;
            };
            let point = self.routes.points[(self.rng.next_u32() % count) as usize];
            if point.distance(a.position) >= ROAM_M {
                let there = |p: DVec3| p == point;
                self.path = self.routes.path(&self.world, a.position, there).into();
                return;
            }
        }
    }
}
