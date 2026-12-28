//! Passages dans l'ordre et chronomètre.
use crate::game::{Device, Events, Flight, GameEvent, Pilot, Reasons, STEP_NS, Timed};
use crate::measure::Crossed;
use arrayvec::ArrayVec;
use drone_course::{Course, Direction, GateKind};
use glam::DVec3;
use std::sync::Arc;

/// Retard cumulé pendant un tour au-delà duquel il n'est plus classé [Supposé].
const MAX_LATE_NS: u64 = 20_000_000;
/// Portique manqué : à moins de tant de largeurs, ou de hauteurs, du centre [Supposé].
const MISSED_WITHIN: f64 = 2.0;

pub(crate) struct Race {
    course: Arc<Course>,
    /// Rang du portique et sens, dans l'ordre des passages.
    passes: Vec<(usize, bool)>,
    radius_m: f64,
    /// Faux en leçon : ni ligne, ni tour, et le premier passage de la liste d'abord.
    timed: bool,
    /// Plans attendus, coupés pendant le dernier pas.
    pub crossed: ArrayVec<Crossed, 4>,
    run: Run,
}

/// Tout ce qu'une réapparition efface.
#[derive(Clone, Default)]
struct Run {
    /// Passage attendu.
    next: usize,
    lap: Option<Lap>,
    /// Les deux tours d'avant, s'ils se suivent.
    before: ArrayVec<Timed, 2>,
    laps: u32,
}

#[derive(Clone, Copy)]
struct Lap {
    start_ns: u64,
    late_ns: u64,
    flight: Flight,
    device: Device,
    unranked: Reasons,
}

impl Race {
    pub fn new(course: Arc<Course>, radius_m: f64, timed: bool) -> Self {
        let rank = |id: &str| course.gates.iter().position(|g| g.id == id);
        let passes = course.passes.iter();
        let passes = passes
            .filter_map(|p| Some((rank(&p.gate)?, p.direction == Direction::Forward)))
            .collect();
        let mut race = Self {
            course,
            passes,
            radius_m,
            timed,
            crossed: ArrayVec::new(),
            run: Run::default(),
        };
        race.restart();
        race
    }

    pub fn restart(&mut self) {
        self.run = Run::default();
        self.run.next = if self.timed { self.course.finish } else { 0 };
    }

    /// Reprend au passage de ce rang.
    pub fn resume(&mut self, next: usize) {
        self.restart();
        self.crossed.clear();
        self.run.next = next;
    }

    /// Annule le tour et la série ; le prochain tour part à la ligne.
    pub fn cancel(&mut self) {
        let laps = self.run.laps;
        self.restart();
        self.run.laps = laps;
    }

    pub fn lost(&mut self, late_ns: u64) {
        if let Some(lap) = &mut self.run.lap {
            lap.late_ns = lap.late_ns.saturating_add(late_ns);
        }
    }

    pub fn frozen(&mut self) {
        if let Some(lap) = &mut self.run.lap {
            lap.unranked |= Reasons::FROZEN;
        }
    }

    /// Rang du portique attendu, et sens.
    pub fn next(&self) -> (usize, bool) {
        self.passes[self.run.next]
    }

    pub fn laps(&self) -> u32 {
        self.run.laps
    }

    /// Début et raisons du tour en cours.
    pub fn lap(&self) -> Option<(u64, Reasons)> {
        self.run.lap.map(|l| (l.start_ns, l.reasons()))
    }

    /// Pilotage du tour en cours, tel qu'il sera jugé à l'arrivée.
    pub fn flown(&self) -> Option<(Flight, Device)> {
        self.run.lap.map(|l| (l.flight, l.device))
    }

