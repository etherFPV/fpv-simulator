use crate::attempt::{Class, Facts, Return};
use crate::chase::{Chase, ChaseFacts};
use crate::measure::Sight;
use crate::race::Race;
use crate::{
    ChaseSetup, ChaseView, Kind, Lesson, LessonEvent, LessonView, Mode, Place, Spot, Zone,
};
use arrayvec::ArrayVec;
use drone_course::Course;
use glam::{DQuat, DVec3};
use std::fmt;
use std::ops::BitOrAssign;
use std::sync::Arc;

pub(crate) const STEP_NS: u64 = 1_000_000;
/// Choc : vitesse perdue en un pas, rebond compris [Supposé].
const CRASH_MPS: f64 = 2.0;
/// Un petit drone caréné rebondit sans mal à 2 m/s [Supposé].
const SMALL_CRASH_MPS: f64 = 4.0;
/// Petit drone : rayon au plus, celui du contrôle des cartes d'intérieur.
pub const SMALL_M: f64 = 0.06;
/// Sur le dos : le haut du drone penche de plus de 60° [Supposé].
const OVERTURNED_COS: f64 = 0.5;
/// Ajouté au tour d'un drone remis à l'endroit [Supposé].
const UPRIGHT_NS: u64 = 2_000_000_000;
/// Un choc étalé sur plusieurs pas compte une fois.
const CRASH_PAUSE_STEPS: u32 = 100;
/// Décollage : tant de pas sans contact.
const AIRBORNE_STEPS: u32 = 100;
/// [`GameEvent::Takeoff`] arrive ce temps après avoir quitté le sol.
pub const TAKEOFF_NS: u64 = AIRBORNE_STEPS as u64 * STEP_NS;
const STILL_MPS: f64 = 0.1;
const STILL_STEPS: u32 = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    /// Clavier, essai ou mélange d'appareils : jamais classé.
    #[default]
    Other,
    Radio,
    Gamepad,
}

impl Device {
    pub(crate) fn with(self, other: Self) -> Self {
        if self == other { self } else { Self::Other }
    }
}

/// Ce que la boucle a reçu du pilote et de Betaflight, tel qu'écrit au journal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pilot {
    pub armed: bool,
    /// Un mode d'assistance est actif.
    pub assisted: bool,
    pub switch_up: bool,
    pub device: Device,
    /// Ce qui empêche d'armer, en bits de Betaflight.
    pub blocks: u32,
}

/// Un pas de 1 ms, une fois calculé.
#[derive(Clone, Copy, Debug)]
pub struct Tick<'a> {
    /// Faux en pause, gelé ou en réapparition : le temps de jeu ne passe pas.
    pub flying: bool,
    pub position: DVec3,
    pub velocity: DVec3,
    pub attitude: DQuat,
    /// Roulis, tangage, gaz, lacet, de -1 à 1 ; droite et avant positifs. `None` : pas de radio.
    pub sticks: Option<[f64; 4]>,
    /// Somme des impulsions de contact du pas, N·s.
    pub impulse: f64,
    /// Le choc le plus fort du pas est contre la personne de la leçon.
    pub person: bool,
    /// Dégâts actifs : le drone garde ce qu'un choc lui a fait.
    pub fragile: bool,
    pub pilot: &'a Pilot,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub mass_kg: f64,
    /// Point le plus éloigné du centre de gravité.
    pub radius_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flight {
    /// Aucun mode d'assistance vu actif.
    Acro,
    Assisted,
}

/// Pourquoi un temps n'est pas classé. Vide : classé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reasons(pub u32);

impl Reasons {
    pub const SLOWED: Self = Self(1);
    pub const FROZEN: Self = Self(1 << 1);
    pub const DAMAGE: Self = Self(1 << 2);
    pub const WEATHER: Self = Self(1 << 3);
    pub const WORLD: Self = Self(1 << 4);
    pub const DEVICE: Self = Self(1 << 5);
    pub const MODE: Self = Self(1 << 6);
    /// Fiche de drone qui n'est pas livrée avec le jeu.
    pub const PHYSICS: Self = Self(1 << 7);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// À montrer au pilote.
    pub fn texts(self) -> impl Iterator<Item = &'static str> {
        const TEXTS: [&str; 8] = [
            "simulation ralentie",
            "simulation gelée",
            "dégâts activés",
            "météo",
            "autre monde",
            "appareil non reconnu ou changé",
            "mode non classé",
            "drone modifié ou non livré avec le jeu",
        ];
        let set = move |bit: &usize| self.0 & (1 << bit) != 0;
        (0..TEXTS.len()).filter(set).map(|bit| TEXTS[bit])
    }
}

