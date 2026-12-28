//! `drone-loop <étape> <dossier des CSV> <vol> <sortie.csv> [options]` : Betaflight 4.3.1 et un vol réel.
use drone_compare::flight::{DT, Flight, Raw, is_control, read_commands, read_sticks};
use drone_compare::replay::{Setup, fly};
use drone_compare::signal::{resample, resample_smooth};
use drone_compare::sitl::{Sitl, Sticks};
use drone_params::DroneParams;
use glam::DVec3;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const USAGE: &str = "Usage : drone-loop <étape> <dossier des CSV> <vol> <sortie> [options]
  ouverte     Betaflight reçoit gyro et voies du vol ; sortie : ses commandes
  fabriquer   voies du vol, rotation du modèle ; sortie : dossier d'un vol au format TII
  suivre      Betaflight tient la rotation mesurée ; sortie : commandes réelles et du modèle
  --elf fichier       Betaflight SITL 4.3.1
  --reglages dossier  contient eeprom.bin
  --rappel oui        ramène la moyenne lente des commandes vers celle du vol (ouverte)
  --inverse oui       hélices inversées, pour le rappel en lacet
  --journal dossier   gyro et commandes d'un vol fabriqué, recalage du vrai vol gardé (suivre)
  --fiche fichier     drone, pour fabriquer et suivre
  --set nom=valeur    change un réglage du modèle (répétable)";

/// Rotation à fond de manche avec `rc_rate = 220` et `srate = 0`, réglages de l'étape « suivre ».
const FULL_STICK_DEG_S: f64 = 200.0 * (2.2 + 14.54 * 0.2);

/// Écart minimal entre deux envois de voies, en s. Aucune radio n'envoie plus vite que 1 ms.
const STICKS_GAP_S: f64 = 3e-3;

type Launch<'a> = dyn Fn() -> Result<Sitl, String> + 'a;

/// Voies nouvelles à chaque instant, dans l'ordre où elles arrivent.
struct Feed {
    times: Vec<f64>,
    rows: Vec<Sticks>,
    next: usize,
    sent_s: f64,
}

impl Feed {
    fn at(&mut self, t: f64) -> Option<Sticks> {
        // Au pas le plus proche : les dates sont arrondies à la microseconde.
        let t = t + DT / 2.0;
        if t < self.sent_s + STICKS_GAP_S {
            return None;
        }
        let from = self.next;
        while self.times.get(self.next).is_some_and(|x| *x <= t) {
            self.next += 1;
        }
        (self.next > from).then(|| {
            self.sent_s = t;
            self.rows[self.next - 1]
        })
    }
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("{} : {e}", path.display()))
}

/// Sans retour, l'intégrale de Betaflight dérive au moindre écart lent, puis les moteurs butent.
/// Un biais lent du gyro ramène donc ses commandes vers celles du vol, comme le ferait la vraie
/// boucle. Deux passe-bas à [`RECALL_HZ`] le tiennent loin sous la bande jugée, qui part de 3 Hz.
struct Recall {
    /// Sens du lacet : −1 si les hélices sont inversées.
    turn: f64,
    slow: [DVec3; 2],
}

const RECALL_HZ: f64 = 0.5;
/// Biais du gyro pour un écart de commande, en rad/s : essayé sur des vols fabriqués seulement.
const RECALL: f64 = 3.0;

impl Recall {
    fn bias(&mut self, sent: &[f64; 4], real: &[f64; 4]) -> DVec3 {
        let e: [f64; 4] = std::array::from_fn(|i| (sent[i] - real[i]) / 4.0);
        let gap = DVec3::new(
            e[2] + e[3] - e[0] - e[1],
            e[0] + e[2] - e[1] - e[3],
            self.turn * (e[0] + e[3] - e[1] - e[2]),
        );
        let part = std::f64::consts::TAU * RECALL_HZ * DT;
        self.slow[0] += (gap - self.slow[0]) * part;
        self.slow[1] += (self.slow[0] - self.slow[1]) * part;
        self.slow[1] * RECALL
    }
}

