//! Dégâts du drone, calculés depuis l'énergie de ses chocs : ni thread, ni horloge, ni
//! entrée-sortie, ni allocation en vol. Mêmes chocs, même graine, mêmes dégâts.
//!
//! À chaque sous-pas, [`Damage::absorb`] ; à la fin du pas de 1 ms, [`Damage::finish_step`],
//! puis [`Damage::apply`] si un dégât a changé. L'effet agit donc au pas suivant.
//!
//! Un dégât ne change que des paramètres physiques et les défauts des rotors
//! ([`drone_core::Faults`]) : jamais un capteur, jamais une commande de Betaflight.
mod zone;

use drone_core::{Faults, Fields, RotorFault, Touch, Touches};
use drone_params::{DamageParams, DroneParams, Zone, ZoneKind};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
pub use zone::{Place, place};

/// Pales prévues par hélice.
pub const MAX_BLADES: usize = 4;
/// Dégâts possibles en un pas : une pale, un moteur et un bras par rotor, châssis, éléments de
/// batterie, sangle.
pub const MAX_CHANGES: usize = 15;
/// En dessous, un contact est un appui, pas un choc.
const MIN_SPEED: f64 = 0.3;
/// Une hélice garde au moins cette part de sa poussée dans le réglage simplifié.
const SIMPLIFIED_FLOOR: f64 = 0.45;
/// Solidité tirée au sort pour chaque pièce, autour de 1.
const SPREAD: f64 = 0.15;
/// Bout de pale manquant, et part de poussée restante [Estimé].
const THRUST_LEFT: [[f64; 2]; 6] = [
    [0.0, 1.0],
    [0.04, 0.97],
    [0.10, 0.90],
    [0.25, 0.70],
    [0.5, 0.35],
    [1.0, 0.0],
];
/// Avance de l'obstacle entre deux pales qui donne un coup de pale entier [Estimé].
const FULL_BITE_M: f64 = 0.010;
/// Centre de portance d'une pale, en part du rayon [Supposé].
const LIFT_RADIUS: f64 = 0.7;
/// Arbre faussé : courant à vide jusqu'à 4 fois plus grand (conception), et balourd de
/// 16 g décalés de 0,1 mm au plus [Supposé].
const BENT_SHAFT_CURRENT: f64 = 3.0;
const BENT_SHAFT_KG_M: f64 = 1.6e-6;
/// Bras fendu : le moteur penche de 3° au plus (conception).
const CRACKED_ARM_RAD: f64 = 3.0 * TAU / 360.0;
/// Éléments de batterie abîmés : résistances jusqu'à 3 fois plus grandes (conception).
const WORN_CELLS_OHM: f64 = 2.0;
/// Mémoire de la sangle : les chocs plus anciens ne tirent plus dessus (conception).
const STRAP_MEMORY_S: f64 = 0.020;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Off,
    /// Hélices seulement, et toujours de quoi rentrer.
    Simplified,
    /// Tout casse, et le drone vole ensuite avec ce qui lui reste.
    Realistic,
}

impl Level {
    pub fn from_index(n: u64) -> Option<Self> {
        [Self::Off, Self::Simplified, Self::Realistic]
            .get(n as usize)
            .copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Blade,
    Motor,
    Arm,
    Frame,
    /// Éléments de la batterie.
    Cells,
    /// Sangle : rompue, la batterie est éjectée.
    Strap,
}

/// Dégât d'une pièce pendant un pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub part: Part,
    /// Pour une pale, un moteur ou un bras.
    pub rotor: usize,
    pub blade: usize,
    /// De 0, intact, à 1, cassé ou perdu. Pour une pale : fraction manquante.
    pub before: f64,
    pub after: f64,
    /// Énergie du choc en cours, en joules ; pour la sangle, variation de vitesse en m/s.
    pub energy: f64,
    /// Dans le corps.
    pub point: DVec3,
    pub speed: f64,
}

/// Coup de pale : énergie que l'obstacle prend au rotor, et où. Nulle : aucun coup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strike {
    pub energy: f64,
    /// Dans le corps.
    pub point: DVec3,
}

