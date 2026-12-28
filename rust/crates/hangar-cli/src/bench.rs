//! Le calcul face aux bancs publiés du catalogue. Seuils fixés avant la mesure.
use crate::Refusal;
use drone_calc::{BenchError, Drive, drive, replay};
use drone_spec::{Bench, Part, PartId, Src};
use serde::Serialize;
use std::fmt::Write as _;

/// Écarts : calcul / mesure − 1.
#[derive(Serialize)]
pub struct Row {
    pub throttle: f64,
    pub thrust: f64,
    pub rpm: Option<f64>,
    pub current: f64,
    pub rpm_at_thrust: Option<f64>,
    pub current_at_thrust: f64,
}

#[derive(Serialize)]
pub struct Replayed {
    pub motor: PartId,
    pub prop: PartId,
    /// Vrai : ce banc n'a servi à aucun ajustement.
    pub predicted: bool,
    /// Ajusté, absorbe d'autres pertes : ce n'est pas le vrai courant à vide.
    pub i0_a: f64,
    pub rows: Vec<Row>,
}

#[derive(Serialize)]
pub struct Criterion {
    pub name: &'static str,
    pub limit: f64,
    /// Les bancs comparés ont servi à l'ajustement de la même grandeur.
    pub by_construction: bool,
    /// Bancs et lignes comparés.
    pub benches: usize,
    pub rows: usize,
    pub worst: Option<f64>,
    /// Lignes hors limite.
    pub failed: Vec<String>,
}

#[derive(Serialize)]
pub struct Results {
    /// Faux aussi quand rien n'a pu être comparé.
    pub passed: bool,
    pub criteria: Vec<Criterion>,
    pub benches: Vec<Replayed>,
}

type Pick = fn(&BenchError) -> Option<f64>;

/// Rejoue chaque banc publié. Ceux du programme, inventés, ne prouvent rien.
pub fn run(parts: &[Part]) -> Result<Results, Refusal> {
    let find = |id: &PartId| {
        let missing = || Refusal::Refused(format!("{id} : pièce d'un banc absente du catalogue"));
        parts.iter().find(|p| p.id == *id).ok_or_else(missing)
    };
    let mut all: Vec<(&Bench, Drive, Vec<BenchError>)> = vec![];
    for part in parts {
        // Un banc emprunté à un moteur voisin est déjà compté chez ce moteur.
        for b in part.bench.iter().filter(|b| b.motor == part.id) {
            if b.src <= Src::Fabricant {
                let d = drive(find(&b.motor)?, find(&b.prop)?, parts)?;
                let rows = replay(&d, b);
                all.push((b, d, rows));
            }
        }
    }
    let criterion = |name, limit, held_out, zone: [f64; 2], at_least: usize, pick: Pick| {
        let mut c = Criterion {
            name,
            limit,
            by_construction: false,
            benches: 0,
            rows: 0,
            worst: None,
            failed: vec![],
        };
        for (b, _, rows) in all.iter().filter(|(b, ..)| b.held_out == held_out) {
            let inside = |e: &&BenchError| (zone[0]..=zone[1]).contains(&e.throttle);
            let rows = rows.iter().filter(inside);
            let gaps: Vec<_> = rows.filter_map(|e| Some((e.throttle, pick(e)?))).collect();
            if gaps.len() < at_least {
                continue;
            }
            c.benches += 1;
            c.rows += gaps.len();
            for (throttle, gap) in gaps {
                if c.worst.is_none_or(|w: f64| gap.abs() > w.abs()) {
                    c.worst = Some(gap);
                }
                if gap.abs() > limit {
                    c.failed.push(format!(
                        "{} + {}, {:.0} % des gaz : {:+.1} %",
                        b.motor,
                        b.prop,
                        throttle * 100.0,
                        gap * 100.0
                    ));
                }
            }
        }
        c
    };
    let thrust: Pick = |e| Some(e.thrust);
    let full = [0.999, 1.0];
    let mut criteria = vec![
        criterion("Poussée, plein gaz", 0.08, false, full, 1, thrust),
        criterion("Régime, plein gaz", 0.05, false, full, 1, |e| e.rpm),
        criterion("Poussée, mi-gaz", 0.15, false, [0.4, 0.6], 1, thrust),
        criterion(
            "Courant, 20 à 40 % des gaz",
            0.15,
            false,
            [0.2, 0.4],
            2,
            |e| Some(e.current),
        ),
        criterion(
            "Poussée, couple mis de côté",
            0.15,
            true,
            [0.0, 1.0],
            1,
            thrust,
        ),
    ];
    // La résistance vient de cette ligne-là des bancs.
    criteria[1].by_construction = true;
    let row = |e: &BenchError| Row {
        throttle: e.throttle,
        thrust: e.thrust,
        rpm: e.rpm,
        current: e.current,
        rpm_at_thrust: e.rpm_at_thrust,
        current_at_thrust: e.current_at_thrust,
    };
    let replayed = |(b, d, rows): &(&Bench, Drive, Vec<BenchError>)| Replayed {
        motor: b.motor.clone(),
        prop: b.prop.clone(),
        predicted: b.held_out,
        i0_a: d.i0_a.v,
        rows: rows.iter().map(row).collect(),
    };
    Ok(Results {
        passed: !all.is_empty() && criteria.iter().all(|c| c.failed.is_empty()),
        criteria,
        benches: all.iter().map(replayed).collect(),
    })
}

impl Results {
    /// 0 réussi, 1 hors limite, 3 rien à comparer.
    pub fn code(&self) -> u8 {
        match (self.benches.is_empty(), self.passed) {
            (true, _) => 3,
            (false, true) => 0,
            (false, false) => 1,
        }
    }

    pub fn text(&self) -> String {
        if self.benches.is_empty() {
            return "INCOMPLET : aucun banc publié dans le catalogue de cette machine".into();
        }
        let mut out = String::from("Écarts calcul / mesure - 1, limite de courant levée.\n");
        for c in &self.criteria {
            let Some(worst) = c.worst else {
                let _ = writeln!(out, "  NON VÉRIFIÉ  {} : aucun banc ne le permet", c.name);
                continue;
            };
            let _ = writeln!(
                out,
                "  {}  {} : pire écart {:+.1} % pour {:.0} % ; {} bancs, {} lignes",
                match (c.failed.is_empty(), c.by_construction) {
                    (true, true) => "TENU, en partie par construction",
                    (true, false) => "TENU",
                    (false, _) => "RATÉ",
                },
                c.name,
                worst * 100.0,
                c.limit * 100.0,
                c.benches,
                c.rows
            );
            for f in &c.failed {
                let _ = writeln!(out, "        {f}");
            }
        }
        let gap = |v: f64| format!("{:+.1}", v * 100.0);
        let maybe = |v: Option<f64>| v.map_or("?".into(), gap);
        for b in &self.benches {
            let how = if b.predicted { "prédit" } else { "ajusté" };
            let _ = writeln!(
                out,
                "  {} + {} ({how}), courant à vide {:.1} A : ajusté, absorbe d'autres pertes",
                b.motor, b.prop, b.i0_a
            );
            for r in &b.rows {
                let _ = writeln!(
                    out,
                    "    gaz {:>3.0} % : poussée {}, régime {}, courant {} ; \
                     à poussée égale : régime {}, courant {}",
                    r.throttle * 100.0,
                    gap(r.thrust),
                    maybe(r.rpm),
                    gap(r.current),
                    maybe(r.rpm_at_thrust),
                    gap(r.current_at_thrust)
                );
            }
        }
        out
    }
}