    /// Le pas va de `from` à `to` et commence à `ns`.
    pub fn step(&mut self, from: DVec3, to: DVec3, ns: u64, pilot: &Pilot, out: &mut Events) {
        if let Some(lap) = &mut self.run.lap {
            lap.saw(pilot);
        }
        self.crossed.clear();
        // Après un passage, le suivant se cherche sur le reste du segment.
        let mut done = -1.0;
        // Un passage donne trois événements au plus. Sans place, il attendrait : jamais vu en
        // vrai, il faudrait cinq portiques dans un même pas.
        while out.remaining_capacity() >= 3 {
            let (index, forward) = self.next();
            let gate = &self.course.gates[index];
            let Some(c) = gate.plane_crossed(from.to_array(), to.to_array()) else {
                return;
            };
            if c.forward != forward || c.t <= done {
                return;
            }
            let pass = self.run.next as u32;
            let edge = gate.edge_distance(c.left_m, c.up_m);
            let margin_m = edge.map(|d| d - self.radius_m);
            let crossed = Crossed {
                inside: c.inside,
                margin_m,
                left_m: if forward { c.left_m } else { -c.left_m },
                up_m: c.up_m,
            };
            if !c.inside {
                let near = c.left_m.abs() < MISSED_WITHIN * gate.width_m
                    && c.up_m.abs() < MISSED_WITHIN * gate.height_m;
                if gate.kind == GateKind::Gate && near {
                    let (left_m, up_m) = (c.left_m, c.up_m);
                    let _ = self.crossed.try_push(crossed);
                    out.push(GameEvent::GateMissed { pass, left_m, up_m });
                }
                return;
            }
            done = c.t;
            let at_ns = ns + (c.t * STEP_NS as f64).round() as u64;
            let _ = self.crossed.try_push(crossed);
            out.push(GameEvent::Gate {
                pass,
                lap_ns: self.run.lap.map_or(0, |l| at_ns - l.start_ns),
                margin_m,
            });
            if self.timed && self.run.next == self.course.finish {
                self.line(at_ns, pilot, out);
            }
            self.run.next = (self.run.next + 1) % self.passes.len();
        }
    }

    fn line(&mut self, at_ns: u64, pilot: &Pilot, out: &mut Events) {
        let run = &mut self.run;
        if let Some(lap) = run.lap {
            let lap = lap.finish(at_ns);
            let three = match run.before.as_slice() {
                [a, b] => Some(a.with(b).with(&lap)),
                _ => None,
            };
            if run.before.is_full() {
                run.before.remove(0);
            }
            run.before.push(lap);
            run.laps += 1;
            let number = run.laps;
            out.push(GameEvent::Lap { number, lap, three });
        }
        let mut lap = Lap {
            start_ns: at_ns,
            late_ns: 0,
            flight: Flight::Acro,
            device: pilot.device,
            unranked: Reasons::default(),
        };
        lap.saw(pilot);
        run.lap = Some(lap);
        out.push(GameEvent::LapStart { at_ns });
    }
}

impl Lap {
    fn saw(&mut self, pilot: &Pilot) {
        if pilot.assisted {
            self.flight = Flight::Assisted;
        }
        self.device = self.device.with(pilot.device);
    }

    fn reasons(&self) -> Reasons {
        let mut all = self.unranked;
        if self.late_ns > MAX_LATE_NS {
            all |= Reasons::SLOWED;
        }
        if self.device == Device::Other {
            all |= Reasons::DEVICE;
        }
        all
    }

    fn finish(&self, at_ns: u64) -> Timed {
        Timed {
            ns: at_ns - self.start_ns,
            flight: self.flight,
            device: self.device,
            unranked: self.reasons(),
        }
    }
}

impl Timed {
    /// Deux temps qui se suivent : la somme garde les défauts des deux.
    fn with(&self, next: &Self) -> Self {
        Self {
            ns: self.ns + next.ns,
            flight: if self.flight == next.flight {
                self.flight
            } else {
                Flight::Assisted
            },
            device: self.device.with(next.device),
            unranked: {
                let mut all = self.unranked;
                all |= next.unranked;
                if self.device != next.device {
                    all |= Reasons::DEVICE;
                }
                all
            },
        }
    }
}