impl BitOrAssign for Reasons {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Un tour, ou trois tours qui se suivent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timed {
    pub ns: u64,
    pub flight: Flight,
    pub device: Device,
    pub unranked: Reasons,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GameEvent {
    Armed,
    /// Interrupteur levé, mais Betaflight refuse. Une fois par essai.
    ArmBlocked(u32),
    Disarmed,
    Takeoff,
    Crash {
        speed_mps: f64,
    },
    /// Drone remis au départ : tour et série annulés.
    Respawn,
    LapStart {
        /// Temps de jeu.
        at_ns: u64,
    },
    /// Passage attendu franchi, désigné par son rang.
    Gate {
        pass: u32,
        /// Depuis la ligne ; 0 au départ du premier tour.
        lap_ns: u64,
        /// Entre le bord de l'ouverture et le drone. `None` : drapeau ou haie.
        margin_m: Option<f64>,
    },
    /// Passé à côté : ce passage reste attendu.
    GateMissed {
        pass: u32,
        left_m: f64,
        up_m: f64,
    },
    Lap {
        /// Depuis la dernière réapparition.
        number: u32,
        lap: Timed,
        /// Les trois derniers tours ensemble, avec les défauts de chacun.
        three: Option<Timed>,
    },
    /// Sorti de la carte : tour et série annulés.
    LeftMap,
    /// Remis à l'endroit sur place : temps ajouté au tour en cours, 0 s'il n'y en a pas.
    Upright {
        added_ns: u64,
    },
    /// Petit drone posé sur le dos, encore armé : désarmé, le jeu l'aidera. Une fois par chute.
    OnBack,
    /// Pas la place de le remettre à l'endroit. `home` : il est revenu au départ, et ceci suit
    /// [`Self::Respawn`]. Sinon, en vol libre, il reste où il est : au pilote de demander le
    /// retour.
    NoRoom {
        home: bool,
    },
    /// Étape ou fin d'essai d'une leçon.
    Lesson(LessonEvent),
}

pub type Events = ArrayVec<GameEvent, 16>;

/// Ce que les règles demandent à la simulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Respawn,
    /// Remettre à l'endroit, puis [`Game::uprighted`]. Dans une épreuve : sur place, et sans la
    /// place, au départ. En vol libre ([`Game::is_free_flight`]) : à côté s'il le faut, et sans
    /// la place rien ne bouge.
    Upright,
    /// Reprendre une poursuite à cette place, puis [`Game::resumed`].
    Again(Spot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameError {
    /// Course sur une carte sans passage.
    NoCourse,
    /// Un seul passage : osciller dans son plan donnerait des tours de 2 ms.
    OnePass,
    /// Le tracé d'une poursuite n'a pas les passages du parcours.
    OtherLine,
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoCourse => {
                "Cette carte n'a pas de parcours : choisir une autre carte ou le vol libre"
            }
            Self::OnePass => {
                "Cette carte a un seul passage, trop peu pour un tour : choisir une autre carte ou le vol libre"
            }
            Self::OtherLine => {
                "Le tracé ne correspond pas au parcours de cette carte : choisir une autre carte ou le vol libre"
            }
        })
    }
}

impl std::error::Error for GameError {}

/// État à afficher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameView {
    pub kind: Kind,
    /// L'interrupteur peut être levé : Betaflight armera.
    pub ready: bool,
    pub place: Place,
    /// Temps de jeu au départ du tour en cours.
    pub lap_start_ns: Option<u64>,
    /// Pilotage de ce tour, tel qu'il sera jugé à l'arrivée.
    pub lap_flown: Option<(Flight, Device)>,
    /// Tours finis depuis la dernière réapparition.
    pub laps: u32,
    /// Rang du portique attendu, et sens.
    pub next: Option<(u32, bool)>,
    /// Pour le tour en cours, ou pour le prochain.
    pub unranked: Reasons,
    pub assisted: bool,
    pub crashes: u32,
    /// Armé, depuis le premier décollage.
    pub flight_ns: u64,
    pub max_speed_mps: f64,
    /// `None` hors d'une leçon.
    pub lesson: Option<LessonView>,
    /// `None` hors d'une poursuite.
    pub chase: Option<ChaseView>,
}