/// Ce qu'un pas a changé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    /// Pales des quatre rotors, puis moteurs, bras, châssis, éléments, sangle.
    pub changes: [Option<Change>; MAX_CHANGES],
    /// À appliquer avant le pas suivant, voir [`drone_core::brake_rotor`].
    pub strikes: [Strike; 4],
    /// La batterie vient de partir : le centre de gravité se déplace d'autant, dans le corps.
    pub shift: Option<DVec3>,
}

impl Outcome {
    const NONE: Self = Self {
        changes: [None; MAX_CHANGES],
        strikes: [Strike {
            energy: 0.0,
            point: DVec3::ZERO,
        }; 4],
        shift: None,
    };

    pub fn any(&self) -> bool {
        self.changes.iter().any(Option::is_some)
    }
}

/// Choc en cours sur une hélice. Un même choc dure plusieurs pas : son énergie s'ajoute.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shock {
    energy: f64,
    /// Dégât déjà compté pour ce choc.
    counted: f64,
    /// Pas depuis la dernière touche.
    quiet: u32,
    blade: u32,
}

/// Choc en cours sur une pièce qui n'a qu'un seuil : le dégât se déduit de l'énergie.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Blow {
    energy: f64,
    quiet: u32,
}

impl Blow {
    /// Ajoute l'énergie d'un pas ; rend l'énergie du choc avant et après.
    fn feed(&mut self, energy: f64, gap_s: f64) -> Option<[f64; 2]> {
        if energy <= 0.0 {
            self.quiet = self.quiet.saturating_add(1);
            return None;
        }
        if f64::from(self.quiet) * 1e-3 >= gap_s {
            self.energy = 0.0;
        }
        self.quiet = 0;
        let before = self.energy;
        self.energy += energy;
        Some([before, self.energy])
    }
}

/// Part du chemin entre le début du dégât et la rupture.
fn share([start, end]: [f64; 2], energy: f64) -> f64 {
    ((energy - start) / (end - start)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, Default)]
struct Hit {
    /// Part comptée pour la pale.
    energy: f64,
    /// Énergie d'approche entière.
    raw: f64,
    /// D'une touche forte.
    point: DVec3,
    normal: DVec3,
    speed: f64,
}

impl Hit {
    fn add(&mut self, t: &Touch, share: f64) {
        if t.energy > self.energy {
            (self.point, self.normal, self.speed) = (t.point, t.normal, t.speed);
        }
        self.energy += share * t.energy;
        self.raw += t.energy;
    }
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    blades: usize,
    /// Début du dégât, puis rupture, de chaque pale.
    energy: [[[f64; 2]; MAX_BLADES]; 4],
    motor: [[f64; 2]; 4],
    arm: [[f64; 2]; 4],
    frame: [f64; 2],
    cells: [f64; 2],
    strap: [f64; 2],
}

/// État des pièces autres que les pales : réglage réaliste seulement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Wear {
    motors: [f64; 4],
    arms: [f64; 4],
    /// Côté vers lequel penche le moteur d'un bras fendu, dans le corps.
    lean: [DVec2; 4],
    frame: f64,
    cells: f64,
    strap: f64,
    /// Énergie descendue de chaque hélice vers son moteur et son bras.
    chains: [Blow; 4],
    frame_blow: Blow,
    cells_blow: Blow,
    /// Variation de vitesse due aux chocs récents, dans le corps, et son maximum du choc.
    jolt: DVec3,
    jolt_peak: f64,
}

#[derive(Clone, Debug)]
pub struct Damage {
    level: Level,
    seed: u64,
    /// Nombre de drones neufs reçus : change la solidité tirée au sort.
    life: u64,
    limits: Limits,
    /// Fraction manquante, par rotor puis par pale.
    blades: [[f64; MAX_BLADES]; 4],
    shocks: [Shock; 4],
    wear: Wear,
    faults: Faults,
    /// Touches du pas en cours ; toujours vides entre deux pas.
    hits: [Hit; 4],
    frame_hit: Hit,
    cells_hit: f64,
    jolt_hit: DVec3,
}

