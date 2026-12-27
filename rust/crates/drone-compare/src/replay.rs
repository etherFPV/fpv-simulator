//! Notre modèle, mis dans les conditions d'un vol réel.
use crate::flight::{CUT_HZ, DT, Flight, G, RIGS, Six};
use crate::signal::lowpass;
use drone_core::{Environment, Inputs, State, World, step};
use drone_params::{DroneParams, Table};
use glam::{DQuat, DVec3};

/// Drone comparé, et ce qui dépend de la mesure plutôt que du drone.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Positions données depuis le point suivi par la capture.
    pub drone: DroneParams,
    /// Centre de gravité, vu de ce point : un par montage ([`Flight::rig`]).
    pub cg: [DVec3; RIGS],
    /// Retard entre la commande enregistrée et le moteur, par montage : les horodatages du
    /// gyro et des commandes ne viennent pas des mêmes messages.
    pub delay_s: [f64; RIGS],
    /// Masse rapportée à celle de la fiche, par montage : elle n'est publiée qu'à peu près.
    pub load: [f64; RIGS],
    /// Courbes de l'hélice selon l'avance : ct puis cq.
    pub curves: [Vec<f64>; 2],
    /// Rapport cyclique à commande nulle : le journal ne dit pas si le ralenti est compris.
    pub duty: f64,
    /// Densité de l'air de la salle, 24 °C au niveau de la mer.
    pub rho: f64,
}

type Knob = (&'static str, f64, fn(&mut Setup) -> Vec<&mut f64>);

/// Réglages accessibles par leur nom, avec leur ordre de grandeur.
const KNOBS: &[Knob] = &[
    ("mass", 0.1, |s| vec![&mut s.drone.body.mass_kg]),
    ("kf", 1e-7, |s| {
        s.drone.rotors.iter_mut().map(|r| &mut r.prop.kf).collect()
    }),
    ("kq", 1e-9, |s| {
        s.drone.rotors.iter_mut().map(|r| &mut r.prop.kq).collect()
    }),
    ("lambda", 1e-5, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.prop.lambda)
            .collect()
    }),
    ("kh", 1e-3, |s| {
        s.drone.rotors.iter_mut().map(|r| &mut r.prop.kh).collect()
    }),
    ("km", 1e-6, |s| {
        s.drone.rotors.iter_mut().map(|r| &mut r.prop.km).collect()
    }),
    ("j", 1e-6, |s| {
        s.drone.rotors.iter_mut().map(|r| &mut r.j_kg_m2).collect()
    }),
    ("kv", 10.0, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.motor.kv_rad_s_v)
            .collect()
    }),
    ("r", 0.01, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.motor.r_eff_ohm)
            .collect()
    }),
    ("i0", 0.1, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.motor.i0_a)
            .collect()
    }),
    ("imax", 5.0, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.motor.i_drive_max_a)
            .collect()
    }),
    ("ibrake", 5.0, |s| {
        s.drone
            .rotors
            .iter_mut()
            .map(|r| &mut r.motor.i_brake_max_a)
            .collect()
    }),
    ("cdx", 1e-3, |s| vec![&mut s.drone.body.cda_m2[0]]),
    ("cdy", 1e-3, |s| vec![&mut s.drone.body.cda_m2[1]]),
    ("cdz", 1e-3, |s| vec![&mut s.drone.body.cda_m2[2]]),
    ("ix", 1e-4, |s| vec![&mut s.drone.body.inertia_kg_m2[0][0]]),
    ("iy", 1e-4, |s| vec![&mut s.drone.body.inertia_kg_m2[1][1]]),
    ("iz", 1e-4, |s| vec![&mut s.drone.body.inertia_kg_m2[2][2]]),
    ("cgx0", 1e-3, |s| vec![&mut s.cg[0].x]),
    ("cgy0", 1e-3, |s| vec![&mut s.cg[0].y]),
    ("cgz0", 1e-3, |s| vec![&mut s.cg[0].z]),
    ("cgx1", 1e-3, |s| vec![&mut s.cg[1].x]),
    ("cgy1", 1e-3, |s| vec![&mut s.cg[1].y]),
    ("cgz1", 1e-3, |s| vec![&mut s.cg[1].z]),
    ("cgx2", 1e-3, |s| vec![&mut s.cg[2].x]),
    ("cgy2", 1e-3, |s| vec![&mut s.cg[2].y]),
    ("cgz2", 1e-3, |s| vec![&mut s.cg[2].z]),
    ("cgx3", 1e-3, |s| vec![&mut s.cg[3].x]),
    ("cgy3", 1e-3, |s| vec![&mut s.cg[3].y]),
    ("cgz3", 1e-3, |s| vec![&mut s.cg[3].z]),
    ("load0", 0.01, |s| vec![&mut s.load[0]]),
    ("load1", 0.01, |s| vec![&mut s.load[1]]),
    ("load2", 0.01, |s| vec![&mut s.load[2]]),
    ("load3", 0.01, |s| vec![&mut s.load[3]]),
    ("ct0", 0.1, |s| vec![&mut s.curves[0][0]]),
    ("ct1", 0.1, |s| vec![&mut s.curves[0][1]]),
    ("ct2", 0.1, |s| vec![&mut s.curves[0][2]]),
    ("ct3", 0.1, |s| vec![&mut s.curves[0][3]]),
    ("ct4", 0.1, |s| vec![&mut s.curves[0][4]]),
    ("cq0", 0.1, |s| vec![&mut s.curves[1][0]]),
    ("cq1", 0.1, |s| vec![&mut s.curves[1][1]]),
    ("cq2", 0.1, |s| vec![&mut s.curves[1][2]]),
    ("cq3", 0.1, |s| vec![&mut s.curves[1][3]]),
    ("cq4", 0.1, |s| vec![&mut s.curves[1][4]]),
    ("duty", 0.01, |s| vec![&mut s.duty]),
    ("delay0", 1e-3, |s| vec![&mut s.delay_s[0]]),
    ("delay1", 1e-3, |s| vec![&mut s.delay_s[1]]),
    ("delay2", 1e-3, |s| vec![&mut s.delay_s[2]]),
    ("delay3", 1e-3, |s| vec![&mut s.delay_s[3]]),
];

