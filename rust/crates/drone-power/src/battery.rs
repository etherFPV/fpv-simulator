use crate::rotor::esc_current;
use drone_params::DroneParams;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatteryState {
    /// Charge restante, de 0 à 1.
    pub soc: f64,
    /// Chute lente de tension.
    pub vp: f64,
    /// Dernière tension aux bornes : celle de l'OSD, et le départ du calcul suivant.
    pub vb: f64,
    /// Temps passé sous la tension minimale.
    pub low_time_s: f64,
    /// Batterie vide : définitif, les moteurs restent arrêtés.
    pub empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BatteryAlert {
    None,
    /// « Batterie faible ».
    Low,
    /// « Posez-vous ».
    Land,
    /// Moteurs arrêtés.
    Empty,
}

/// Tension et courants d'un sous-pas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    pub vb: f64,
    /// Courant total de la batterie, négatif en recharge.
    pub current: f64,
    pub motor_current: [f64; 4],
    /// La batterie ne peut pas fournir la puissance demandée.
    pub collapsed: bool,
}

impl BatteryState {
    pub fn new(p: &DroneParams, soc: f64) -> Self {
        Self {
            soc,
            vp: 0.0,
            vb: source_voltage(p, soc),
            low_time_s: 0.0,
            empty: false,
        }
    }

    pub fn advance(&mut self, p: &DroneParams, bus: &Bus, r_factor: f64, dt: f64) {
        let b = &p.battery;
        self.vb = bus.vb;
        self.soc = (self.soc - bus.current * dt / b.capacity_c).clamp(0.0, 1.0);
        self.vp += (b.r1_ohm * r_factor * bus.current - self.vp) * -(-dt / b.tau1_s).exp_m1();
        if self.cell_voltage(p) < 3.0 {
            self.low_time_s += dt;
        } else {
            self.low_time_s = 0.0;
        }
        self.empty |= self.soc <= 0.0 || self.low_time_s >= 1.0;
    }

    /// Tension d'un élément sans la chute immédiate : une accélération ne la fait pas plonger.
    pub fn cell_voltage(&self, p: &DroneParams) -> f64 {
        p.ocv.at(self.soc) - self.vp / f64::from(p.battery.cells)
    }

    pub fn alert(&self, p: &DroneParams) -> BatteryAlert {
        let v = self.cell_voltage(p);
        match () {
            () if self.empty => BatteryAlert::Empty,
            () if v < 3.3 => BatteryAlert::Land,
            () if v < 3.5 => BatteryAlert::Low,
            () => BatteryAlert::None,
        }
    }
}

fn source_voltage(p: &DroneParams, soc: f64) -> f64 {
    f64::from(p.battery.cells) * p.ocv.at(soc)
}

/// Tension et courants qui s'accordent : `Vb = E − Vp − R0·I(Vb)`, plus haute solution.
///
/// Sécante bornée partant de la tension précédente. Un point fixe pourrait diverger.
pub fn solve_bus(
    p: &DroneParams,
    b: &BatteryState,
    cmd: &[f64; 4],
    omega: &[f64; 4],
    r_factor: f64,
) -> Bus {
    let source = (source_voltage(p, b.soc) - b.vp).max(0.1);
    let r0 = p.battery.r0_ohm * r_factor;
    let at = |vb: f64| {
        let mut motor_current = [0.0; 4];
        let mut power = p.battery.electronics_w;
        for (i, r) in p.rotors.iter().enumerate() {
            let c = esc_current(&r.motor, cmd[i], vb, omega[i]);
            motor_current[i] = c;
            power += (omega[i] / r.motor.kv_rad_s_v + r.motor.r_eff_ohm * c) * c;
        }
        let bus = Bus {
            vb,
            current: power / vb,
            motor_current,
            collapsed: false,
        };
        (source - r0 * bus.current - vb, bus)
    };

    // Borne haute, où l'écart est négatif : la source, ou plus haut si le freinage recharge.
    let mut hi = source;
    let mut f_hi = at(hi).0;
    while f_hi > 0.0 {
        hi *= 1.1;
        f_hi = at(hi).0;
    }
    // Borne basse : près de la tension précédente, sinon en descendant depuis le haut.
    let mut lo = b.vb - 0.05;
    let mut f_lo = if lo > 0.0 && lo < hi { at(lo).0 } else { -1.0 };
    let mut k = 0.98;
    while f_lo < 0.0 {
        lo = hi * k;
        f_lo = at(lo).0;
        if f_lo < 0.0 {
            if k < 0.05 {
                return collapsed(p, source);
            }
            k -= 0.02;
        }
    }
    let mut last = 0i8;
    for _ in 0..80 {
        // Illinois : la borne qui ne bouge pas pèse deux fois moins.
        let v = (lo * f_hi - hi * f_lo) / (f_hi - f_lo);
        let (f, bus) = at(v);
        if f.abs() < 1e-10 || hi - lo < 1e-11 {
            return bus;
        }
        if f > 0.0 {
            (lo, f_lo) = (v, f);
            if last == 1 {
                f_hi *= 0.5;
            }
            last = 1;
        } else {
            (hi, f_hi) = (v, f);
            if last == -1 {
                f_lo *= 0.5;
            }
            last = -1;
        }
    }
    at(0.5 * (lo + hi)).1
}

fn collapsed(p: &DroneParams, source: f64) -> Bus {
    // Au mieux, une batterie donne sa puissance maximale à la moitié de sa tension.
    let vb = 0.5 * source;
    Bus {
        vb,
        current: p.battery.electronics_w / vb,
        motor_current: [0.0; 4],
        collapsed: true,
    }
}
