//! Parcours et vols fabriqués.
#![allow(dead_code)] // chaque essai n'en utilise qu'une partie
use drone_course::{Course, Direction, Gate, GateKind, Pass, Start};
use drone_rules::*;
use glam::DVec3;
use std::sync::Arc;

const RACE: &str =
    include_str!("../../../../../extensions/etherfpv.base/data/modes/contre-la-montre.toml");
const FREE: &str =
    include_str!("../../../../../extensions/etherfpv.base/data/modes/vol-libre.toml");

/// Portique de 2 m sur 2 m.
pub fn gate(id: &str, center: DVec3, azimuth_deg: f64) -> Gate {
    Gate {
        id: id.into(),
        kind: GateKind::Gate,
        center_m: center.to_array(),
        azimuth_deg,
        tilt_deg: 0.0,
        width_m: 2.0,
        height_m: 2.0,
        side: None,
    }
}

/// Chaque portique une fois, dans l'ordre et dans son sens. Ligne : le premier.
pub fn course(gates: Vec<Gate>) -> Course {
    let pass = |g: &Gate| Pass {
        gate: g.id.clone(),
        direction: Direction::Forward,
    };
    let course = Course {
        schema: 1,
        start: Start {
            position_m: [0.0; 3],
            azimuth_deg: 0.0,
        },
        passes: gates.iter().map(pass).collect(),
        default_laps: u32::from(!gates.is_empty()),
        gates,
        finish: 0,
    };
    course.validate().unwrap();
    course
}

pub const ZONE: Zone = Zone {
    min: [-100.0, -100.0],
    max: [100.0, 100.0],
};

pub fn game(kind: Kind, course: Course, zone: Option<Zone>) -> Game {
    let text = if kind == Kind::Race { RACE } else { FREE };
    let mode = Mode::from_toml(text, "etherfpv.base").unwrap();
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    Game::new(Arc::new(mode), Arc::new(course), zone, body, 0).unwrap()
}

/// Un vol dont on choisit chaque pas.
pub struct Flying {
    pub game: Game,
    pub pilot: Pilot,
    pub impulse: f64,
    pub velocity: DVec3,
    pub requests: usize,
    pub seen: Vec<GameEvent>,
}

impl Flying {
    pub fn new(game: Game) -> Self {
        let pilot = Pilot {
            armed: true,
            switch_up: true,
            device: Device::Radio,
            ..Pilot::default()
        };
        Self {
            game,
            pilot,
            impulse: 0.0,
            velocity: DVec3::X * 10.0,
            requests: 0,
            seen: vec![],
        }
    }

    pub fn step(&mut self, flying: bool, position: DVec3) -> &mut Self {
        let mut out = Events::new();
        let tick = Tick {
            flying,
            position,
            velocity: self.velocity,
            impulse: self.impulse,
            pilot: &self.pilot,
        };
        self.requests += usize::from(self.game.step(&tick, &mut out).is_some());
        self.seen.extend(out);
        self
    }

    pub fn fly(&mut self, path: impl IntoIterator<Item = DVec3>) -> &mut Self {
        for p in path {
            self.step(true, p);
        }
        self
    }

    /// Immobile.
    pub fn stay(&mut self, steps: usize, at: DVec3) -> &mut Self {
        self.velocity = DVec3::ZERO;
        self.fly(std::iter::repeat_n(at, steps));
        self.velocity = DVec3::X * 10.0;
        self
    }

    pub fn respawn(&mut self) -> &mut Self {
        let mut out = Events::new();
        self.game.respawned(&mut out);
        self.seen.extend(out);
        self
    }

    pub fn passes(&self) -> Vec<u32> {
        let pass = |e: &GameEvent| match e {
            GameEvent::Gate { pass, .. } => Some(*pass),
            _ => None,
        };
        self.seen.iter().filter_map(pass).collect()
    }

    pub fn laps(&self) -> Vec<(Timed, Option<Timed>)> {
        let lap = |e: &GameEvent| match e {
            GameEvent::Lap { lap, three, .. } => Some((*lap, *three)),
            _ => None,
        };
        self.seen.iter().filter_map(lap).collect()
    }

    pub fn count(&self, event: GameEvent) -> usize {
        self.seen.iter().filter(|e| **e == event).count()
    }
}