impl Setup {
    pub fn new(drone: DroneParams) -> Self {
        let prop = &drone.rotors[0].prop;
        let curves = [prop.ct.y().to_vec(), prop.cq.y().to_vec()];
        Self {
            drone,
            duty: 0.0,
            load: [1.0; RIGS],
            curves,
            cg: [DVec3::ZERO; RIGS],
            delay_s: [0.0; RIGS],
            rho: 1.19,
        }
    }

    fn knob(name: &str) -> Result<&'static Knob, String> {
        KNOBS.iter().find(|k| k.0 == name).ok_or_else(|| {
            let all: Vec<_> = KNOBS.iter().map(|k| k.0).collect();
            format!("réglage « {name} » inconnu, choix : {}", all.join(", "))
        })
    }

    pub fn get(&self, name: &str) -> Result<f64, String> {
        Ok(*(Self::knob(name)?.2)(&mut self.clone())[0])
    }

    pub fn set(&mut self, name: &str, value: f64) -> Result<(), String> {
        (Self::knob(name)?.2)(self)
            .into_iter()
            .for_each(|v| *v = value);
        Ok(())
    }

    pub fn scale(name: &str) -> Result<f64, String> {
        Ok(Self::knob(name)?.1)
    }

    /// Le drone vu de son centre de gravité, avec une batterie qui donne la tension imposée.
    fn prepared(&self, f: &Flight) -> DroneParams {
        let mut p = self.drone.clone();
        let cg = self.cg[f.rig];
        let shift = |v: &mut [f64; 3]| *v = (DVec3::from_array(*v) - cg).to_array();
        p.rotors.iter_mut().for_each(|r| shift(&mut r.pos_m));
        shift(&mut p.body.cop_m);
        p.body.mass_kg *= self.load[f.rig];
        for r in &mut p.rotors {
            let x = r.prop.ct.x().to_vec();
            r.prop.ct = Table::new(&x, &self.curves[0]).expect("courbe finie");
            r.prop.cq = Table::new(&x, &self.curves[1]).expect("courbe finie");
        }
        if f.reversed {
            p.rotors.iter_mut().for_each(|r| r.spin = -r.spin);
        }
        (p.battery.r0_ohm, p.battery.r1_ohm) = (1e-9, 0.0);
        p
    }

    fn duties(&self, command: [f64; 4]) -> [f64; 4] {
        command.map(|u| u + self.duty * (1.0 - u))
    }

    fn inputs(&self) -> Inputs {
        let env = Environment {
            rho: self.rho,
            gravity: G,
            ..Environment::default()
        };
        Inputs {
            motor_cmd: [0.0; 4],
            wind: [DVec3::ZERO; 5],
            env,
        }
    }
}

/// Efforts du modèle et régimes moteur.
pub struct Replay {
    pub six: Six,
    pub omega: Vec<[f64; 4]>,
}