impl Damage {
    /// Sans section `[damage]`, seul [`Level::Off`] est possible.
    pub fn new(p: &DroneParams, level: Level, seed: u64) -> Self {
        let mut new = Self {
            level: if p.damage.is_some() {
                level
            } else {
                Level::Off
            },
            seed,
            life: 0,
            limits: Limits {
                blades: 0,
                energy: [[[0.0; 2]; MAX_BLADES]; 4],
                motor: [[0.0; 2]; 4],
                arm: [[0.0; 2]; 4],
                frame: [0.0; 2],
                cells: [0.0; 2],
                strap: [0.0; 2],
            },
            blades: [[0.0; MAX_BLADES]; 4],
            shocks: [Shock::default(); 4],
            wear: Wear::default(),
            faults: Faults::default(),
            hits: [Hit::default(); 4],
            frame_hit: Hit::default(),
            cells_hit: 0.0,
            jolt_hit: DVec3::ZERO,
        };
        new.draw_limits(p);
        new
    }

    pub fn level(&self) -> Level {
        self.level
    }

    /// Faux : rien à calculer pendant ce vol.
    pub fn is_on(&self) -> bool {
        self.level != Level::Off
    }

    fn is_realistic(&self) -> bool {
        self.level == Level::Realistic
    }

    /// Fraction manquante des pales d'un rotor.
    pub fn blades(&self, rotor: usize) -> &[f64] {
        &self.blades[rotor][..self.limits.blades]
    }

    /// Dégât d'une autre pièce, de 0 à 1 ; `rotor` ne compte que pour un moteur ou un bras.
    pub fn part(&self, part: Part, rotor: usize) -> f64 {
        match part {
            Part::Blade => {
                self.blades(rotor).iter().sum::<f64>() / self.limits.blades.max(1) as f64
            }
            Part::Motor => self.wear.motors[rotor],
            Part::Arm => self.wear.arms[rotor],
            Part::Frame => self.wear.frame,
            Part::Cells => self.wear.cells,
            Part::Strap => self.wear.strap,
        }
    }

    /// Défauts des rotors, à donner à [`drone_core::step_faulty`], qui fait tourner les hélices.
    pub fn faults_mut(&mut self) -> &mut Faults {
        &mut self.faults
    }

    pub fn faults(&self) -> &Faults {
        &self.faults
    }

    /// Impose l'état d'une pale, pour un essai ou une leçon. À faire suivre de
    /// [`Damage::apply`]. Sans effet si les dégâts sont désactivés.
    pub fn set_blade(&mut self, rotor: usize, blade: usize, missing: f64) {
        if !self.is_on() || missing.is_nan() {
            return;
        }
        if let Some(x) = self.blades.get_mut(rotor).and_then(|b| b.get_mut(blade)) {
            *x = missing.clamp(0.0, 1.0);
        }
    }

    /// Drone neuf, au réglage demandé.
    pub fn renew(&mut self, p: &DroneParams, level: Level) {
        let life = self.life.wrapping_add(1);
        *self = Self::new(p, level, self.seed);
        self.life = life;
        self.draw_limits(p);
    }

    fn draw_limits(&mut self, p: &DroneParams) {
        let Some(d) = &p.damage else { return };
        let (seed, life) = (self.seed, self.life);
        let spread = |pair: [f64; 2], part: usize| {
            let luck = luck(seed, life, part);
            pair.map(|e| e * (1.0 + SPREAD * luck))
        };
        let l = &mut self.limits;
        l.blades = d.blade_count as usize;
        for (rotor, blades) in l.energy.iter_mut().enumerate() {
            for (blade, limits) in blades.iter_mut().enumerate() {
                *limits = spread(d.blade_j, rotor * MAX_BLADES + blade);
            }
        }
        // Rangs suivants : les pales gardent leur solidité d'avant ces pièces.
        for rotor in 0..4 {
            l.motor[rotor] = spread(d.motor_j, 16 + rotor);
            l.arm[rotor] = spread(d.arm_j, 20 + rotor);
        }
        l.frame = spread(d.frame_j, 24);
        l.strap = spread(d.strap_mps, 26);
        if let Some(z) = battery(d) {
            l.cells = spread(z.energy_j, 25);
        }
    }

    /// Touches d'un sous-pas.
    pub fn absorb(&mut self, p: &DroneParams, touches: &Touches) {
        let Some(d) = p.damage.as_ref().filter(|_| self.is_on()) else {
            return;
        };
        let shift = self.shift(p);
        for t in touches.as_slice() {
            self.feel(p, d, shift, t);
        }
    }

