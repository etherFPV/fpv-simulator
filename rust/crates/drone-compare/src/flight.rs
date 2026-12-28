//! Un vol réel, remis sur une seule horloge et dans le repère du contrôleur de vol.
use crate::signal::{lowpass, resample, slope};
use glam::{DMat3, DQuat, DVec3, dvec3};
use std::collections::HashMap;
use std::path::Path;

/// Pas de tous les signaux.
pub const DT: f64 = 1e-3;
/// Coupure commune à la mesure et au modèle.
pub const CUT_HZ: f64 = 20.0;
/// Montages différents : circuits simples ou grand circuit, autonome ou piloté.
pub const RIGS: usize = 4;
pub const G: f64 = 9.80665;

/// Mesures brutes, temps en secondes depuis le début du vol.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    /// Capture de mouvement : position et attitude.
    pub pose: (Vec<f64>, Vec<(DVec3, DQuat)>),
    /// Horloge du contrôleur de vol, à recaler.
    pub gyro: (Vec<f64>, Vec<DVec3>),
    /// Commandes de 0 à 1, dans l'ordre Betaflight.
    pub command: (Vec<f64>, Vec<[f64; 4]>),
    pub voltage: (Vec<f64>, Vec<f64>),
    /// Début du vol sur l'horloge des fichiers, en secondes.
    pub zero_s: f64,
}

/// Six grandeurs : force spécifique puis accélération angulaire, dans le corps.
pub type Six = [Vec<f64>; 6];

#[derive(Clone, Debug)]
pub struct Flight {
    pub name: String,
    pub rig: usize,
    /// Hélices tournant à l'envers de l'ordre habituel de Betaflight.
    pub reversed: bool,
    pub position: Vec<DVec3>,
    pub velocity: Vec<DVec3>,
    pub attitude: Vec<DQuat>,
    pub rate: Vec<DVec3>,
    pub voltage: Vec<f64>,
    /// Mesure à reproduire, filtrée à [`CUT_HZ`], au point suivi par la capture.
    pub target: Six,
    /// Instants comparés : en l'air, moteurs en marche, loin des bouts.
    pub used: Vec<bool>,
    /// Retard du contrôleur de vol sur la capture, en secondes.
    pub clock_offset: f64,
    /// Rotation du repère de la capture vers celui du gyro, en radians.
    pub tilt: DVec3,
    /// Part de la rotation que le recalage n'explique pas.
    pub rate_error: f64,
    command: (Vec<f64>, Vec<[f64; 4]>),
    start: f64,
}

/// Colonnes numériques d'un CSV, par nom.
fn columns(path: &Path, wanted: &[&str]) -> Result<Vec<Vec<f64>>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let mut lines = text.lines();
    let header: HashMap<&str, usize> = lines
        .next()
        .unwrap_or_default()
        .split(',')
        .enumerate()
        .map(|(i, name)| (name.trim(), i))
        .collect();
    let index: Vec<usize> = wanted
        .iter()
        .map(|w| {
            header
                .get(w)
                .copied()
                .ok_or(format!("{} : colonne {w} absente", path.display()))
        })
        .collect::<Result<_, _>>()?;
    let mut out = vec![Vec::new(); wanted.len()];
    for (n, line) in lines.enumerate() {
        let cells: Vec<&str> = line.split(',').collect();
        for (column, i) in out.iter_mut().zip(&index) {
            let value = cells.get(*i).and_then(|c| c.trim().parse::<f64>().ok());
            match value.filter(|v| v.is_finite()) {
                Some(v) => column.push(v),
                None => return Err(format!("{} : ligne {} illisible", path.display(), n + 2)),
            }
        }
    }
    if out[0].len() < 100 || !out[0].windows(2).all(|w| w[0] < w[1]) {
        return Err(format!("{} : temps absents ou en désordre", path.display()));
    }
    Ok(out)
}

const MOTORS: [&str; 5] = [
    "timestamp",
    "thrust[0]",
    "thrust[1]",
    "thrust[2]",
    "thrust[3]",
];

