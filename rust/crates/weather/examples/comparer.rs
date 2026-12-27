//! Compare les intensités de turbulence à des mesures publiées. Règle et résultats :
//! `docs/etudes/2026-12-27-meteo-turbulence.md`.
//!
//! `comparer DOSSIER` : fichiers CSV des deux sources, hors du dépôt. Rien n'y est écrit.
use glam::DVec3;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use weather::*;

const HEIGHTS_M: [f64; 2] = [2.5, 5.3];
const KARMAN: f64 = 0.4;
const NEUTRAL: f64 = 0.05;

/// Air neutre, réécrit ici : écarts types divisés par u*, le long du vent, de travers, vertical.
/// La baisse avec la hauteur est ignorée : moins de 1 % sous 10 m, à ces vents.
const MODEL: [f64; 3] = [2.39, 1.92, 1.25];

/// Une période de 100 s, axes tournés le long du vent moyen.
#[derive(Clone, Copy)]
struct Period {
    speed: f64,
    /// Écarts types le long du vent, en travers, vertical.
    sigma: [f64; 3],
    /// z/L.
    stability: f64,
    /// Vitesse de frottement u*.
    friction: f64,
}

/// Lit les colonnes demandées ; une ligne incomplète est ignorée.
fn rows(
    path: &Path,
    names: &[&str],
    mut each: impl FnMut(&str, &[f64]),
) -> Result<(), Box<dyn Error>> {
    let mut lines = BufReader::new(File::open(path)?).lines();
    let header = lines.next().ok_or("fichier vide")??;
    let header: Vec<_> = header.split(',').map(str::trim).collect();
    let columns: Vec<_> = names
        .iter()
        .map(|n| {
            header
                .iter()
                .position(|h| h == n)
                .ok_or(format!("{n} absent"))
        })
        .collect::<Result<_, _>>()?;
    let mut values = vec![];
    for line in lines {
        let line = line?;
        let cells: Vec<_> = line.split(',').map(str::trim).collect();
        values.clear();
        values.extend(
            columns
                .iter()
                .map_while(|c| cells.get(*c)?.parse::<f64>().ok()),
        );
        if values.len() == names.len() && values.iter().all(|v| v.is_finite()) {
            each(&line, &values);
        }
    }
    Ok(())
}

/// Secondes depuis une origine quelconque, jours julien compris.
fn instant(line: &str) -> Option<i64> {
    let mut cells = line.split(',').map(str::trim);
    let mut parts = |mark| -> Option<[i64; 3]> {
        let v: Vec<i64> = cells
            .next()?
            .split(mark)
            .map_while(|x| x.parse().ok())
            .collect();
        v.try_into().ok()
    };
    let ([y, m, d], [hour, minute, second]) = (parts('-')?, parts(':')?);
    let (y, m) = if m > 2 { (y, m) } else { (y - 1, m + 12) };
    let day = 365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d;
    Some(((day * 24 + hour) * 60 + minute) * 60 + second)
}

fn sonic(
    path: &Path,
    height_m: f64,
    into: &mut BTreeMap<i64, Period>,
) -> Result<(), Box<dyn Error>> {
    let names = [
        "goodsum_N",
        "goodmean_u",
        "goodmean_v",
        "goodmean_T",
        "goodvar_uu",
        "goodvar_vv",
        "goodvar_ww",
        "goodcov_uv",
        "goodcov_uw",
        "goodcov_vw",
        "goodcov_wT",
    ];
    rows(path, &names, |line, v| {
        let &[count, u, v, t, uu, vv, ww, uv, uw, vw, wt] = v else {
            return;
        };
        let Some(at) = instant(line) else { return };
        let speed = u.hypot(v);
        // 90 % des mesures au moins, et des valeurs possibles.
        if count < 1440.0 || !(0.1..40.0).contains(&speed) || uu.min(vv).min(ww) <= 0.0 {
            return;
        }
        let (c, s) = (u / speed, v / speed);
        let along = c * c * uu + 2.0 * c * s * uv + s * s * vv;
        let across = s * s * uu - 2.0 * c * s * uv + c * c * vv;
        let friction = uw.hypot(vw).sqrt();
        let stability = -height_m * KARMAN * 9.81 * wt / (friction.powi(3) * t);
        let sigma = [along, across, ww].map(f64::sqrt);
        let period = Period {
            speed,
            sigma,
            stability,
            friction,
        };
        if t > 200.0 && sigma.iter().all(|x| x.is_finite()) {
            into.insert(at, period);
        }
    })
}

