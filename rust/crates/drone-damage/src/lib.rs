//! Dégâts du drone, calculés depuis l'énergie de ses chocs : ni thread, ni horloge, ni
//! entrée-sortie, ni allocation en vol. Mêmes chocs, même graine, mêmes dégâts.
//!
//! À chaque sous-pas, [`Damage::absorb`] ; à la fin du pas de 1 ms, [`Damage::finish_step`],
//! puis [`Damage::apply`] si un dégât a changé. L'effet agit donc au pas suivant.
mod zone;

use drone_core::{Fields, Touch, Touches};
use drone_params::{DamageParams, DroneParams};
use glam::DVec3;
pub use zone::{Place, place};

/// Pales prévues par hélice.
pub const MAX_BLADES: usize = 4;
/// En dessous, un contact est un appui, pas un choc.
const MIN_SPEED: f64 = 0.3;
/// Une hélice garde au moins cette part de sa poussée dans le réglage simplifié.
const SIMPLIFIED_FLOOR: f64 = 0.45;
/// Solidité tirée au sort pour chaque pale, autour de 1.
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Off,
    /// Hélices seulement, et toujours de quoi rentrer.
    Simplified,
}

impl Level {
    pub fn from_index(n: u64) -> Option<Self> {
        [Self::Off, Self::Simplified].get(n as usize).copied()
    }
}

/// Dégât d'une hélice pendant un pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub rotor: usize,
    pub blade: usize,
    /// Fraction manquante de la pale : 1, elle est partie.
    pub before: f64,
    pub after: f64,
    /// Énergie du choc en cours, en joules.
    pub energy: f64,
    /// Dans le corps.
    pub point: DVec3,
    pub speed: f64,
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

#[derive(Clone, Copy, Debug, Default)]
struct Hit {
    energy: f64,
    point: DVec3,
    speed: f64,
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    blades: usize,
    /// Début du dégât, puis rupture, de chaque pale.
    energy: [[[f64; 2]; MAX_BLADES]; 4],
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
    /// Touches du pas en cours ; toujours vide entre deux pas.
    hits: [Hit; 4],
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
            },
            blades: [[0.0; MAX_BLADES]; 4],
            shocks: [Shock::default(); 4],
            hits: [Hit::default(); 4],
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

    /// Fraction manquante des pales d'un rotor.
    pub fn blades(&self, rotor: usize) -> &[f64] {
        &self.blades[rotor][..self.limits.blades]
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
        self.limits.blades = d.blade_count as usize;
        for (rotor, blades) in self.limits.energy.iter_mut().enumerate() {
            for (blade, limits) in blades.iter_mut().enumerate() {
                let luck = luck(self.seed, self.life, rotor * MAX_BLADES + blade);
                *limits = d.blade_j.map(|e| e * (1.0 + SPREAD * luck));
            }
        }
    }

    /// Touches d'un sous-pas.
    pub fn absorb(&mut self, p: &DroneParams, touches: &Touches) {
        let Some(d) = p.damage.as_ref().filter(|_| self.is_on()) else {
            return;
        };
        for t in touches.as_slice() {
            // Les boîtes viennent avant les rotors.
            if let Some(rotor) = t.part.checked_sub(p.boxes.len()) {
                self.add(d, rotor, t);
            }
        }
    }

    fn add(&mut self, d: &DamageParams, rotor: usize, t: &Touch) {
        if t.speed < MIN_SPEED {
            return;
        }
        let hit = &mut self.hits[rotor];
        if t.energy > hit.energy {
            (hit.point, hit.speed) = (t.point, t.speed);
        }
        hit.energy += d.blade_share * t.energy;
    }

    /// Fin d'un pas de 1 ms : dégâts nouveaux, au plus un par hélice.
    pub fn finish_step(&mut self, p: &DroneParams) -> [Option<Change>; 4] {
        let Some(d) = p.damage.as_ref().filter(|_| self.is_on()) else {
            return [None; 4];
        };
        std::array::from_fn(|rotor| self.finish_rotor(d, rotor))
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
        let blade = shock.blade as usize;
        let [start, end] = self.limits.energy[rotor][blade];
        let total = ((shock.energy - start) / (end - start)).clamp(0.0, 1.0);
        let more = total - shock.counted;
        let before = blades[blade];
        if more <= 0.0 || before >= 1.0 {
            return None;
        }
        shock.counted = total;
        blades[blade] = (before + more).min(1.0);
        Some(Change {
            rotor,
            blade,
            before,
            after: blades[blade],
            energy: shock.energy,
            point: hit.point,
            speed: hit.speed,
        })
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
        }
    }

    /// Écrit dans `effective`, copie de `base`, les hélices abîmées. Sur place : le vol
    /// n'alloue rien.
    pub fn apply(&self, base: &DroneParams, effective: &mut DroneParams) {
        for (i, (from, to)) in base.rotors.iter().zip(&mut effective.rotors).enumerate() {
            let left = self.thrust_left(i);
            to.prop.kf = from.prop.kf * left;
            to.prop.kq = from.prop.kq * left;
            to.prop.lambda = from.prop.lambda * left;
            to.prop.kh = from.prop.kh * left;
            to.prop.km = from.prop.km * left;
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
        d.add(sheet, 0, &touch);
        d.finish_step(p)[0].is_some()
    }

    fn wait(d: &mut Damage, p: &DroneParams, steps: usize) {
        for _ in 0..steps {
            assert_eq!(d.finish_step(p), [None; 4]);
        }
    }

    fn copy(from: &mut Damage, into: &mut Damage, p: &DroneParams) {
        let mut words = [0; 64];
        from.visit(&mut Fields::save(&mut words), p);
        into.visit(&mut Fields::load(&mut words), p);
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
