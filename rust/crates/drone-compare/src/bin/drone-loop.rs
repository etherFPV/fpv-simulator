//! `drone-loop <étape> <dossier des CSV> <vol> <sortie.csv> [options]` : Betaflight 4.3.1 et un vol réel.
use drone_compare::flight::{DT, Flight, Raw, is_control, read_sticks};
use drone_compare::replay::{Setup, fly};
use drone_compare::signal::{lowpass, resample, resample_smooth};
use drone_compare::sitl::{Sitl, Sticks};
use drone_params::DroneParams;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const USAGE: &str = "Usage : drone-loop <étape> <dossier des CSV> <vol> <sortie> [options]
  ouverte     Betaflight reçoit gyro et voies du vol ; sortie : ses commandes
  fabriquer   voies du vol, rotation du modèle ; sortie : dossier d'un vol au format TII
  suivre      Betaflight tient la rotation mesurée ; sortie : commandes réelles et du modèle
  --elf fichier       Betaflight SITL 4.3.1
  --reglages dossier  contient eeprom.bin
  --rates a,b         rc_rate,srate des réglages : ôte l'écart lent entre ordre et gyro (ouverte)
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

/// Rotation demandée par une voie, °/s, avec les rates de type Betaflight.
fn asked(stick: f64, [rc_rate, srate]: [f64; 2]) -> f64 {
    let x = (stick - 1500.0) / 500.0;
    let rc = rc_rate / 100.0;
    let rc = if rc > 2.0 {
        rc + 14.54 * (rc - 2.0)
    } else {
        rc
    };
    200.0 * rc * x / (1.0 - (x.abs() * srate / 100.0).min(0.99))
}

/// Sous cette fréquence, l'écart entre ordre et gyro est ôté avec `--rates`.
const DRIFT_HZ: f64 = 0.5;

fn open(
    folder: &Path,
    name: &str,
    rates: Option<[f64; 2]>,
    launch: &Launch,
) -> Result<String, String> {
    let (t, w) = Raw::read_gyro(folder, name)?;
    let (times, rows) = read_sticks(folder, name)?;
    let mut feed = Feed {
        times,
        rows,
        next: 0,
        sent_s: f64::NEG_INFINITY,
    };
    let n = ((t[t.len() - 1] - t[0]) / DT) as usize;
    let mut rate: [Vec<f64>; 3] = std::array::from_fn(|i| {
        let x: Vec<f64> = w.iter().map(|w| w[i]).collect();
        resample_smooth(&t, &x, t[0], DT, n)
    });
    // Sans retour, l'intégrale de Betaflight dérive au moindre écart lent, puis les moteurs
    // butent. Une vraie boucle annule cet écart : on l'ôte, loin sous la bande jugée.
    if let Some(rates) = rates {
        for (w, (i, sign)) in rate.iter_mut().zip([(0, 1.0), (1, 1.0), (3, -1.0)]) {
            let ask: Vec<f64> = feed
                .rows
                .iter()
                .map(|s| sign * asked(s[i], rates))
                .collect();
            let ask = resample(&feed.times, &ask, t[0], DT, n);
            let mut gap: Vec<f64> = ask
                .iter()
                .zip(&*w)
                .map(|(a, w)| a.to_radians() - w)
                .collect();
            lowpass(&mut gap, DT, DRIFT_HZ);
            w.iter_mut().zip(gap).for_each(|(w, g)| *w += g);
        }
    }
    let mut out = String::from("timestamp,u0,u1,u2,u3\n");
    let mut sitl = launch()?;
    for k in 0..n {
        let now = t[0] + k as f64 * DT;
        let u = sitl.step([rate[0][k], rate[1][k], rate[2][k]].into(), feed.at(now))?;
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

/// Betaflight reçoit la rotation mesurée comme ordre. La moyenne des quatre commandes est celle
/// du vol : seules les différences sont jugées.
fn track(f: &Flight, setup: &Setup, launch: &Launch) -> Result<String, String> {
    let real = f.commands(0.0);
    let mean = |u: &[f64; 4]| u.iter().sum::<f64>() / 4.0;
    let mut sitl = launch()?;
    let flown = fly(f, setup, |k, w| {
        let level = mean(&real[k]);
        let ask = f.rate[k] * (500.0 / FULL_STICK_DEG_S.to_radians());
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
    let (mut elf, mut workdir, mut sheet) = (None, None, None);
    let (mut sets, mut rates) = (Vec::new(), None);
    while let Some(a) = args.next() {
        let value = args.next().ok_or(format!("{a} : valeur absente"))?;
        match a.as_str() {
            "--elf" => elf = Some(PathBuf::from(value)),
            "--reglages" => workdir = Some(PathBuf::from(value)),
            "--fiche" => sheet = Some(value),
            "--rates" => {
                let (a, b) = value.split_once(',').ok_or(USAGE)?;
                let number = |x: &str| x.parse::<f64>().map_err(|_| "--rates : deux nombres");
                rates = Some([number(a)?, number(b)?]);
            }
            "--set" => sets.push(value),
            _ => return Err(format!("« {a} » inconnu\n{USAGE}")),
        }
    }
    let (elf, workdir) = (elf.ok_or(USAGE)?, workdir.ok_or(USAGE)?);
    // Appelé une fois tout lu : armé, Betaflight n'attend pas.
    let launch = || Sitl::launch(&elf, &workdir);
    if stage == "ouverte" {
        save(&to, &open(&folder, &name, rates, &launch)?)?;
    } else {
        let text = std::fs::read_to_string(sheet.ok_or(USAGE)?).map_err(|e| e.to_string())?;
        let mut setup = Setup::new(DroneParams::from_toml(&text).map_err(|e| e.to_string())?);
        for s in sets {
            let (key, x) = s.split_once('=').ok_or(USAGE)?;
            setup.set(key, x.parse().map_err(|_| format!("{s} : nombre attendu"))?)?;
        }
        let raw = Raw::read_tii(&folder, &name)?;
        let flight = Flight::new(&name, &raw);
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

    /// Valeurs du configurateur Betaflight à fond de manche.
    #[test]
    fn published_rates_give_their_full_stick_speed() {
        assert!((asked(2000.0, [202.0, 0.0]) - 462.0).abs() < 1.0);
        assert!((asked(1000.0, [80.0, 70.0]) + 533.0).abs() < 1.0);
        assert!((asked(2000.0, [220.0, 0.0]) - FULL_STICK_DEG_S).abs() < 1e-9);
    }
}
