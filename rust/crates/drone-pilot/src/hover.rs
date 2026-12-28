//! Stationnaire calculé depuis la fiche du drone, sans aucune valeur propre à un modèle.
use crate::rates::setting;
use drone_core::{Environment, Inputs, SUBSTEP_S, State, World, step};
use drone_params::DroneParams;
use glam::{DQuat, DVec3};

/// Début de course des gaz : 1050 µs, valeur d'usine de Betaflight.
const MIN_CHECK: f64 = 0.05;

/// Ce que Betaflight fait du manche des gaz, sans correction d'attitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throttle {
    /// Commande des moteurs, gaz en bas, de 0 à 1.
    idle: f64,
    limit: Limit,
}

/// `throttle_limit_type`, avec sa part de 0 à 1.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Limit {
    Off,
    /// Toute la course du manche, moins forte.
    Scale(f64),
    /// Coupée au-dessus.
    Clip(f64),
}

impl Default for Throttle {
    /// Réglages d'usine : ralenti de 5,5 %, aucune limite.
    fn default() -> Self {
        Self {
            idle: 0.055,
            limit: Limit::Off,
        }
    }
}

impl Throttle {
    pub fn read(settings: &str) -> Result<Self, String> {
        let number = |name: &str, unit: f64| {
            setting(settings, name)
                .map(|v| v.parse::<u16>().map(|x| f64::from(x) / unit))
                .transpose()
                .map_err(|_| format!("{name} : nombre attendu"))
        };
        let share = number("throttle_limit_percent", 100.0)?.unwrap_or(1.0);
        let limit = match setting(settings, "throttle_limit_type") {
            None | Some("OFF") => Limit::Off,
            Some("SCALE") => Limit::Scale(share),
            Some("CLIP") => Limit::Clip(share),
            Some(other) => return Err(format!("throttle_limit_type {other} : inconnu")),
        };
        let idle = number("motor_idle", 10_000.0)?.unwrap_or(Self::default().idle);
        Ok(Self { idle, limit })
    }

    /// Commande des moteurs pour ce manche.
    pub fn command(self, stick: f64) -> f64 {
        let asked = ((stick - MIN_CHECK) / (1.0 - MIN_CHECK)).max(0.0);
        let kept = match self.limit {
            Limit::Off => asked,
            Limit::Scale(share) => asked * share,
            Limit::Clip(share) => asked.min(share),
        };
        self.idle + (1.0 - self.idle) * kept
    }

