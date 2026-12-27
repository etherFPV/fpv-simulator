//! `drone-compare <dossier des CSV> <fiche du drone> [options]`
use drone_compare::fit::{SimpleLaw, fit, parallel};
use drone_compare::flight::{Flight, RIGS, Raw, is_control};
use drone_compare::replay::{Hub, Setup, drift, replay};
use drone_compare::score::{REGIMES, Score};
use drone_params::DroneParams;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const USAGE: &str = "Usage : drone-compare <dossier des CSV TII> <fiche.toml> [options]
  --set nom=valeur    change un réglage (répétable)
  --fit nom,nom,...   ajuste des réglages sur les vols de calage ; `cg`, `delay` et `load` : un par montage
  --weights a,b,...   poids des six grandeurs : avant, gauche, axe, roulis, tangage, lacet
  --control           mesure les vols de contrôle, sinon ceux de calage
  --hub forme         essai : const, j (1 − J/J₀), ct ou table, multiplie kM
  --rigs 0,1,2,3      ne garde que ces montages
  --only texte        ne garde que les vols dont le nom contient ce texte
  --dump dossier      écrit mesure et modèle en CSV, un instant sur dix";

fn names(folder: &Path) -> Result<Vec<String>, String> {
    let files = std::fs::read_dir(folder).map_err(|e| format!("{} : {e}", folder.display()))?;
    let mut out: Vec<String> = files
        .filter_map(|f| f.ok()?.file_name().into_string().ok())
        .filter_map(|f| {
            Some(
                f.strip_prefix("mocap_flight-")?
                    .strip_suffix(".csv")?
                    .to_string(),
            )
        })
        .collect();
    out.sort();
    Ok(out)
}

fn dump(folder: &Path, f: &Flight, setup: &Setup) -> std::io::Result<()> {
    let r = replay(f, setup);
    let u = f.commands(setup.delay_s[f.rig]);
    let mut out = std::io::BufWriter::new(std::fs::File::create(
        folder.join(format!("{}.csv", f.name)),
    )?);
    writeln!(
        out,
        "used,z,vbat,vx,vy,vz,p,q,r,u0,u1,u2,u3,w0,w1,w2,w3,t0,t1,t2,t3,t4,t5,m0,m1,m2,m3,m4,m5"
    )?;
    for k in (0..f.used.len()).step_by(10) {
        let v = f.attitude[k].inverse() * f.velocity[k];
        let row = [
            f64::from(u8::from(f.used[k])),
            f.position[k].z,
            f.voltage[k],
        ]
        .into_iter()
        .chain(v.to_array())
        .chain(f.rate[k].to_array())
        .chain(u[k])
        .chain(r.omega[k])
        .chain(f.target.iter().map(|x| x[k]))
        .chain(r.six.iter().map(|x| x[k]));
        let row: Vec<String> = row.map(|x| format!("{x:.5}")).collect();
        writeln!(out, "{}", row.join(","))?;
    }
    out.flush()
}

fn table(title: &str, scores: &[(String, Score)]) {
    println!(
        "\n{title}\n| Vol | axe | horizontal | roulis | tangage | lacet | axe hors gravité |\n|---|---|---|---|---|---|---|"
    );
    for (name, s) in scores {
        print!(
            "| {name} | {:.1} | {:.0} |",
            s.percent(0, 2),
            s.side_percent(0)
        );
        println!(
            " {:.0} | {:.0} | {:.0} | {:.1} |",
            s.percent(0, 3),
            s.percent(0, 4),
            s.percent(0, 5),
            s.swing_percent()
        );
    }
}