/// Tout ce qu'une réapparition efface.
#[derive(Clone, Copy, Default)]
struct Run {
    last: Option<DVec3>,
    pilot: Pilot,
    /// Refus d'armer déjà annoncé.
    told: bool,
    /// Pas de suite sans contact, puis immobile et désarmé.
    free_steps: u32,
    still_steps: u32,
    /// Pas de suite sur le dos contre le décor, encore armé.
    back_steps: u32,
    airborne: bool,
    /// Pas restants avant qu'un choc compte de nouveau.
    crash_pause: u32,
    crashes: u32,
    /// Une réapparition a un sens : le drone a volé, ou, en vol libre, a heurté ou est sorti.
    may_respawn: bool,
    asked: bool,
    place: Place,
    flight_ns: u64,
    max_speed: f64,
}

pub struct Game {
    kind: Kind,
    ranked: bool,
    race: Option<Race>,
    class: Option<Class>,
    chase: Option<Chase>,
    /// Départ du parcours : les leçons mesurent depuis là.
    start: DVec3,
    zone: Option<Zone>,
    mass_kg: f64,
    small: bool,
    /// Raisons tirées des conditions du vol.
    conditions: Reasons,
    /// Temps de jeu : ne recule jamais, même après une réapparition.
    ns: u64,
    flying: bool,
    run: Run,
}

impl Game {
    /// `ns` : temps de jeu au départ, 0 sauf pour un rejeu. `zone` : `None` sur un sol sans fin.
    pub fn new(
        mode: Arc<Mode>,
        course: Arc<Course>,
        zone: Option<Zone>,
        body: Body,
        ns: u64,
    ) -> Result<Self, GameError> {
        mode.accepts(course.passes.len())?;
        let start = DVec3::from_array(course.start.position_m);
        let race = match mode.kind {
            Kind::Race | Kind::Versus => Some(Race::new(course, body.radius_m, true)),
            Kind::Free | Kind::Lesson => None,
        };
        Ok(Self {
            kind: mode.kind,
            ranked: mode.ranked,
            race,
            class: None,
            chase: None,
            start,
            zone,
            mass_kg: body.mass_kg,
            small: body.radius_m <= SMALL_M,
            conditions: Reasons::default(),
            ns,
            flying: false,
            run: Run::default(),
        })
    }

    /// Une leçon sur ce parcours, dont les portiques se passent depuis le premier, sans ligne.
    pub fn teach(
        lesson: Arc<Lesson>,
        course: Arc<Course>,
        zone: Option<Zone>,
        body: Body,
        ns: u64,
    ) -> Result<Self, GameError> {
        let start = DVec3::from_array(course.start.position_m);
        let race = match (lesson.needs_gates(), course.passes.is_empty()) {
            (true, true) => return Err(GameError::NoCourse),
            (true, false) => Some(Race::new(course, body.radius_m, false)),
            (false, _) => None,
        };
        Ok(Self {
            kind: Kind::Lesson,
            ranked: false,
            race,
            class: Some(Class::new(lesson)),
            chase: None,
            start,
            zone,
            mass_kg: body.mass_kg,
            small: body.radius_m <= SMALL_M,
            conditions: Reasons::default(),
            ns,
            flying: false,
            run: Run::default(),
        })
    }

    /// Une poursuite sur ce parcours, dont les portiques se passent depuis le premier. Non classée.
    pub fn chase(
        setup: Arc<ChaseSetup>,
        course: Arc<Course>,
        zone: Option<Zone>,
        body: Body,
        ns: u64,
    ) -> Result<Self, GameError> {
        if course.passes.is_empty() {
            return Err(GameError::NoCourse);
        }
        if setup.passes() != course.passes.len() {
            return Err(GameError::OtherLine);
        }
        Ok(Self {
            // Comme une leçon : l'API C ne la connaît pas encore, `GameView::chase` la distingue.
            kind: Kind::Free,
            ranked: false,
            start: DVec3::from_array(course.start.position_m),
            race: Some(Race::new(course, body.radius_m, false)),
            class: None,
            chase: Some(Chase::new(setup)),
            zone,
            mass_kg: body.mass_kg,
            small: body.radius_m <= SMALL_M,
            conditions: Reasons::default(),
            ns,
            flying: false,
            run: Run::default(),
        })
    }