    fn feel(&mut self, p: &DroneParams, d: &DamageParams, shift: DVec3, t: &Touch) {
        if t.speed < MIN_SPEED {
            return;
        }
        // Les boîtes viennent avant les rotors.
        if let Some(rotor) = t.part.checked_sub(p.boxes.len()) {
            self.hits[rotor].add(t, d.blade_share);
        } else if self.is_realistic() {
            // Les zones sont décrites autour du centre de gravité du drone entier.
            let seen = Touch {
                point: t.point + shift,
                ..*t
            };
            match place(p, &seen) {
                Place::Zone(ZoneKind::Battery) => self.cells_hit += t.energy,
                // Caméra et antennes : sans effet pour l'instant.
                Place::Zone(_) => {}
                _ => self.frame_hit.add(t, 1.0),
            }
        }
        if self.is_realistic() {
            self.jolt_hit += t.normal * (2.0 * t.energy / (t.speed * p.body.mass_kg));
        }
    }

    /// Fin d'un pas de 1 ms : dégâts nouveaux, au plus un par pièce. `omega` : régime des
    /// rotors, pour le coup de pale.
    pub fn finish_step(&mut self, p: &DroneParams, omega: &[f64; 4]) -> Outcome {
        let mut out = Outcome::NONE;
        let Some(d) = p.damage.as_ref().filter(|_| self.is_on()) else {
            return out;
        };
        if !self.is_realistic() {
            for (rotor, change) in out.changes.iter_mut().take(4).enumerate() {
                *change = self.finish_rotor(d, rotor);
            }
            return out;
        }
        let shift = self.shift(p);
        let mut frame = std::mem::take(&mut self.frame_hit);
        for rotor in 0..4 {
            let hit = std::mem::take(&mut self.hits[rotor]);
            let r = &p.rotors[rotor];
            let lever = (hit.point + shift - DVec3::from_array(r.pos_m)).truncate();
            let turning = Turning {
                omega: omega[rotor],
                radius: 0.5 * r.prop.diameter_m,
                inertia: r.j_kg_m2,
            };
            let (change, strike, rest) = self.finish_blade(d, rotor, &hit, lever, turning);
            out.changes[rotor] = change;
            out.strikes[rotor] = Strike {
                energy: strike,
                point: hit.point,
            };
            // Chaîne : ce que la pale n'a pas pris descend au moteur, au bras, puis au châssis.
            let w = &mut self.wear;
            if let Some([before, after]) = w.chains[rotor].feed(rest, d.shock_gap_s) {
                let rise = |part, limits: [f64; 2], x: &mut f64| {
                    let more = share(limits, after) - share(limits, before);
                    let was = *x;
                    *x = (was + more).min(1.0);
                    (*x > was).then_some(Change {
                        part,
                        rotor,
                        blade: 0,
                        before: was,
                        after: *x,
                        energy: after,
                        point: hit.point,
                        speed: hit.speed,
                    })
                };
                out.changes[4 + rotor] =
                    rise(Part::Motor, self.limits.motor[rotor], &mut w.motors[rotor]);
                let arm = rise(Part::Arm, self.limits.arm[rotor], &mut w.arms[rotor]);
                if arm.is_some_and(|c| c.before == 0.0) {
                    w.lean[rotor] = hit.normal.truncate().normalize_or_zero();
                }
                out.changes[8 + rotor] = arm;
                frame.add(
                    &Touch {
                        energy: rest,
                        point: hit.point,
                        normal: hit.normal,
                        speed: hit.speed,
                        ..Touch::default()
                    },
                    1.0,
                );
            }
        }
        let w = &mut self.wear;
        let rise = |part, limits: [f64; 2], [before, after]: [f64; 2], x: &mut f64| {
            let more = share(limits, after) - share(limits, before);
            let was = *x;
            *x = (was + more).min(1.0);
            (*x > was).then_some(Change {
                part,
                rotor: 0,
                blade: 0,
                before: was,
                after: *x,
                energy: after,
                point: frame.point,
                speed: frame.speed,
            })
        };
        if let Some(blow) = w.frame_blow.feed(frame.raw, d.shock_gap_s) {
            out.changes[12] = rise(Part::Frame, self.limits.frame, blow, &mut w.frame);
        }
        let cells = std::mem::take(&mut self.cells_hit) + d.frame_share * frame.raw;
        if let Some(blow) = w.cells_blow.feed(cells, d.shock_gap_s)
            && battery(d).is_some()
        {
            out.changes[13] = rise(Part::Cells, self.limits.cells, blow, &mut w.cells);
        }
        // Sangle : variation de vitesse des 20 dernières millisecondes, chocs seuls.
        w.jolt = w.jolt * (-1e-3 / STRAP_MEMORY_S).exp() + std::mem::take(&mut self.jolt_hit);
        let pull = w.jolt.length();
        if pull < MIN_SPEED {
            w.jolt_peak = 0.0;
        } else if pull > w.jolt_peak && battery(d).is_some() {
            let held = w.strap < 1.0;
            out.changes[14] = rise(
                Part::Strap,
                self.limits.strap,
                [w.jolt_peak, pull],
                &mut w.strap,
            );
            w.jolt_peak = pull;
            if held && w.strap >= 1.0 {
                out.shift = Some(self.shift(p));
            }
        }
        out
    }