/// Place l'état mesuré à l'instant `k`, sauf les régimes moteur.
fn place(s: &mut State, p: &DroneParams, f: &Flight, cg: DVec3, k: usize) {
    s.position = f.position[k] + f.attitude[k] * cg;
    s.velocity = f.velocity[k] + f.attitude[k] * f.rate[k].cross(cg);
    s.attitude = f.attitude[k];
    s.set_omega_body(p, f.rate[k]);
}

fn impose_voltage(s: &mut State, p: &DroneParams, volts: f64) {
    s.battery.soc = 1.0;
    s.battery.vp = f64::from(p.battery.cells) * p.ocv.at(1.0) - volts;
    s.battery.empty = false;
    s.battery.low_time_s = 0.0;
}

/// Rejoue tout le vol en imposant position, vitesse, attitude, rotation, commandes et tension :
/// seuls les régimes moteur évoluent librement. Rend les efforts au point suivi, filtrés.
pub fn replay(f: &Flight, setup: &Setup) -> Replay {
    let p = setup.prepared(f);
    let (commands, cg) = (f.commands(setup.delay_s[f.rig]), setup.cg[f.rig]);
    let mut input = setup.inputs();
    let mut s = State::new(&p, f.position[0], f.attitude[0]);
    let n = f.position.len();
    let mut six: Six = std::array::from_fn(|_| Vec::with_capacity(n));
    let mut omega = Vec::with_capacity(n);
    let spin_up: [&[f64]; 3] = [&f.target[3], &f.target[4], &f.target[5]];
    for k in 0..n {
        place(&mut s, &p, f, cg, k);
        impose_voltage(&mut s, &p, f.voltage[k]);
        input.motor_cmd = setup.duties(commands[k]);
        step(&mut s, &p, &input, &World::empty(), DT);
        // Du centre de gravité au point suivi.
        let (w, a) = (f.rate[k], DVec3::from_array(spin_up.map(|x| x[k])));
        let force = s.specific_force - a.cross(cg) - w.cross(w.cross(cg));
        for i in 0..3 {
            six[i].push(force[i]);
            six[i + 3].push(s.angular_accel[i]);
        }
        omega.push(s.omega);
    }
    six.iter_mut().for_each(|x| lowpass(x, DT, CUT_HZ));
    Replay { six, omega }
}

/// Écarts en fin de fenêtre : modèle, puis prédiction triviale.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drift {
    /// Vitesse après 1 s, attitude imposée, m/s. Triviale : vitesse constante.
    pub velocity: [f64; 2],
    /// Attitude après 0,2 s de vol libre, degrés. Triviale : rotation constante.
    pub attitude: [f64; 2],
}

/// Médianes sur les fenêtres du vol.
pub fn drift(f: &Flight, setup: &Setup, r: &Replay) -> Drift {
    let p = setup.prepared(f);
    let (commands, cg) = (f.commands(setup.delay_s[f.rig]), setup.cg[f.rig]);
    let mut input = setup.inputs();
    let (long, short) = ((1.0 / DT) as usize, (0.2 / DT) as usize);
    let (mut velocity, mut attitude) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
    let mut k = 0;
    while k + long < f.position.len() {
        if !f.used[k..k + long].iter().all(|u| *u) {
            k += 100;
            continue;
        }
        let gap: DVec3 = (k..k + long)
            .map(|i| {
                let x = |j: usize| r.six[j][i] - f.target[j][i];
                f.attitude[i] * DVec3::new(x(0), x(1), x(2)) * DT
            })
            .sum();
        velocity[0].push(gap.length());
        velocity[1].push((f.velocity[k + long] - f.velocity[k]).length());

        let mut s = State::new(&p, f.position[k], f.attitude[k]);
        s.omega = r.omega[k];
        place(&mut s, &p, f, cg, k);
        for i in k..k + short {
            impose_voltage(&mut s, &p, f.voltage[i]);
            input.motor_cmd = setup.duties(commands[i]);
            step(&mut s, &p, &input, &World::empty(), DT);
        }
        let end = f.attitude[k + short];
        let kept = f.attitude[k] * DQuat::from_scaled_axis(f.rate[k] * 0.2);
        attitude[0].push(s.attitude.angle_between(end).to_degrees());
        attitude[1].push(kept.angle_between(end).to_degrees());
        k += long / 2;
    }
    let median = |mut x: Vec<f64>| {
        x.sort_by(f64::total_cmp);
        x.get(x.len() / 2).copied().unwrap_or(f64::NAN)
    };
    Drift {
        velocity: velocity.map(median),
        attitude: attitude.map(median),
    }
}