/// Quartiles.
fn spread(mut v: Vec<f64>) -> [f64; 3] {
    v.sort_by(f64::total_cmp);
    [1, 2, 3].map(|q| v.get(v.len() * q / 4).copied().unwrap_or(f64::NAN))
}

/// Part de l'écart type qui reste dans des périodes de 100 s : u, v, w.
fn kept_in_100_s(speed: f64, height_m: f64, roughness_m: f64) -> [f64; 3] {
    let profile = (height_m / roughness_m).ln() / (10.0 / roughness_m).ln();
    let wind_mps = speed / profile;
    let scenario = |turbulence| Scenario {
        id: "mesure".into(),
        seed: 0,
        turbulence_height_m: 3.0,
        sun: Sun {
            elevation_deg: 30.0,
            azimuth_deg: 180.0,
        },
        wind_mps,
        wind_from_deg: 270.0,
        gust_mps: wind_mps,
        gust_interval_s: 20.0,
        gust_length_m: 40.0,
        turbulence,
        roughness_m,
        air: None,
        visibility_m: 20_000.0,
        cloud_cover: 0.0,
    };
    let weather = |turbulence, seed| {
        let setup = Setup {
            scenario: scenario(turbulence),
            seed,
            shelter: 0.0,
            ground_z_m: 0.0,
        };
        Weather::new(setup).expect("vent possible")
    };
    let at = height_m * DVec3::Z;
    let steady = weather(0.0, 0).wind(0, at);
    let (mut inside, mut all) = (DVec3::ZERO, DVec3::ZERO);
    for seed in 0..400 {
        let w = weather(1.0, seed);
        // 16 mesures par seconde environ.
        let swirl: Vec<_> = (0..1600).map(|k| w.wind(k * 62, at) - steady).collect();
        let mean = swirl.iter().sum::<DVec3>() / 1600.0;
        inside += swirl.iter().map(|x| (x - mean) * (x - mean)).sum::<DVec3>();
        all += swirl.iter().map(|x| x * x).sum::<DVec3>();
    }
    (inside / all).to_array().map(f64::sqrt)
}

fn line(name: &str, measured: Vec<f64>, model: f64) {
    let [low, middle, high] = spread(measured);
    let gap = model / middle - 1.0;
    let verdict = if gap.abs() <= 0.25 {
        "proche"
    } else {
        "écart"
    };
    println!(
        "| {name} | {middle:.3} | {low:.3} à {high:.3} | {model:.3} | {:+.0} % | {verdict} |",
        100.0 * gap
    );
}