    /// Déplacement du centre de gravité quand la batterie est partie, dans le corps.
    fn shift(&self, p: &DroneParams) -> DVec3 {
        let gone = p.damage.as_ref().and_then(battery);
        match gone.filter(|_| self.wear.strap >= 1.0) {
            Some(z) => DVec3::from_array(z.pos_m) * (-z.mass_kg / (p.body.mass_kg - z.mass_kg)),
            None => DVec3::ZERO,
        }
    }

    fn finish_rotor(&mut self, d: &DamageParams, rotor: usize) -> Option<Change> {
        let hit = std::mem::take(&mut self.hits[rotor]);
        let shock = &mut self.shocks[rotor];
        if hit.energy <= 0.0 {
            shock.quiet = shock.quiet.saturating_add(1);
            return None;
        }
        let blades = &mut self.blades[rotor][..self.limits.blades];
        if shock.energy == 0.0 || f64::from(shock.quiet) * 1e-3 >= d.shock_gap_s {
            // Sans position des pales, le choc va à la première encore présente.
            let present = blades.iter().position(|x| *x < 1.0)?;
            *shock = Shock {
                blade: present as u32,
                ..Shock::default()
            };
        }
        shock.quiet = 0;
        shock.energy += hit.energy;
        self.count_blade(rotor, &hit)
    }

    /// Dégât de la pale du choc en cours, d'après l'énergie qu'il a réunie.
    fn count_blade(&mut self, rotor: usize, hit: &Hit) -> Option<Change> {
        let shock = &mut self.shocks[rotor];
        let blade = shock.blade as usize;
        let total = share(self.limits.energy[rotor][blade], shock.energy);
        let more = total - shock.counted;
        let before = self.blades[rotor][blade];
        if more <= 0.0 || before >= 1.0 {
            return None;
        }
        shock.counted = total;
        self.blades[rotor][blade] = (before + more).min(1.0);
        Some(Change {
            part: Part::Blade,
            rotor,
            blade,
            before,
            after: self.blades[rotor][blade],
            energy: shock.energy,
            point: hit.point,
            speed: hit.speed,
        })
    }