    /// Ce que la leçon annonce après un pas, une réapparition ou un changement de conditions, un événement au plus.
    pub fn lesson_event(&mut self) -> Option<LessonEvent> {
        self.class.as_mut()?.take_event()
    }

    /// Temps de jeu : pas calculés en vol, et pénalités. Pause et gel n'y ajoutent rien.
    pub fn ns(&self) -> u64 {
        self.ns
    }

    /// Un rejeu parti d'ici dira tout comme ce vol : aucun pas en vol depuis la dernière
    /// réapparition, ou depuis le début d'une poursuite ; en leçon, aucun essai dont un conseil
    /// se souvienne.
    pub fn is_fresh(&self) -> bool {
        self.run.last.is_none()
            && self.chase.as_ref().is_none_or(Chase::is_fresh)
            && self.class.as_ref().is_none_or(Class::is_new)
    }

    /// Après chaque pas. Les événements s'ajoutent à `out`, à vider entre deux pas.
    pub fn step(&mut self, tick: &Tick, out: &mut Events) -> Option<Request> {
        self.flying = tick.flying;
        if !tick.flying {
            return None;
        }
        let start_ns = self.ns;
        self.ns += STEP_NS;
        self.pilot(tick.pilot, out);
        self.contacts(tick, out);
        let from = self.run.last.replace(tick.position);
        let place = |z: &Zone| z.place(tick.position.x, tick.position.y);
        let place = self.zone.as_ref().map_or(Place::Inside, place);
        let left = place == Place::Outside && self.run.place != Place::Outside;
        self.run.place = place;
        if left {
            out.push(GameEvent::LeftMap);
        }
        let taught = self.class.as_ref().map(Class::is_running);
        if let Some(race) = &mut self.race
            && taught != Some(false)
        {
            if place == Place::Outside {
                race.cancel();
            } else if let Some(from) = from {
                race.step(from, tick.position, start_ns, tick.pilot, out);
            }
            for e in out.iter_mut() {
                if let GameEvent::Lap { lap, three, .. } = e {
                    for t in [Some(lap), three.as_mut()].into_iter().flatten() {
                        t.unranked |= self.conditions;
                    }
                }
            }
        }
        self.teach_step(tick, left, out);
        self.chase_step(tick, left, out);
        self.on_back(tick, out);
        self.request(tick)
    }

    /// Petit drone que le jeu sait remettre à l'endroit. Leçon, poursuite et course contre
    /// l'ordinateur ont une horloge qui ne connaît pas la pénalité.
    fn helpless(&self, tick: &Tick) -> bool {
        let alone = self.class.is_none() && self.chase.is_none() && self.kind != Kind::Versus;
        let overturned = (tick.attitude * DVec3::Z).z < OVERTURNED_COS;
        self.small && alone && overturned && self.run.place != Place::Outside
    }

    /// Dit au pilote encore armé quoi faire. En vol sur le dos, rien ne touche : rien n'est dit.
    fn on_back(&mut self, tick: &Tick, out: &mut Events) {
        let helpless = self.helpless(tick) && self.run.free_steps < AIRBORNE_STEPS;
        let run = &mut self.run;
        if !helpless {
            run.back_steps = 0;
        } else if tick.pilot.armed || tick.pilot.switch_up {
            run.back_steps = run.back_steps.saturating_add(1);
            if run.back_steps == STILL_STEPS {
                out.push(GameEvent::OnBack);
            }
        }
    }

    fn teach_step(&mut self, tick: &Tick, left_map: bool, out: &Events) {
        let Some(class) = &mut self.class else { return };
        let facts = Facts {
            sight: Sight {
                position: tick.position - self.start,
                velocity: tick.velocity,
                attitude: tick.attitude,
                sticks: tick.sticks,
                free_steps: self.run.free_steps,
            },
            takeoff: out.contains(&GameEvent::Takeoff),
            crashed: out.iter().any(|e| matches!(e, GameEvent::Crash { .. })),
            person: tick.person,
            left_map,
            armed: tick.pilot.armed,
            assisted: tick.pilot.assisted,
        };
        let gates = self.race.as_ref().map_or(&[][..], |r| &r.crossed);
        class.step(&facts, gates);
    }