fn main_source(dir: &Path) -> Result<(), Box<dyn Error>> {
    let mut masts = [BTreeMap::new(), BTreeMap::new()];
    for (file, mast) in [
        ("ACRE-Low-2013-2018.csv", 0),
        ("ACRE-Low-2019-2021.csv", 0),
        ("ACRE-High_2017-2020.csv", 1),
    ] {
        sonic(&dir.join(file), HEIGHTS_M[mast], &mut masts[mast])?;
    }
    println!(
        "Périodes lisibles : {} et {}",
        masts[0].len(),
        masts[1].len()
    );
    let [ln_low, ln_high] = HEIGHTS_M.map(f64::ln);
    let (mut both, mut windy, mut neutral, mut kept) = (0, 0, 0, vec![]);
    let (mut weaker_above, mut months) = (0, vec![vec![]; 12]);
    for (at, low) in &masts[0] {
        // Les deux mâts n'ont pas la même horloge : la période la plus proche, à 50 s au plus.
        let near = masts[1]
            .range(at - 50..=at + 50)
            .min_by_key(|(t, _)| (*t - at).abs());
        let Some((_, high)) = near else { continue };
        both += 1;
        if !(2.0..=8.0).contains(&low.speed) {
            continue;
        }
        windy += 1;
        if low.stability.is_nan() || low.stability.abs() >= NEUTRAL {
            continue;
        }
        neutral += 1;
        weaker_above += u32::from(high.speed < low.speed);
        // Mois d'environ 30,4 jours, comptés depuis le 1er mars.
        let month = (*at as f64 / 86_400.0).rem_euclid(365.25) / 30.4375;
        months[month as usize].push([low.sigma[2] / low.speed, low.sigma[2] / low.friction]);
        let ln_z0 = (high.speed * ln_low - low.speed * ln_high) / (high.speed - low.speed);
        if (0.0002..=0.5).contains(&ln_z0.exp()) {
            kept.push(([*low, *high], ln_z0.exp()));
        }
    }
    println!(
        "Aux deux hauteurs : {both} ; vent de 2 à 8 m/s : {windy} ; presque neutres : {neutral} ; z0 possible : {}",
        kept.len()
    );
    println!("Hors règle : moins de vent en haut qu'en bas dans {weaker_above} périodes neutres");
    for (n, month) in months.iter().enumerate() {
        let [by_wind, by_friction] =
            [0, 1].map(|i| spread(month.iter().map(|m| m[i]).collect())[1]);
        println!(
            "Hors règle, mois {} à 2,5 m : {} périodes, σw/U {by_wind:.3}, σw/u* {by_friction:.2}",
            (n + 2) % 12 + 1,
            month.len()
        );
    }
    let roughness = spread(kept.iter().map(|k| k.1).collect());
    println!("z0, quartiles : {roughness:.4?} m");
    println!(
        "| Grandeur | Mesure, médiane | Quartiles | Modèle | Écart | Verdict |\n|---|---|---|---|---|---|"
    );
    for (i, z) in HEIGHTS_M.into_iter().enumerate() {
        let speed = spread(kept.iter().map(|k| k.0[i].speed).collect())[1];
        let part = kept_in_100_s(speed, z, roughness[1]);
        for (axis, name) in ["σu/U", "σv/U", "σw/U"].into_iter().enumerate() {
            let measured = kept.iter().map(|(p, _)| p[i].sigma[axis] / p[i].speed);
            let model = kept
                .iter()
                .map(|(_, z0)| MODEL[axis] * KARMAN / (z / z0).ln() * part[axis]);
            let model = spread(model.collect())[1];
            line(&format!("{name} à {z} m"), measured.collect(), model);
        }
        // Hors règle, ajouté après les résultats : pour comprendre, sans verdict.
        let scaled = |axis| {
            spread(
                kept.iter()
                    .map(|k| k.0[i].sigma[axis] / k.0[i].friction)
                    .collect(),
            )[1]
        };
        let z0 = kept
            .iter()
            .map(|(p, _)| z * (-KARMAN * p[i].speed / p[i].friction).exp());
        println!(
            "Hors règle à {z} m : σ/u* mesurés {:.2?} ; z0 tiré de u* {:.4?} m",
            [0, 1, 2].map(scaled),
            spread(z0.collect())
        );
        println!("Vent médian à {z} m : {speed:.2} m/s ; part gardée en 100 s : {part:.3?}");
    }
    Ok(())
}

fn second_source(dir: &Path) -> Result<(), Box<dyn Error>> {
    let names = ["zeta", "heights", "SigmaU", "SigmaV", "SigmaW"];
    let mut sites = vec![];
    for site in ["AHATS", "Cabauw", "CASES-99"] {
        let mut kept: Vec<[f64; 5]> = vec![];
        rows(
            &dir.join(format!("{site}_TurbulenceStatistics.csv")),
            &names,
            |_, v| {
                if v[0].abs() < NEUTRAL && v[1] < 10.0 {
                    kept.extend(<[f64; 5]>::try_from(v));
                }
            },
        )?;
        sites.push((site, kept));
    }
    let all = sites.iter().flat_map(|s| s.1.clone()).collect();
    sites.push(("Tous", all));
    for (what, unstable) in [
        ("30 min, air instable", true),
        ("1 min, air stable, non comparé", false),
    ] {
        println!(
            "\n{what}\n| Grandeur | Mesure, médiane | Quartiles | Modèle | Écart | Verdict |\n|---|---|---|---|---|---|"
        );
        for (site, kept) in &sites {
            let kept: Vec<_> = kept.iter().filter(|k| (k[0] < 0.0) == unstable).collect();
            let height = spread(kept.iter().map(|k| k[1]).collect())[1];
            for (axis, name) in ["σu/u*", "σv/u*", "σw/u*"].into_iter().enumerate() {
                let name = format!("{site}, {name}, {} périodes, {height} m", kept.len());
                line(
                    &name,
                    kept.iter().map(|k| k[2 + axis]).collect(),
                    MODEL[axis],
                );
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args().nth(1).ok_or("comparer DOSSIER")?;
    main_source(Path::new(&dir))?;
    second_source(Path::new(&dir))
}