/// Voies reçues ou envoyées, de 1000 à 2000 : roulis, tangage, gaz, lacet. Temps des fichiers, s.
pub fn read_sticks(folder: &Path, name: &str) -> Result<(Vec<f64>, Vec<[f64; 4]>), String> {
    let wanted = ["timestamp", "roll", "pitch", "thrust", "yaw"];
    read_four(&folder.join(format!("channels_flight-{name}.csv")), &wanted)
}

/// Commandes notées, dans l'ordre Betaflight. Temps des fichiers, s.
pub fn read_commands(folder: &Path, name: &str) -> Result<(Vec<f64>, Vec<[f64; 4]>), String> {
    read_four(
        &folder.join(format!("motors_thrust_flight-{name}.csv")),
        &MOTORS,
    )
}

fn read_four(path: &Path, wanted: &[&str; 5]) -> Result<(Vec<f64>, Vec<[f64; 4]>), String> {
    let c = columns(path, wanted)?;
    let rows = (0..c[0].len()).map(|k| std::array::from_fn(|i| c[1 + i][k]));
    Ok((c[0].iter().map(|t| t * 1e-6).collect(), rows.collect()))
}

impl Raw {
    /// Gyro seul, temps des fichiers en secondes : un vol fabriqué n'a pas de capture.
    pub fn read_gyro(folder: &Path, name: &str) -> Result<(Vec<f64>, Vec<DVec3>), String> {
        let wanted = ["timestamp", "gyro_x", "gyro_y", "gyro_z"];
        let c = columns(&folder.join(format!("imu_flight-{name}.csv")), &wanted)?;
        let rows = (0..c[0].len()).map(|k| dvec3(c[1][k], c[2][k], c[3][k]));
        Ok((c[0].iter().map(|t| t * 1e-6).collect(), rows.collect()))
    }

    /// Lit les quatre CSV d'un vol du jeu TII Racing, par exemple `03a-ellipse`.
    pub fn read_tii(folder: &Path, name: &str) -> Result<Self, String> {
        let open = |kind: &str, wanted: &[&str]| {
            columns(&folder.join(format!("{kind}_flight-{name}.csv")), wanted)
        };
        let mut wanted = vec!["timestamp", "drone_x", "drone_y", "drone_z"];
        let rot: Vec<String> = (0..9).map(|i| format!("drone_rot[{i}]")).collect();
        wanted.extend(rot.iter().map(String::as_str));
        let pose = open("mocap", &wanted)?;
        let gyro = open("imu", &["timestamp", "gyro_x", "gyro_y", "gyro_z"])?;
        let command = open("motors_thrust", &MOTORS)?;
        let voltage = open("battery", &["timestamp", "vbat"])?;
        let zero = pose[0][0];
        // Microsecondes.
        let time = |t: &[f64]| t.iter().map(|t| (t - zero) * 1e-6).collect::<Vec<_>>();
        let poses = (0..pose[0].len()).map(|k| {
            // Matrice rangée par colonnes.
            let m = DMat3::from_cols_array(&std::array::from_fn(|i| pose[4 + i][k]));
            let at = dvec3(pose[1][k], pose[2][k], pose[3][k]);
            (at, DQuat::from_mat3(&m).normalize())
        });
        let rates = (0..gyro[0].len()).map(|k| dvec3(gyro[1][k], gyro[2][k], gyro[3][k]));
        let commands = (0..command[0].len()).map(|k| std::array::from_fn(|i| command[1 + i][k]));
        Ok(Self {
            pose: (time(&pose[0]), poses.collect()),
            gyro: (time(&gyro[0]), rates.collect()),
            command: (time(&command[0]), commands.collect()),
            voltage: (time(&voltage[0]), voltage[1].clone()),
            zero_s: zero * 1e-6,
        })
    }
}

fn axis(v: &[DVec3], i: usize) -> Vec<f64> {
    v.iter().map(|v| v[i]).collect()
}

fn join(x: [Vec<f64>; 3]) -> Vec<DVec3> {
    (0..x[0].len())
        .map(|k| dvec3(x[0][k], x[1][k], x[2][k]))
        .collect()
}

/// Applique `f` à chaque composante.
fn each(v: &[DVec3], f: impl Fn(Vec<f64>) -> Vec<f64>) -> Vec<DVec3> {
    join([0, 1, 2].map(|i| f(axis(v, i))))
}