fn open(folder: &Path, name: &str, recall: Option<f64>, launch: &Launch) -> Result<String, String> {
    let (t, w) = Raw::read_gyro(folder, name)?;
    let (times, rows) = read_sticks(folder, name)?;
    let mut feed = Feed {
        times,
        rows,
        next: 0,
        sent_s: f64::NEG_INFINITY,
    };
    let n = ((t[t.len() - 1] - t[0]) / DT) as usize;
    let rate: [Vec<f64>; 3] = std::array::from_fn(|i| {
        let x: Vec<f64> = w.iter().map(|w| w[i]).collect();
        resample_smooth(&t, &x, t[0], DT, n)
    });
    let (tm, u) = read_commands(folder, name)?;
    let real: [Vec<f64>; 4] = std::array::from_fn(|i| {
        let x: Vec<f64> = u.iter().map(|u| u[i]).collect();
        resample(&tm, &x, t[0], DT, n)
    });
    let mut recall = recall.map(|turn| Recall {
        turn,
        slow: [DVec3::ZERO; 2],
    });
    let mut bias = DVec3::ZERO;
    let mut out = String::from("timestamp,u0,u1,u2,u3\n");
    let mut sitl = launch()?;
    for k in 0..n {
        let now = t[0] + k as f64 * DT;
        let w = DVec3::new(rate[0][k], rate[1][k], rate[2][k]);
        let u = sitl.step(w + bias, feed.at(now))?;
        if let Some(r) = &mut recall {
            bias = r.bias(&u, &std::array::from_fn(|i| real[i][k]));
        }
        let _ = writeln!(
            out,
            "{:.0},{:.3},{:.3},{:.3},{:.3}",
            now * 1e6,
            u[0],
            u[1],
            u[2],
            u[3]
        );
    }
    Ok(out)
}