fn by_regime(title: &str, scores: &[(String, Score)]) {
    let mut total = Score::default();
    scores.iter().for_each(|(_, s)| total.add(s));
    println!(
        "\n{title}\n| Régime | durée s | axe | horizontal | roulis | tangage | lacet | axe m/s² |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    for (r, name) in REGIMES.iter().enumerate() {
        print!("| {name} | {:.0} ", total.count[r] as f64 * 1e-3);
        print!(
            "| {:.1} | {:.0} ",
            total.percent(r, 2),
            total.side_percent(r)
        );
        (3..6).for_each(|i| print!("| {:.0} ", total.percent(r, i)));
        println!("| {:.2} sur {:.1} |", total.rms(r, 2), total.real_rms(r, 2));
    }
    println!("Axe hors gravité : {:.1} %", total.swing_percent());
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(folder), Some(file)) = (args.next(), args.next()) else {
        return Err(USAGE.into());
    };
    println!("Code : {}", env!("CODE_VERSION"));
    let folder = PathBuf::from(folder);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{file} : {e}"))?;
    let drone = DroneParams::from_toml(&text).map_err(|e| e.to_string())?;
    println!("Fiche : {file}, empreinte {}", drone.physics_hash());
    let options: Vec<String> = std::env::args().skip(3).collect();
    println!("Options : {}", options.join(" "));
    let mut setup = Setup::new(drone);
    let (mut fitted, mut weights) = (Vec::new(), [1.0, 1.0, 3.0, 0.5, 0.5, 0.5]);
    let (mut control, mut only, mut dump_to) = (false, String::new(), None);
    let mut rigs: Vec<usize> = (0..RIGS).collect();
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} : valeur absente"));
        let number = |x: &str| {
            x.trim()
                .parse::<f64>()
                .map_err(|_| format!("« {x} » : nombre attendu"))
        };
        match a.as_str() {
            "--set" => {
                let v = value()?;
                let (name, x) = v.split_once('=').ok_or(USAGE)?;
                setup.set(name, number(x)?)?;
            }
            "--fit" => {
                for name in value()?.split(',') {
                    if name == "cg" {
                        let all =
                            (0..RIGS).flat_map(|r| ["x", "y", "z"].map(|a| format!("cg{a}{r}")));
                        fitted.extend(all);
                    } else if name == "delay" || name == "load" {
                        fitted.extend((0..RIGS).map(|r| format!("{name}{r}")));
                    } else {
                        fitted.push(name.to_string());
                    }
                }
            }
            "--weights" => {
                let v = value()?
                    .split(',')
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?;
                weights = v.try_into().map_err(|_| "six poids attendus")?;
            }
            "--control" => control = true,
            "--hub" => {
                setup.hub = match value()?.as_str() {
                    "const" => Hub::Constant,
                    "j" => Hub::Line,
                    "ct" => Hub::Thrust,
                    "table" => Hub::Grid,
                    x => return Err(format!("forme « {x} » inconnue")),
                }
            }
            "--rigs" => {
                rigs = value()?
                    .split(',')
                    .map(|r| r.parse().map_err(|_| format!("montage « {r} » inconnu")))
                    .collect::<Result<Vec<usize>, _>>()?;
            }
            "--only" => only = value()?,
            "--dump" => dump_to = Some(PathBuf::from(value()?)),
            _ => return Err(format!("« {a} » inconnu\n{USAGE}")),
        }
    }
    let chosen: Vec<String> = names(&folder)?
        .into_iter()
        .filter(|n| n.contains(&only))
        .collect();
    let loaded = parallel(&chosen, |n| {
        Raw::read_tii(&folder, n).map(|r| Flight::new(n, &r))
    });
    let mut flights = loaded.into_iter().collect::<Result<Vec<_>, _>>()?;
    flights.retain(|f| rigs.contains(&f.rig));
    let (held, seen): (Vec<&Flight>, Vec<&Flight>) =
        flights.iter().partition(|f| is_control(&f.name));
    if !fitted.is_empty() {
        let list: Vec<&str> = fitted.iter().map(String::as_str).collect();
        setup = fit(&seen, &setup, &list, &weights)?;
        for name in list {
            println!("{name} = {:.5e}", setup.get(name)?);
        }
    }
    let shown = if control { &held } else { &seen };
    println!(
        "| Vol | s | décalage ms | bascule ° | rotation inexpliquée % | hélices |\n|---|---|---|---|---|---|"
    );
    for f in shown {
        let seconds = f.used.iter().filter(|u| **u).count() as f64 * 1e-3;
        let tilt = f.tilt * 180.0 / std::f64::consts::PI;
        print!("| {} | {seconds:.0} | {:.1} ", f.name, f.clock_offset * 1e3);
        println!(
            "| {:.1} {:.1} {:.1} | {:.0} | {} |",
            tilt.x,
            tilt.y,
            tilt.z,
            100.0 * f.rate_error,
            if f.reversed { "inversées" } else { "normales" }
        );
    }
    let replays = parallel(shown, |f| replay(f, &setup));
    let named = |s: Vec<Score>| -> Vec<(String, Score)> {
        shown.iter().map(|f| f.name.clone()).zip(s).collect()
    };
    let scores = named(
        shown
            .iter()
            .zip(&replays)
            .map(|(f, r)| Score::new(f, &r.six))
            .collect(),
    );
    table("Modèle, erreur en % de la mesure", &scores);
    by_regime("Modèle, par régime", &scores);
    if !seen.is_empty() {
        let law = SimpleLaw::fit(&seen);
        let simple = named(parallel(shown, |f| Score::new(f, &law.predict(f))));
        println!("\nLoi simple {law:?}");
        by_regime("Loi a·Σu + b·Σu², par régime", &simple);
        let line: Vec<String> = simple
            .iter()
            .map(|(n, s)| format!("{n} {:.1}", s.percent(0, 2)))
            .collect();
        println!("Axe par vol : {}", line.join(" ; "));
    }
    println!(
        "\n| Vol | vitesse après 1 s, m/s (triviale) | attitude après 0,2 s, ° (triviale) |\n|---|---|---|"
    );
    for (f, r) in shown.iter().zip(&replays) {
        let d = drift(f, &setup, r);
        print!(
            "| {} | {:.2} ({:.1}) ",
            f.name, d.velocity[0], d.velocity[1]
        );
        println!("| {:.1} ({:.1}) |", d.attitude[0], d.attitude[1]);
    }
    if let Some(to) = dump_to {
        for f in shown {
            dump(&to, f, &setup).map_err(|e| e.to_string())?;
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