    /// Manche pour cette commande. Plus d'un : hors de portée avec ces réglages.
    pub fn stick(self, command: f64) -> f64 {
        let kept = ((command - self.idle) / (1.0 - self.idle)).max(0.0);
        let asked = match self.limit {
            Limit::Off => kept,
            Limit::Scale(share) => kept / share,
            Limit::Clip(share) if kept > share => f64::INFINITY,
            Limit::Clip(_) => kept,
        };
        MIN_CHECK + (1.0 - MIN_CHECK) * asked
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hover {
    /// Régime des moteurs, rad/s.
    pub omega: f64,
    /// Manche des gaz, de 0 à 1.
    pub throttle: f64,
    /// Commande des moteurs, de 0 à 1.
    pub command: f64,
}

/// Batterie pleine, loin du sol. `None` si le drone ne peut pas se porter.
pub fn hover(p: &DroneParams, env: &Environment, range: Throttle) -> Option<Hover> {
    push(p, env, range, env.gravity)
}

/// Gaz qui donnent cette poussée par kilo, en m/s², sur place. `None` : trop pour ce drone.
pub fn push(p: &DroneParams, env: &Environment, range: Throttle, wanted: f64) -> Option<Hover> {
    let world = World::flat(-1e6);
    // 0,5 s : les moteurs sont stabilisés, la batterie n'a presque pas baissé. Plus long, dix
    // constantes de temps, pour de grandes hélices.
    let r = &p.rotors[0];
    let lag_s = r.j_kg_m2 * r.motor.r_eff_ohm * r.motor.kv_rad_s_v.powi(2);
    let steps = (0.5_f64.max(10.0 * lag_s) / SUBSTEP_S).round() as usize;
    let settle = |command: f64| {
        let mut s = State::new(p, DVec3::ZERO, DQuat::IDENTITY);
        let input = Inputs {
            motor_cmd: [command; 4],
            wind: [DVec3::ZERO; 5],
            env: env.clone(),
        };
        for _ in 0..steps {
            s.velocity = DVec3::ZERO;
            step(&mut s, p, &input, &world, SUBSTEP_S);
        }
        s
    };
    if settle(range.command(1.0)).specific_force.z < wanted {
        return None;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if settle(middle).specific_force.z < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(Hover {
        omega: settle(high).omega[0],
        throttle: range.stick(high),
        command: high,
    })
}

/// Poussée par kilo et manche des gaz, croissants, jusqu'au plus fort que ce drone sait donner, sur
/// Terre, au ralenti d'usine et sans limite de gaz.
pub fn table(p: &DroneParams) -> Vec<[f64; 2]> {
    let pushes = (1..40).map(|k| 2.0 * f64::from(k));
    let env = Environment::default();
    pushes
        .map_while(|wanted| Some([wanted, push(p, &env, Throttle::default(), wanted)?.throttle]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Option<Hover> {
        hover(
            &DroneParams::from_toml(text).unwrap(),
            &Environment::default(),
            Throttle::default(),
        )
    }

    fn titan() -> Environment {
        Environment {
            gravity: 1.35,
            rho: 5.4,
            sound_speed: 195.0,
            ..Environment::default()
        }
    }

    /// Nombres du calcul d'avant les réglages lus (27d2d5e) : la Terre n'a pas bougé.
    #[test]
    fn earth_hover_is_unchanged() {
        let five =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let reference = include_str!(
            "../../../../extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml"
        );
        let whoop = include_str!(
            "../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"
        );
        for (text, omega, throttle) in [
            (five, 1062.5733818264173, 0.24678530011858263),
            (reference, 1094.6626572296375, 0.2522826018156829),
            (whoop, 3384.6651288028665, 0.3578731698333901),
        ] {
            let h = of(text).unwrap();
            // Pas au bit près : une autre machine peut arrondir autrement.
            assert!((h.omega / omega - 1.0).abs() < 1e-12, "{h:?}");
            assert!((h.throttle / throttle - 1.0).abs() < 1e-12, "{h:?}");
        }
    }

    /// Vitesse vers le haut après 10 s sur Titan, gaz en bas, drone à plat, batterie pleine.
    /// `lift` : part de la poussée de la fiche.
    fn idling(settings: &str, lift: f64) -> f64 {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let mut p = DroneParams::from_toml(text).unwrap();
        for r in &mut p.rotors {
            r.prop.kf *= lift;
        }
        let input = Inputs {
            motor_cmd: [Throttle::read(settings).unwrap().command(0.0); 4],
            wind: [DVec3::ZERO; 5],
            env: titan(),
        };
        let mut s = State::new(&p, DVec3::ZERO, DQuat::IDENTITY);
        for _ in 0..(10.0 / SUBSTEP_S).round() as u32 {
            step(&mut s, &p, &input, &World::flat(-1e6), SUBSTEP_S);
        }
        s.velocity.z
    }

    const TITAN_SETTINGS: &str =
        include_str!("../../drone-headless/essais/titan-5inch/betaflight.txt");

    #[test]
    fn factory_idle_climbs_on_titan() {
        let factory = idling("", 1.0);
        assert!(factory > 0.1, "{factory}");
        let preset = idling(TITAN_SETTINGS, 1.0);
        assert!((-4.0..=-2.0).contains(&preset), "{preset}");
    }

    /// Supposé : poussée fausse de 15 % à cette densité, jamais essayée.
    #[test]
    fn thrust_error_keeps_the_descent() {
        for lift in [0.85, 1.15] {
            let speed = idling(TITAN_SETTINGS, lift);
            println!("poussée x {lift} : {speed:.2} m/s");
            assert!((-4.0..=-2.0).contains(&speed), "{speed}");
        }
    }

    /// Préréglage de Titan : commande de 5,0 % calculée pour ce drone.
    #[test]
    fn idle_and_limit_are_read() {
        let text =
            include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
        let p = DroneParams::from_toml(text).unwrap();
        let env = titan();
        let settings = include_str!("../../drone-headless/essais/titan-5inch/betaflight.txt");
        let range = Throttle::read(settings).unwrap();
        let h = hover(&p, &env, range).unwrap();
        assert!((h.command - 0.050).abs() < 0.002, "{h:?}");
        assert!((h.throttle - 0.128).abs() < 0.01, "{h:?}");
        assert!((range.command(h.throttle) - h.command).abs() < 1e-12);
        assert!((range.command(1.0) - (0.03 + 0.97 * 0.25)).abs() < 1e-12);
        // Au ralenti d'usine, le stationnaire est sous le bas du manche.
        let factory = Throttle::read("").unwrap();
        assert_eq!(factory, Throttle::default());
        assert!(factory.command(0.0) > h.command);
        let clip = "set throttle_limit_type = CLIP\nset throttle_limit_percent = 40";
        let clip = Throttle::read(clip).unwrap();
        assert!((clip.command(1.0) - (0.055 + 0.945 * 0.4)).abs() < 1e-12);
        assert!(clip.stick(0.9) > 1.0);
        assert!(Throttle::read("set motor_idle = beaucoup").is_err());
    }

    #[test]
    fn each_drone_has_its_own_hover() {
        let big = of(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"
        ))
        .unwrap();
        let small = of(include_str!(
            "../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml"
        ))
        .unwrap();
        // Valeur du document pour le 5 pouces ; poids et poussée de la fiche pour le petit.
        assert!((big.omega / 1063.0 - 1.0).abs() < 0.005, "{big:?}");
        let expected = f64::sqrt(0.0257 * 9.80665 / (4.0 * 5.5e-9));
        assert!((small.omega / expected - 1.0).abs() < 0.005, "{small:?}");
        assert!((0.2..0.3).contains(&big.throttle), "{big:?}");
        assert!((0.25..0.45).contains(&small.throttle), "{small:?}");
    }
}