fn smooth(v: &[DVec3], cut_hz: f64) -> Vec<DVec3> {
    each(v, |mut x| {
        lowpass(&mut x, DT, cut_hz);
        x
    })
}

impl Flight {
    pub fn new(name: &str, raw: &Raw) -> Self {
        let (pose_t, poses) = &raw.pose;
        let start = pose_t[0];
        let n = ((pose_t[pose_t.len() - 1] - start) / DT) as usize;
        let place: Vec<DVec3> = poses.iter().map(|p| p.0).collect();
        let position = join([0, 1, 2].map(|i| resample(pose_t, &axis(&place, i), start, DT, n)));
        let mut turned: Vec<DQuat> = poses.iter().map(|p| p.1).collect();
        for k in 1..turned.len() {
            if turned[k].dot(turned[k - 1]) < 0.0 {
                turned[k] = -turned[k];
            }
        }
        let parts: [Vec<f64>; 4] = std::array::from_fn(|i| {
            let x: Vec<f64> = turned.iter().map(|q| q.to_array()[i]).collect();
            resample(pose_t, &x, start, DT, n)
        });
        let seen: Vec<DQuat> = (0..n)
            .map(|k| DQuat::from_array(std::array::from_fn(|i| parts[i][k])).normalize())
            .collect();

        // Rotation vue par la capture, à comparer au gyro.
        let seen_rate: Vec<DVec3> = (0..n)
            .map(|k| {
                let (a, b) = (k.saturating_sub(2), (k + 2).min(n - 1));
                (seen[a].inverse() * seen[b]).to_scaled_axis() / ((b - a) as f64 * DT)
            })
            .collect();
        let seen_rate = smooth(&seen_rate, CUT_HZ);
        let gyro = |offset: f64| {
            let (t, w) = &raw.gyro;
            join([0, 1, 2].map(|i| resample(t, &axis(w, i), start + offset, DT, n)))
        };
        // La bascule fausse un peu l'horloge et inversement : trois tours suffisent.
        let raw_rate = smooth(&gyro(0.0), CUT_HZ);
        let (mut clock_offset, mut turn) = (0.0, DQuat::IDENTITY);
        for _ in 0..3 {
            let turned: Vec<DVec3> = seen_rate.iter().map(|w| turn * *w).collect();
            clock_offset = align(&turned, &raw_rate);
            let slow = smooth(&gyro(clock_offset), CUT_HZ);
            turn = DQuat::from_scaled_axis(turn_between(&seen_rate, &slow));
        }
        let rate = gyro(clock_offset);
        let slow = smooth(&rate, CUT_HZ);
        let tilt = turn.to_scaled_axis();
        let gap: f64 = seen_rate
            .iter()
            .zip(&slow)
            .map(|(a, b)| (turn * *a - *b).length_squared())
            .sum();
        let all: f64 = slow.iter().map(|w| w.length_squared()).sum();

        let attitude: Vec<DQuat> = seen.iter().map(|q| *q * turn.inverse()).collect();
        let velocity = smooth(&each(&position, |x| slope(&x, DT)), 40.0);
        let accel = smooth(&each(&velocity, |x| slope(&x, DT)), 60.0);
        let force: Vec<DVec3> = (0..n)
            .map(|k| attitude[k].inverse() * (accel[k] + DVec3::Z * G))
            .collect();
        let rate = smooth(&rate, 60.0);
        let spin_up = each(&rate, |x| slope(&x, DT));
        let (force, spin_up) = (smooth(&force, CUT_HZ), smooth(&spin_up, CUT_HZ));
        let target = std::array::from_fn(|i| {
            if i < 3 {
                axis(&force, i)
            } else {
                axis(&spin_up, i - 3)
            }
        });

        let mut voltage = resample(&raw.voltage.0, &raw.voltage.1, start + clock_offset, DT, n);
        lowpass(&mut voltage, DT, 5.0);
        let mut flight = Self {
            name: name.into(),
            rig: rig(name),
            reversed: false,
            position,
            velocity,
            attitude,
            rate,
            voltage,
            target,
            used: Vec::new(),
            clock_offset,
            tilt,
            rate_error: (gap / all).sqrt(),
            command: raw.command.clone(),
            start: start + clock_offset,
        };
        let command = flight.commands(0.0);
        let margin = (0.5 / DT) as usize;
        flight.used = (0..n)
            .map(|k| {
                k > margin
                    && k + margin < n
                    && flight.position[k].z > 0.3
                    && command[k].iter().sum::<f64>() > 0.28
            })
            .collect();
        // Accélérer les hélices horaires tourne le drone à gauche, sauf hélices inversées.
        let turning = |k: usize| {
            let u = command[k];
            (u[0] + u[3] - u[1] - u[2]) * flight.target[5][k]
        };
        flight.reversed = (0..n).filter(|k| flight.used[*k]).map(turning).sum::<f64>() < 0.0;
        flight
    }