/// Écrit gyro, commandes et voies d'un vol dont on connaît donc le contrôleur.
fn fabricate(
    folder: &Path,
    f: &Flight,
    zero_s: f64,
    setup: &Setup,
    launch: &Launch,
    to: &Path,
) -> Result<(), String> {
    let (times, rows) = read_sticks(folder, &f.name)?;
    let start = zero_s + f.start_s();
    let mut feed = Feed {
        times,
        rows,
        next: 0,
        sent_s: f64::NEG_INFINITY,
    };
    let mut sticks = String::from("timestamp,roll,pitch,thrust,yaw\n");
    let mut sitl = launch()?;
    let flown = fly(f, setup, |k, w| {
        let now = start + k as f64 * DT;
        let new = feed.at(now);
        if let Some(s) = new {
            let _ = writeln!(
                sticks,
                "{:.0},{},{},{},{}",
                now * 1e6,
                s[0],
                s[1],
                s[2],
                s[3]
            );
        }
        sitl.step(w, new)
    })?;
    let mut gyro = String::from("timestamp,gyro_x,gyro_y,gyro_z\n");
    let mut motors = String::from("timestamp,thrust[0],thrust[1],thrust[2],thrust[3]\n");
    for (k, (w, u)) in flown.rate.iter().zip(&flown.command).enumerate() {
        let stamp = (start + k as f64 * DT) * 1e6;
        // Mêmes cadences que les vrais journaux.
        if k % 2 == 0 {
            let _ = writeln!(gyro, "{stamp:.0},{:.6},{:.6},{:.6}", w.x, w.y, w.z);
        }
        if k % 10 == 0 {
            let _ = writeln!(motors, "{stamp:.0},{},{},{},{}", u[0], u[1], u[2], u[3]);
        }
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let file = |kind: &str| to.join(format!("{kind}_flight-{}.csv", f.name));
    save(&file("channels"), &sticks)?;
    save(&file("imu"), &gyro)?;
    save(&file("motors_thrust"), &motors)
}

/// Avance de l'ordre, en pas : Betaflight suit l'ordre avec 10 ms de retard, mesuré sur vols fabriqués.
const LEAD: usize = 10;

/// Betaflight reçoit la rotation mesurée comme ordre. La moyenne des quatre commandes est celle
/// du vol : seules les différences sont jugées.
fn track(f: &Flight, setup: &Setup, launch: &Launch) -> Result<String, String> {
    let real = f.commands(0.0);
    let mean = |u: &[f64; 4]| u.iter().sum::<f64>() / 4.0;
    let mut sitl = launch()?;
    let flown = fly(f, setup, |k, w| {
        let level = mean(&real[k]);
        let ask =
            f.rate[(k + LEAD).min(f.rate.len() - 1)] * (500.0 / FULL_STICK_DEG_S.to_radians());
        // Lacet : une voie qui monte tourne à droite.
        let sticks = [ask.x, ask.y, 1000.0 * level - 500.0, -ask.z].map(|x| 1500.0 + x);
        let u = sitl.step(w, k.is_multiple_of(4).then_some(sticks))?;
        let shift = level - mean(&u);
        Ok(u.map(|u| (u + shift).clamp(0.0, 1.0)))
    })?;
    let mut out = String::from("used,speed,p,q,r,mp,mq,mr,u0,u1,u2,u3,m0,m1,m2,m3\n");
    for k in (0..f.used.len()).step_by(10) {
        let row = [f64::from(u8::from(f.used[k])), f.velocity[k].length()]
            .into_iter()
            .chain(f.rate[k].to_array())
            .chain(flown.rate[k].to_array())
            .chain(real[k])
            .chain(flown.command[k]);
        let row: Vec<String> = row.map(|x| format!("{x:.5}")).collect();
        let _ = writeln!(out, "{}", row.join(","));
    }
    Ok(out)
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut next = || args.next().ok_or(USAGE);
    let (stage, folder, name, to) = (next()?, next()?, next()?, next()?);
    let (folder, to) = (PathBuf::from(folder), PathBuf::from(to));
    if name.len() < 3 || !name.is_ascii() || is_control(&name) {
        return Err(format!("{name} : vol de contrôle ou nom inconnu, refusé"));
    }
    let (mut elf, mut workdir, mut sheet, mut log) = (None, None, None, None);
    let (mut sets, mut recall, mut turn) = (Vec::new(), false, 1.0);
    while let Some(a) = args.next() {
        let value = args.next().ok_or(format!("{a} : valeur absente"))?;
        match a.as_str() {
            "--elf" => elf = Some(PathBuf::from(value)),
            "--reglages" => workdir = Some(PathBuf::from(value)),
            "--fiche" => sheet = Some(value),
            "--journal" => log = Some(PathBuf::from(value)),
            "--rappel" => recall = true,
            "--inverse" => turn = -1.0,
            "--set" => sets.push(value),
            _ => return Err(format!("« {a} » inconnu\n{USAGE}")),
        }
    }
    let (elf, workdir) = (elf.ok_or(USAGE)?, workdir.ok_or(USAGE)?);
    // Appelé une fois tout lu : armé, Betaflight n'attend pas.
    let launch = || Sitl::launch(&elf, &workdir);
    if stage == "ouverte" {
        save(&to, &open(&folder, &name, recall.then_some(turn), &launch)?)?;
    } else {
        let text = std::fs::read_to_string(sheet.ok_or(USAGE)?).map_err(|e| e.to_string())?;
        let mut setup = Setup::new(DroneParams::from_toml(&text).map_err(|e| e.to_string())?);
        for s in sets {
            let (key, x) = s.split_once('=').ok_or(USAGE)?;
            setup.set(key, x.parse().map_err(|_| format!("{s} : nombre attendu"))?)?;
        }
        let raw = Raw::read_tii(&folder, &name)?;
        let mut flight = Flight::new(&name, &raw);
        if let Some(log) = log {
            flight.relog(
                &Raw::read_gyro(&log, &name)?,
                read_commands(&log, &name)?,
                raw.zero_s,
            );
        }
        match stage.as_str() {
            "fabriquer" => fabricate(&folder, &flight, raw.zero_s, &setup, &launch, &to)?,
            "suivre" => save(&to, &track(&flight, &setup, &launch)?)?,
            _ => return Err(USAGE.into()),
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trop de roulis à droite demandé : le gyro doit croire que le drone y tourne déjà. Et à 3 Hz
    /// le rappel ne pèse presque plus.
    #[test]
    fn the_recall_is_slow_and_opposes_the_drift() {
        let level = |hz: f64| {
            let mut r = Recall {
                turn: 1.0,
                slow: [DVec3::ZERO; 2],
            };
            (0..8000).fold(0.0, |most: f64, k| {
                let x = 0.1 * (std::f64::consts::TAU * hz * f64::from(k) * DT).cos();
                let b = r.bias(&[0.3 - x, 0.3 - x, 0.3 + x, 0.3 + x], &[0.3; 4]);
                assert!(b.y.abs() + b.z.abs() < 1e-12);
                if k > 6000 { most.max(b.x) } else { most }
            })
        };
        assert!((level(0.0) - 0.1 * RECALL).abs() < 1e-3);
        assert!(level(3.0) < 0.004 * RECALL);
    }
}