    fn chase_step(&mut self, tick: &Tick, left_map: bool, out: &Events) {
        let Some(chase) = &mut self.chase else { return };
        let gates = self.race.as_ref().map_or(&[][..], |r| &r.crossed);
        chase.step(&ChaseFacts {
            ns: self.ns,
            position: tick.position,
            speed_mps: tick.velocity.length(),
            armed: tick.pilot.armed,
            takeoff: out.contains(&GameEvent::Takeoff),
            crashed: out.iter().any(|e| matches!(e, GameEvent::Crash { .. })),
            left_map,
            free_steps: self.run.free_steps,
            passed: gates.iter().filter(|g| g.inside).count(),
        });
    }

    fn pilot(&mut self, pilot: &Pilot, out: &mut Events) {
        let run = &mut self.run;
        if pilot.armed && !run.pilot.armed {
            out.push(GameEvent::Armed);
            run.may_respawn = self.race.is_some() || self.class.is_some();
        }
        if !pilot.armed && run.pilot.armed {
            out.push(GameEvent::Disarmed);
        }
        run.told &= pilot.switch_up;
        if pilot.switch_up && !pilot.armed && pilot.blocks != 0 && !run.told {
            run.told = true;
            out.push(GameEvent::ArmBlocked(pilot.blocks));
        }
        run.pilot = *pilot;
    }

    fn contacts(&mut self, tick: &Tick, out: &mut Events) {
        let run = &mut self.run;
        let speed = tick.velocity.length();
        run.free_steps = if tick.impulse > 0.0 {
            0
        } else {
            run.free_steps.saturating_add(1)
        };
        if !run.airborne && tick.pilot.armed && run.free_steps >= AIRBORNE_STEPS {
            run.airborne = true;
            out.push(GameEvent::Takeoff);
        }
        run.airborne &= tick.pilot.armed;
        let still = !tick.pilot.armed && speed < STILL_MPS;
        run.still_steps = if still {
            run.still_steps.saturating_add(1)
        } else {
            0
        };
        run.crash_pause = run.crash_pause.saturating_sub(1);
        let speed_mps = tick.impulse / self.mass_kg;
        let limit = if self.small {
            SMALL_CRASH_MPS
        } else {
            CRASH_MPS
        };
        if speed_mps > limit {
            if run.crash_pause == 0 {
                run.crashes += 1;
                run.may_respawn = true;
                out.push(GameEvent::Crash { speed_mps });
            }
            run.crash_pause = CRASH_PAUSE_STEPS;
        }
        if tick.pilot.armed && (run.airborne || run.flight_ns > 0) {
            run.flight_ns += STEP_NS;
            run.max_speed = run.max_speed.max(speed);
        }
    }

    /// Interrupteur baissé et drone arrêté, ou tombé hors de la carte, où il ne s'arrête jamais.
    fn request(&mut self, tick: &Tick) -> Option<Request> {
        if let Some(chase) = self.chase.as_mut().filter(|c| !c.is_over()) {
            return chase.request().map(Request::Again);
        }
        let helpless = self.helpless(tick);
        let alone = self.class.is_none() && self.chase.is_none() && self.kind != Kind::Versus;
        let run = &mut self.run;
        let outside = run.place == Place::Outside;
        let low = !tick.pilot.armed && !tick.pilot.switch_up;
        if helpless {
            // Même sans choc compté : sur le dos, il ne repartira pas seul.
            if run.asked || !low || run.still_steps < STILL_STEPS {
                return None;
            }
            run.asked = true;
            return Some(Request::Upright);
        }
        let ended = match &self.class {
            // Pendant un essai, la dernière étape peut finir désarmé.
            Some(class) if class.is_running() => false,
            Some(class) if class.is_done() => true,
            // Vol libre avec dégâts : le drone reste où il est tombé, abîmé. Au pilote de le
            // retourner, de le réparer ou de recommencer.
            _ if alone && self.race.is_none() && tick.fragile => outside,
            _ => run.still_steps >= STILL_STEPS && run.may_respawn || outside,
        };
        if run.asked || !low || !ended {
            return None;
        }
        run.asked = true;
        Some(Request::Respawn)
    }

