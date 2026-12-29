//! Parcours et vols fabriqués.
#![allow(dead_code)] // chaque essai n'en utilise qu'une partie
use drone_course::{Course, Direction, Gate, GateKind, Pass, Start};
use drone_rules::*;
use glam::{DQuat, DVec3, dvec3};
use std::f64::consts::PI;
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
    sized(kind, course, zone, 0.2)
}

/// Drone de 0,5 kg et de ce rayon.
pub fn sized(kind: Kind, course: Course, zone: Option<Zone>, radius_m: f64) -> Game {
    let text = if kind == Kind::Race { RACE } else { FREE };
    let mode = Mode::from_toml(text, "etherfpv.base").unwrap();
    let body = Body {
        mass_kg: 0.5,
        radius_m,
    };
    Game::new(Arc::new(mode), Arc::new(course), zone, body, 0).unwrap()
}

/// Un vol dont on choisit chaque pas.
pub struct Flying {
    pub game: Game,
    pub pilot: Pilot,
    pub impulse: f64,
    /// Contre la personne.
    pub person: bool,
    /// Dégâts actifs.
    pub fragile: bool,
    pub velocity: DVec3,
    pub attitude: DQuat,
    /// Roulis, tangage, gaz, lacet, de -1 à 1.
    pub sticks: [f64; 4],
    pub requests: usize,
    pub last_request: Option<Request>,
    pub seen: Vec<GameEvent>,
    /// Événements de leçon, avec le nombre de pas déjà faits.
    pub told: Vec<(usize, LessonEvent)>,
    pub steps: usize,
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
            person: false,
            fragile: false,
            velocity: DVec3::X * 10.0,
            attitude: DQuat::IDENTITY,
            sticks: [0.0; 4],
            requests: 0,
            last_request: None,
            seen: vec![],
            told: vec![],
            steps: 0,
        }
    }

    pub fn step(&mut self, flying: bool, position: DVec3) -> &mut Self {
        let mut out = Events::new();
        let tick = Tick {
            flying,
            position,
            velocity: self.velocity,
            attitude: self.attitude,
            sticks: Some(self.sticks),
            impulse: self.impulse,
            person: self.person,
            fragile: self.fragile,
            pilot: &self.pilot,
        };
        if let Some(r) = self.game.step(&tick, &mut out) {
            self.requests += 1;
            self.last_request = Some(r);
        }
        self.seen.extend(out);
        self.steps += 1;
        self.told
            .extend(self.game.lesson_event().map(|e| (self.steps, e)));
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
        self.back(Return::Asked)
    }

    pub fn back(&mut self, why: Return) -> &mut Self {
        let mut out = Events::new();
        self.game.respawned(why, &mut out);
        self.seen.extend(out);
        self.told
            .extend(self.game.lesson_event().map(|e| (self.steps, e)));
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

/// Départ des leçons, loin de l'origine : hauteurs et zones comptent depuis là.
pub const HOME: DVec3 = DVec3::new(100.0, 50.0, 2.0);
/// Pas sans contact qui prouvent le décollage.
pub const AIRBORNE: usize = 100;

/// Une leçon en Acro, une minute au plus, une réussite sur une. `rest` : zones, étapes, conseils.
pub fn lesson_text(rest: &str) -> String {
    format!(
        r#"
schema = 1
id = "lecon-essai"
kind = "lesson"
ranked = false
text = {{ fr = "Essai.", en = "Test." }}
[setup]
world = "etherfpv.base/terre"
map = "terrain"
drone = "drone"
weather = "calme"
flight_mode = "acro"
time_limit_s = 60.0
[repeat]
needed = 1
last = 1
{rest}"#
    )
}

/// Une étape, avec ses conditions en TOML.
pub fn step_text(success: &str, fail: &str) -> String {
    format!(
        "[[step]]\ntext = {{ fr = \"a\", en = \"b\" }}\nsuccess = [{success}]\nfail = [{fail}]\n"
    )
}

pub fn teach(text: &str, gates: Vec<Gate>) -> Flying {
    teach_in(text, gates, None)
}

pub fn teach_in(text: &str, gates: Vec<Gate>, zone: Option<Zone>) -> Flying {
    teach_with(text, gates, zone, |_| {})
}

pub fn teach_with(
    text: &str,
    gates: Vec<Gate>,
    zone: Option<Zone>,
    change: impl Fn(&mut Course),
) -> Flying {
    let lesson = Lesson::from_toml(text, "etherfpv.base").unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut course = course(gates);
    course.start.position_m = HOME.to_array();
    // Comme sur le terrain école : la ligne est au dernier portique, la leçon part du premier.
    course.finish = course.passes.len().saturating_sub(1);
    change(&mut course);
    let body = Body {
        mass_kg: 0.5,
        radius_m: 0.2,
    };
    Flying::new(Game::teach(Arc::new(lesson), Arc::new(course), zone, body, 0).unwrap())
}

impl Flying {
    /// Décolle et reste juste au-dessus du départ : l'essai commence.
    pub fn take_off(&mut self) -> &mut Self {
        self.stay(AIRBORNE, HOME)
    }

    pub fn ends(&self) -> Vec<(usize, Outcome, Option<u32>)> {
        let end = |(at, e): &(usize, LessonEvent)| match e {
            LessonEvent::TryEnd {
                outcome, advice, ..
            } => Some((*at, *outcome, *advice)),
            _ => None,
        };
        self.told.iter().filter_map(end).collect()
    }
}

/// Autant de zones et de conditions que permis : une première étape courte, une seconde sans fin.
pub fn heavy_lesson() -> String {
    include_str!("lecon-pleine.toml").into()
}

/// Approche de 20 m vers l'est, puis un stade : deux droites de `straight` m, deux virages.
pub fn line(straight: f64, radius: f64) -> (Vec<Dot>, Vec<Dot>) {
    let dot = |at, direction, curvature| Dot {
        at,
        direction,
        curvature,
    };
    let approach: Vec<_> = (0..=200)
        .map(|k| {
            dot(
                dvec3(0.1 * f64::from(k) - 20.0, 0.0, 2.0),
                DVec3::X,
                DVec3::ZERO,
            )
        })
        .collect();
    let mut lap = vec![];
    let along = (straight / 0.1).round() as u32;
    let bend = (PI * radius / 0.1).round() as u32;
    for side in [0.0, 1.0] {
        let way = 1.0 - 2.0 * side;
        for k in 0..along {
            let x = side * straight + way * 0.1 * f64::from(k);
            let at = dvec3(x, side * 2.0 * radius, 2.0);
            lap.push(dot(at, DVec3::X * way, DVec3::ZERO));
        }
        let center = dvec3((1.0 - side) * straight, radius, 2.0);
        for k in 0..bend {
            let angle = PI * (side + f64::from(k) / f64::from(bend)) - PI / 2.0;
            let out = DQuat::from_rotation_z(angle) * DVec3::X;
            lap.push(dot(
                center + radius * out,
                DVec3::Z.cross(out),
                -out / radius,
            ));
        }
    }
    lap.push(lap[0]);
    (approach, lap)
}

/// Poursuite sur un stade de 192 m, un portique au milieu de chaque droite.
pub struct Hunt {
    pub setup: Arc<ChaseSetup>,
    pub game: Game,
    pub ns: u64,
    pub armed: bool,
    pub impulse: f64,
    pub speed: f64,
    pub asked: Option<Spot>,
    /// Où le joueur vole sur le tracé.
    pub place_m: f64,
}

pub const STRAIGHT: f64 = 60.0;
pub const RADIUS: f64 = 11.5;
/// Distances des portiques et des places de reprise depuis le début de l'approche.
pub const GATES: [f64; 2] = [50.0, 80.0 + PI * RADIUS + 30.0];
pub const SPOTS: [f64; 4] = [0.0, 30.0, 70.0, 130.0];

/// `at` : le tracé à cette distance.
pub fn chase_course(at: impl Fn(f64) -> Dot) -> Course {
    let gates = GATES.iter().zip(["a", "b"]).map(|(m, id)| {
        let d = at(*m);
        gate(id, d.at, if d.direction.x > 0.0 { 0.0 } else { 180.0 })
    });
    let mut c = course(gates.collect());
    c.start.position_m = [-20.0, 0.0, 0.0];
    c
}

pub fn chase_setup(level: ChaseLevel) -> ChaseSetup {
    let (approach, lap) = line(STRAIGHT, RADIUS);
    let route = Route::new(&approach, &lap).unwrap();
    let spot = |along_m: f64| {
        let d = route.dot(along_m);
        Spot {
            ground: d.at - DVec3::Z * 2.0,
            yaw: 0.0,
            along_m,
        }
    };
    let spots = SPOTS.map(spot).to_vec();
    ChaseSetup::new(level, &approach, &lap, GATES.to_vec(), spots).unwrap()
}

impl Hunt {
    pub fn new(level: &str) -> Self {
        let setup = Arc::new(chase_setup(ChaseLevel::named(level).unwrap()));
        let course = chase_course(|m| setup.lead().route().dot(m));
        let body = Body {
            mass_kg: 0.5,
            radius_m: 0.2,
        };
        let game = Game::chase(setup.clone(), Arc::new(course), None, body, 0).unwrap();
        Self {
            setup,
            game,
            ns: 0,
            armed: true,
            impulse: 0.0,
            speed: 10.0,
            asked: None,
            place_m: 0.0,
        }
    }

    pub fn view(&self) -> ChaseView {
        self.game.view().chase.unwrap()
    }

    pub fn step(&mut self, flying: bool, position: DVec3) {
        let pilot = Pilot {
            armed: self.armed,
            switch_up: self.armed,
            ..Pilot::default()
        };
        let tick = Tick {
            flying,
            position,
            velocity: DVec3::X * self.speed,
            attitude: DQuat::IDENTITY,
            sticks: None,
            impulse: self.impulse,
            person: false,
            fragile: false,
            pilot: &pilot,
        };
        let mut out = Events::new();
        if let Some(Request::Again(spot)) = self.game.step(&tick, &mut out) {
            assert!(self.asked.is_none(), "demandée deux fois");
            self.asked = Some(spot);
        }
        self.ns = self.game.ns();
    }

    /// Point du tracé, écarté vers la gauche.
    pub fn at(&self, along: f64, left_m: f64) -> DVec3 {
        let d = self.setup.lead().route().dot(along);
        d.at + DVec3::Z.cross(d.direction) * left_m
    }

    /// Distance du drone de tête, tours compris.
    pub fn lead_m(&self) -> f64 {
        let v = self.view();
        let time_s = v.go_ns.map_or(-1.0, |go| (self.ns - go) as f64 * 1e-9);
        self.setup.lead().motion(v.start as usize, time_s).along_m
    }

    /// Vole un pas à `gap` mètres derrière le drone de tête, écarté de `left_m`. Avance d'abord à
    /// 10 m/s, jusqu'à la ligne qui le fait partir.
    pub fn follow(&mut self, gap: f64, left_m: f64) {
        if self.view().go_ns.is_none() {
            self.place_m += 0.01;
        }
        self.place_m = self.place_m.max(self.lead_m() - gap);
        let to = self.at(self.place_m, left_m);
        self.step(true, to);
    }

    pub fn follow_for(&mut self, steps: usize, gap: f64) {
        for _ in 0..steps {
            self.follow(gap, 0.0);
        }
    }

    /// Choc, puis moteurs coupés, sur place.
    pub fn crash(&mut self) {
        let at = self.at(self.place_m, 0.0);
        self.impulse = 1.5;
        self.step(true, at);
        (self.impulse, self.armed) = (0.0, false);
        self.step(true, at);
        self.step(true, at);
    }

    pub fn resume(&mut self) {
        self.game.resumed(&mut Events::new());
        (self.armed, self.asked) = (true, None);
    }
}

pub const DUEL: &str = r#"
schema = 1
id = "duel"
kind = "duel"
map = "arene"
camera_deg = 10.0
duration_s = 180

[cones_deg]
debutant = 6.0
normal = 4.0
expert = 3.0

[[start]]
ground_m = [-25.0, 0.0, 0.0]
azimuth_deg = 0.0

[[start]]
ground_m = [25.0, 0.0, 0.0]
azimuth_deg = 180.0

[[stand]]
center_m = [-15.0, 10.0, 0.0]
radius_m = 1.0

[[stand]]
center_m = [15.0, -10.0, 0.0]
radius_m = 1.0

[idle]
warn_s = 5.0
point_s = 10.0
hop_s = 1.0
height_m = 0.5
speed_mps = 0.5
"#;

/// Deux drones posés à la main dans une arène sans obstacle.
#[derive(Clone)]
pub struct Match {
    pub duel: Duel,
    pub drones: [DuelDrone; SEATS],
    pub clear: bool,
    /// Hauteur d'un toit sous les drones. Au début, aucun.
    pub roof_m: f64,
    pub age_ns: u64,
    /// Tout ce qui est arrivé, avec son pas.
    pub news: Vec<(u32, DuelEvent)>,
    pub steps: u32,
}

impl Match {
    /// Prêts au départ, encore protégés.
    pub fn at_start(seed: u64) -> Self {
        let mode = Arc::new(DuelMode::from_toml(DUEL, "essai").unwrap());
        let drone = |k: usize| {
            let ground = mode.starts[k].ground;
            DuelDrone {
                position: ground,
                camera: ground,
                axis: DVec3::Z,
                speed_mps: 0.0,
                armed: false,
                contact: true,
                crashed: false,
                empty_battery: false,
                ready: true,
            }
        };
        Self {
            drones: [drone(0), drone(1)],
            duel: Duel::new(mode, Cone::Normal, seed),
            clear: true,
            roof_m: f64::NEG_INFINITY,
            age_ns: 0,
            news: vec![],
            steps: 0,
        }
    }

    /// Les deux drones en vol à 10 m l'un de l'autre, sans se viser, protections finies.
    pub fn flying(seed: u64) -> Self {
        let mut m = Self::at_start(seed);
        m.fly(0);
        m.fly(1);
        m.run(2_200);
        assert!(m.duel.view().seats.iter().all(|s| !s.protected));
        m.put(0, DVec3::ZERO);
        m.put(1, DVec3::X * 10.0);
        m
    }

    pub fn put(&mut self, seat: usize, at: DVec3) {
        let d = &mut self.drones[seat];
        (d.position, d.camera) = (at, at);
    }

    /// Décolle, ou reste en vol.
    pub fn fly(&mut self, seat: usize) {
        let d = &mut self.drones[seat];
        (d.armed, d.contact, d.speed_mps, d.crashed) = (true, false, 2.0, false);
    }

    /// Vise l'autre drone, à cet angle près.
    pub fn aim(&mut self, seat: usize, off_deg: f64) {
        let to = self.drones[1 - seat].position - self.drones[seat].camera;
        let side = to.normalize().any_orthonormal_vector();
        self.drones[seat].axis =
            glam::DQuat::from_axis_angle(side, off_deg.to_radians()) * to.normalize();
    }

    pub fn look_away(&mut self, seat: usize) {
        self.drones[seat].axis = DVec3::Z;
    }

    pub fn step(&mut self) {
        let mut out = DuelEvents::new();
        let (clear, roof) = (self.clear, self.roof_m);
        let clear = |a: DVec3, b: DVec3| clear && (a.z > roof) == (b.z > roof);
        self.duel.step(&self.drones, self.age_ns, clear, &mut out);
        self.steps += 1;
        self.news.extend(out.into_iter().map(|e| (self.steps, e)));
    }

    pub fn run(&mut self, steps: u32) {
        (0..steps).for_each(|_| self.step());
    }

    /// Choc, puis plus rien : au sol, désarmé.
    pub fn crash(&mut self, seat: usize) {
        self.drones[seat].crashed = true;
        self.step();
        let d = &mut self.drones[seat];
        (d.crashed, d.armed, d.contact, d.speed_mps) = (false, false, true, 0.0);
        self.step();
    }

    /// Pas de chaque touche reçue par cette place.
    pub fn hits(&self, seat: usize) -> Vec<u32> {
        let hit = |e: &DuelEvent| matches!(e, DuelEvent::Hit { seat: s, .. } if *s == seat);
        self.news
            .iter()
            .filter(|(_, e)| hit(e))
            .map(|(k, _)| *k)
            .collect()
    }
}