    /// Réglage réaliste : la pale touchée est celle qui passe devant l'obstacle, et une hélice
    /// qui tourne le frappe. Rend le dégât, l'énergie prise au rotor, et l'énergie d'approche
    /// qui continue vers le moteur. `lever` : du moyeu au point touché.
    fn finish_blade(
        &mut self,
        d: &DamageParams,
        rotor: usize,
        hit: &Hit,
        lever: DVec2,
        turning: Turning,
    ) -> (Option<Change>, f64, f64) {
        let shock = &mut self.shocks[rotor];
        if hit.raw <= 0.0 {
            shock.quiet = shock.quiet.saturating_add(1);
            return (None, 0.0, 0.0);
        }
        let count = self.limits.blades;
        let blades = &self.blades[rotor][..count];
        let present = blades.iter().filter(|x| **x < 1.0).count();
        // Angle de la pale `k` dans le corps, et écart à la direction du point touché.
        let away = |k: usize| {
            let angle = self.faults.phase[rotor] + TAU * k as f64 / count as f64;
            let turn = (lever.to_angle() - angle).rem_euclid(TAU);
            turn.min(TAU - turn)
        };
        let nearest = (0..count)
            .filter(|k| blades[*k] < 1.0)
            .min_by(|a, b| away(*a).total_cmp(&away(*b)));
        let Some(blade) = nearest else {
            // Plus d'hélice : le moteur prend tout.
            return (None, 0.0, hit.raw);
        };
        let mut strike = 0.0;
        if turning.omega > 0.0 && lever.length() >= d.hub_radius_m {
            let tip = turning.omega * turning.radius;
            let between = TAU / (turning.omega * present as f64);
            let bite = (hit.speed * between / FULL_BITE_M).min(1.0);
            let spin = 0.5 * turning.inertia * turning.omega * turning.omega;
            strike = (0.5 * d.blade_mass_kg / 3.0 * tip * tip * bite).min(spin);
        }
        let fresh = shock.energy == 0.0
            || f64::from(shock.quiet) * 1e-3 >= d.shock_gap_s
            || shock.blade as usize != blade;
        if fresh {
            *shock = Shock {
                blade: blade as u32,
                ..Shock::default()
            };
        }
        shock.quiet = 0;
        // La pale ne prend pas plus que ce qui la rompt.
        let end = self.limits.energy[rotor][blade][1];
        let taken = hit.energy.min((end - shock.energy).max(0.0));
        shock.energy += hit.energy + strike;
        (self.count_blade(rotor, hit), strike, hit.raw - taken)
    }

    /// Part de poussée restante d'une hélice.
    pub fn thrust_left(&self, rotor: usize) -> f64 {
        let blades = self.blades(rotor);
        if blades.is_empty() {
            return 1.0;
        }
        let mean = blades.iter().map(|x| thrust_left(*x)).sum::<f64>() / blades.len() as f64;
        match self.level {
            Level::Off => 1.0,
            Level::Simplified => mean.max(SIMPLIFIED_FLOOR),
            Level::Realistic if self.wear.arms[rotor] >= 1.0 => 0.0,
            Level::Realistic => mean,
        }
    }

    /// Écrit dans `effective`, copie de `base`, le drone dans son état actuel, et met à jour
    /// les défauts des rotors. Sur place : le vol n'alloue rien.
    pub fn apply(&mut self, base: &DroneParams, effective: &mut DroneParams) {
        let shift = self.shift(base);
        let moved = |at: [f64; 3]| (DVec3::from_array(at) - shift).to_array();
        for (i, (from, to)) in base.rotors.iter().zip(&mut effective.rotors).enumerate() {
            let left = self.thrust_left(i);
            to.prop.kf = from.prop.kf * left;
            to.prop.kq = from.prop.kq * left;
            to.prop.lambda = from.prop.lambda * left;
            to.prop.kh = from.prop.kh * left;
            to.prop.km = from.prop.km * left;
            to.pos_m = moved(from.pos_m);
            to.motor.i0_a = from.motor.i0_a * (1.0 + BENT_SHAFT_CURRENT * self.wear.motors[i]);
            // Hélice perdue : il ne reste que le moteur pour toucher le décor.
            let gone = self.is_realistic() && self.blades(i).iter().all(|x| *x >= 1.0);
            to.prop.diameter_m = match base.damage.as_ref().filter(|_| gone) {
                Some(d) => 2.0 * d.motor_radius_m,
                None => from.prop.diameter_m,
            };
            let fault = self.rotor_fault(base, i);
            if fault.unbalance != self.faults.rotors[i].unbalance {
                self.faults.rebase(i);
            }
            self.faults.rotors[i] = fault;
        }
        for (from, to) in base.boxes.iter().zip(&mut effective.boxes) {
            to.pos_m = moved(from.pos_m);
        }
        let (from, to) = (&base.body, &mut effective.body);
        (to.cop_m, to.imu_pos_m) = (moved(from.cop_m), moved(from.imu_pos_m));
        (to.mass_kg, to.inertia_kg_m2) = (from.mass_kg, from.inertia_kg_m2);
        if let Some(z) = base.damage.as_ref().and_then(battery)
            && self.wear.strap >= 1.0
        {
            to.mass_kg = from.mass_kg - z.mass_kg;
            to.inertia_kg_m2 = z.removed_from(from.mass_kg, from.inertia_kg_m2);
        }
        let worse = 1.0 + WORN_CELLS_OHM * self.wear.cells;
        effective.battery.r0_ohm = base.battery.r0_ohm * worse;
        effective.battery.r1_ohm = base.battery.r1_ohm * worse;
    }