    /// Le drone est revenu au départ : oublie sa position, annule le tour et la série.
    pub fn respawned(&mut self, why: Return, out: &mut Events) {
        self.run = Run::default();
        self.flying = false;
        if let Some(race) = &mut self.race {
            race.restart();
        }
        if let Some(class) = &mut self.class {
            class.respawned(why);
        }
        if let Some(chase) = &mut self.chase {
            chase.restart();
        }
        out.push(GameEvent::Respawn);
    }

    /// Ni chronomètre, ni leçon, ni poursuite, ni adversaire.
    pub fn is_free_flight(&self) -> bool {
        self.kind == Kind::Free && self.class.is_none() && self.chase.is_none()
    }

    /// Le drone est à l'endroit, posé à `position` : le tour continue, plus long.
    pub fn uprighted(&mut self, position: DVec3, out: &mut Events) {
        let timed = self.race.as_ref().is_some_and(|r| r.lap().is_some());
        let added_ns = if timed { UPRIGHT_NS } else { 0 };
        self.ns += added_ns;
        let run = &mut self.run;
        // Le déplacement ne traverse aucun portique.
        run.last = Some(position);
        (run.asked, run.still_steps, run.free_steps) = (false, 0, 0);
        // Désarmé et immobile, il attend le pilote au lieu de revenir au départ.
        run.may_respawn = false;
        self.flying = false;
        out.push(GameEvent::Upright { added_ns });
    }

    /// Où reprendre une poursuite si le joueur le demande maintenant.
    pub fn again(&self) -> Option<Spot> {
        self.chase.as_ref()?.again()
    }

    /// Le drone est posé à la place de reprise : la poursuite continue, une reprise en moins.
    pub fn resumed(&mut self, out: &mut Events) {
        self.run = Run::default();
        self.flying = false;
        if let (Some(race), Some(chase)) = (&mut self.race, &mut self.chase) {
            race.resume(chase.resumed());
        }
        out.push(GameEvent::Respawn);
    }

    /// Conditions du vol, au départ ou changées : le tour en cours est annulé.
    pub fn conditions(&mut self, mut unranked: Reasons) {
        if let Some(class) = &mut self.class {
            class.refuse(unranked);
        }
        if !self.ranked {
            unranked |= Reasons::MODE;
        }
        self.conditions = unranked;
        // Une poursuite n'a pas de tour à annuler, et sa reprise attend un autre passage.
        if self.chase.is_none()
            && let Some(race) = &mut self.race
        {
            race.cancel();
        }
    }

    /// Retard que la simulation ne rattrapera pas.
    pub fn lost(&mut self, late_ns: u64) {
        if let Some(race) = &mut self.race {
            race.lost(late_ns);
        }
    }

    /// Betaflight muet en vol : tout a été figé.
    pub fn frozen(&mut self) {
        if let Some(race) = &mut self.race {
            race.frozen();
        }
    }

    pub fn view(&self) -> GameView {
        let (race, run) = (self.race.as_ref(), &self.run);
        let lap = race.and_then(Race::lap);
        let mut unranked = self.conditions;
        match lap {
            Some((_, reasons)) => unranked |= reasons,
            None if run.pilot.device == Device::Other => unranked |= Reasons::DEVICE,
            None => {}
        }
        let p = &run.pilot;
        GameView {
            kind: self.kind,
            // Avant le premier pas en vol, l'état du pilote n'est pas connu.
            ready: self.flying && run.last.is_some() && !p.armed && !p.switch_up && p.blocks == 0,
            place: run.place,
            lap_start_ns: lap.map(|(start, _)| start),
            lap_flown: race.and_then(Race::flown),
            laps: race.map_or(0, Race::laps),
            next: race.map(|r| r.next()).map(|(gate, f)| (gate as u32, f)),
            unranked,
            assisted: p.assisted,
            crashes: run.crashes,
            flight_ns: run.flight_ns,
            max_speed_mps: run.max_speed,
            lesson: self.class.as_ref().map(Class::view),
            chase: self.chase.as_ref().map(Chase::view),
        }
    }
}