    /// Instant 0 des signaux sur l'horloge du contrôleur de vol, compté depuis [`Raw::zero_s`].
    pub fn start_s(&self) -> f64 {
        self.start
    }

    /// Remplace gyro et commandes par ceux d'un vol fabriqué (temps des fichiers), sans refaire
    /// le recalage : sa rotation n'est pas celle de la capture, qui le fausserait.
    pub fn relog(
        &mut self,
        gyro: &(Vec<f64>, Vec<DVec3>),
        command: (Vec<f64>, Vec<[f64; 4]>),
        zero_s: f64,
    ) {
        let (n, start) = (self.position.len(), self.start + zero_s);
        let rate = join([0, 1, 2].map(|i| resample(&gyro.0, &axis(&gyro.1, i), start, DT, n)));
        self.rate = smooth(&rate, 60.0);
        let t = command.0.iter().map(|t| t - zero_s).collect();
        self.command = (t, command.1);
    }

    /// Commandes remises à l'heure de la capture ; `delay` : retard supplémentaire des moteurs.
    pub fn commands(&self, delay: f64) -> Vec<[f64; 4]> {
        let (t, u) = &self.command;
        let one: [Vec<f64>; 4] = std::array::from_fn(|i| {
            let x: Vec<f64> = u.iter().map(|u| u[i]).collect();
            resample(t, &x, self.start - delay, DT, self.position.len())
        });
        (0..self.position.len())
            .map(|k| std::array::from_fn(|i| one[i][k]))
            .collect()
    }
}

/// Le 3ᵉ et le 4ᵉ de chaque série de six : règle écrite dans le plan avant la mesure.
pub fn is_control(name: &str) -> bool {
    name[..2]
        .parse::<u32>()
        .is_ok_and(|n| matches!(n % 6, 3 | 4))
}

/// Les vols 13 à 18 suivent le grand circuit ; `p` : piloté.
fn rig(name: &str) -> usize {
    let number = name
        .get(..2)
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    usize::from(number > 12) + 2 * usize::from(name.get(2..3) == Some("p"))
}

/// Décalage de `b` qui le fait le mieux ressembler à `a`, entre −0,2 et 0,2 s.
fn align(a: &[DVec3], b: &[DVec3]) -> f64 {
    const REACH: isize = 200;
    let n = a.len() as isize;
    let gap = |d: isize| -> f64 {
        (REACH..n - REACH)
            .step_by(5)
            .map(|k| (a[k as usize] - b[(k + d) as usize]).length_squared())
            .sum()
    };
    let best = (1 - REACH..REACH)
        .min_by(|x, y| gap(*x).total_cmp(&gap(*y)))
        .unwrap_or(0);
    // Sommet de la parabole passant par trois points.
    let (l, m, r) = (gap(best - 1), gap(best), gap(best + 1));
    (best as f64 + 0.5 * (l - r) / (l - 2.0 * m + r)) * DT
}

/// Rotation fixe qui amène au mieux `a` sur `b`.
fn turn_between(a: &[DVec3], b: &[DVec3]) -> DVec3 {
    let mut total = DQuat::IDENTITY;
    for _ in 0..5 {
        let (mut m, mut rhs) = (DMat3::ZERO, DVec3::ZERO);
        for (a, b) in a.iter().zip(b) {
            let a = total * *a;
            rhs += a.cross(*b - a);
            m += DMat3::from_diagonal(DVec3::splat(a.length_squared()))
                - DMat3::from_cols(a * a.x, a * a.y, a * a.z);
        }
        total = DQuat::from_scaled_axis(m.inverse() * rhs) * total;
    }
    total.to_scaled_axis()
}