    fn rotor_fault(&self, p: &DroneParams, rotor: usize) -> RotorFault {
        let Some(d) = p.damage.as_ref().filter(|_| self.is_realistic()) else {
            return RotorFault::default();
        };
        let w = &self.wear;
        let radius = 0.5 * p.rotors[rotor].prop.diameter_m;
        let blades = self.blades(rotor);
        let (mut heavy, mut lift, mut total) = (DVec2::ZERO, DVec2::ZERO, 0.0);
        for (k, missing) in blades.iter().enumerate() {
            let along = DVec2::from_angle(TAU * k as f64 / blades.len() as f64);
            // Bout parti : masse `x·m` au rayon `R·(1 − x/2)`. Le côté lourd est en face.
            heavy -= along * (d.blade_mass_kg * missing * radius * (1.0 - 0.5 * missing));
            let pull = thrust_left(*missing);
            lift += along * pull;
            total += pull;
        }
        // Coupes égales : ni balourd ni portance décalée, pas même une erreur d'arrondi.
        if blades.iter().all(|x| *x == blades[0]) {
            (heavy, lift) = (DVec2::ZERO, DVec2::ZERO);
        }
        let broken = w.arms[rotor] >= 1.0;
        RotorFault {
            unbalance: heavy + DVec2::X * (BENT_SHAFT_KG_M * w.motors[rotor]),
            thrust_offset: if total > 0.0 && !broken {
                lift * (LIFT_RADIUS * radius / total)
            } else {
                DVec2::ZERO
            },
            lean: if broken {
                DVec2::ZERO
            } else {
                w.lean[rotor] * (CRACKED_ARM_RAD * w.arms[rotor])
            },
            seized: w.motors[rotor] >= 1.0,
            cut: w.frame >= 1.0 || w.cells >= 1.0 || w.strap >= 1.0,
        }
    }

    /// Entre deux pas seulement. La solidité se retrouve depuis la graine.
    pub fn visit(&mut self, f: &mut Fields, p: &DroneParams) {
        let mut level = self.level as u64;
        f.u64(&mut level);
        self.level = Level::from_index(level).unwrap_or_default();
        let life = self.life;
        f.u64(&mut self.life);
        f.f64s(self.blades.as_flattened_mut());
        for s in &mut self.shocks {
            f.f64(&mut s.energy);
            f.f64(&mut s.counted);
            f.u32(&mut s.quiet);
            f.u32(&mut s.blade);
            // Un fichier abîmé ne doit pas désigner une pale qui n'existe pas.
            s.blade = s.blade.min(self.limits.blades.max(1) as u32 - 1);
        }
        if self.life != life {
            self.draw_limits(p);
        }
    }

    /// Suite de [`Damage::visit`], ajoutée avec le réglage réaliste : à écrire après tout ce
    /// qu'un point de reprise contenait déjà.
    pub fn visit_wear(&mut self, f: &mut Fields) {
        let w = &mut self.wear;
        f.f64s(&mut self.faults.phase);
        self.faults.carried.iter_mut().for_each(|c| f.vec(c));
        f.f64s(&mut w.motors);
        f.f64s(&mut w.arms);
        for lean in &mut w.lean {
            f.f64s(lean.as_mut());
        }
        f.f64(&mut w.frame);
        f.f64(&mut w.cells);
        f.f64(&mut w.strap);
        let blows = w.chains.iter_mut();
        for b in blows.chain([&mut w.frame_blow, &mut w.cells_blow]) {
            f.f64(&mut b.energy);
            f.u32(&mut b.quiet);
        }
        f.vec(&mut w.jolt);
        f.f64(&mut w.jolt_peak);
    }
}

/// Rotor au moment d'un choc.
#[derive(Clone, Copy)]
struct Turning {
    omega: f64,
    /// De l'hélice neuve.
    radius: f64,
    inertia: f64,
}

fn battery(d: &DamageParams) -> Option<&Zone> {
    d.zones.iter().find(|z| z.kind == ZoneKind::Battery)
}

fn thrust_left(missing: f64) -> f64 {
    let above = THRUST_LEFT.iter().position(|[x, _]| missing <= *x);
    let k = above.unwrap_or(THRUST_LEFT.len() - 1).max(1);
    let ([a, u], [b, v]) = (THRUST_LEFT[k - 1], THRUST_LEFT[k]);
    u + (v - u) * (missing - a) / (b - a)
}

/// Entre -1 et 1. Sans lien avec le bruit des capteurs, qui ne doit pas dépendre des dégâts.
fn luck(seed: u64, life: u64, part: usize) -> f64 {
    let mut h = blake3::Hasher::new();
    h.update(b"degats");
    for x in [seed, life, part as u64] {
        h.update(&x.to_le_bytes());
    }
    let word = h.finalize().as_bytes()[..8]
        .iter()
        .fold(0u64, |w, b| w << 8 | u64::from(*b));
    (word >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> DroneParams {
        DroneParams::from_toml(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
        ))
        .unwrap()
    }

    fn new(p: &DroneParams) -> Damage {
        Damage::new(p, Level::Simplified, 1)
    }

    /// Un pas pendant lequel l'hélice 0 reçoit `energy` joules, pour la pale.
    fn hit(d: &mut Damage, p: &DroneParams, energy: f64, speed: f64) -> bool {
        let sheet = p.damage.as_ref().unwrap();
        let touch = Touch {
            part: p.boxes.len(),
            point: DVec3::X,
            normal: DVec3::NEG_X,
            speed,
            impulse: 1.0,
            energy: energy / sheet.blade_share,
            object_id: 1,
        };
        d.feel(p, sheet, DVec3::ZERO, &touch);
        d.finish_step(p, &[0.0; 4]).changes[0].is_some()
    }

    fn wait(d: &mut Damage, p: &DroneParams, steps: usize) {
        for _ in 0..steps {
            assert!(!d.finish_step(p, &[0.0; 4]).any());
        }
    }

    fn copy(from: &mut Damage, into: &mut Damage, p: &DroneParams) {
        let mut words = [0; 128];
        let mut f = Fields::save(&mut words);
        from.visit(&mut f, p);
        from.visit_wear(&mut f);
        let mut f = Fields::load(&mut words);
        into.visit(&mut f, p);
        into.visit_wear(&mut f);
    }

    /// 0,2 J deux fois : rien si ce sont deux chocs, un dégât si c'est le même.
    #[test]
    fn a_shock_ends_after_20_ms_without_contact() {
        let p = params();
        for (steps, same) in [(19, true), (20, false)] {
            let mut d = new(&p);
            assert!(!hit(&mut d, &p, 0.2, 2.0));
            wait(&mut d, &p, steps);
            assert_eq!(hit(&mut d, &p, 0.2, 2.0), same, "{steps} ms");
        }
    }

    #[test]
    fn a_shock_goes_on_after_a_checkpoint() {
        let p = params();
        for (before, after, same) in [(10, 9, true), (10, 10, false)] {
            let mut d = new(&p);
            hit(&mut d, &p, 0.2, 2.0);
            wait(&mut d, &p, before);
            let mut again = new(&p);
            copy(&mut d, &mut again, &p);
            wait(&mut again, &p, after);
            assert_eq!(hit(&mut again, &p, 0.2, 2.0), same);
        }
    }

    #[test]
    fn slow_contacts_are_not_shocks() {
        let p = params();
        assert!(!hit(&mut new(&p), &p, 1.0, 0.29));
        assert!(hit(&mut new(&p), &p, 1.0, 0.31));
    }

    /// Fichier forgé : pale inexistante, compteur au maximum.
    #[test]
    fn absurd_fields_never_panic() {
        let p = params();
        let mut d = new(&p);
        d.shocks[0] = Shock {
            energy: 0.2,
            blade: u32::MAX,
            ..Shock::default()
        };
        d.life = u64::MAX;
        let mut again = new(&p);
        copy(&mut d, &mut again, &p);
        assert!(hit(&mut again, &p, 1.0, 2.0));
        again.renew(&p, Level::Simplified);
        assert_eq!(again.blades(0), [0.0; 3]);
    }
}
