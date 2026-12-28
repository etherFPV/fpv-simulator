//! Moteur et hélice, d'après des bancs publiés.
use crate::CalcError;
use drone_params::{Motor, Prop, Table};
use drone_power::{Air, esc_current, loads};
use drone_spec::{Bench, Kind, Part, PartId, Quantity, Row, Side, Src};
use std::f64::consts::PI;

/// Densité à laquelle kf et kq sont donnés.
pub const RHO_REF: f64 = 1.225;
/// Un ajustement ne vaut jamais mieux que cela, à un écart-type. [Supposé]
const FIT_SIGMA: f64 = 0.05;
/// Moins de deux points entre 20 et 40 % des gaz.
const POOR_SIGMA: f64 = 0.35;
const SIMILAR_SIGMA: f64 = 0.25;
/// Résistance sans banc : milieu de 2 à 3,5 fois la nominale.
const R_FACTOR: f64 = 2.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Banc de ce moteur avec cette hélice.
    Bench,
    /// Banc d'un moteur voisin avec cette hélice.
    NeighbourMotor,
    /// Hélice jamais essayée, déduite d'une hélice proche.
    Similarity,
    /// Moteur et hélice pris chacun sur son banc.
    Combined,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// tr/min/V.
    pub kv: Quantity,
    pub r_eff_ohm: Quantity,
    /// Ajusté sur un banc, il absorbe d'autres pertes : bien plus que le vrai courant à vide.
    pub i0_a: Quantity,
    /// Dans un air de [`RHO_REF`].
    pub kf: Quantity,
    pub kq: Quantity,
    pub fitted_on: Origin,
}

/// Régime établi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settled {
    pub omega: f64,
    pub current: f64,
    pub bus_a: f64,
    pub thrust_n: f64,
}

/// Écarts relatifs d'une ligne de banc : calcul / mesure − 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BenchError {
    pub throttle: f64,
    pub thrust: f64,
    pub rpm: Option<f64>,
    pub current: f64,
    /// À poussée égale : l'ESC du banc n'y joue plus.
    pub rpm_at_thrust: Option<f64>,
    pub current_at_thrust: f64,
}

fn rad(rpm: f64) -> f64 {
    rpm * PI / 30.0
}

pub(crate) fn param(p: &Part, name: &str) -> Result<Quantity, CalcError> {
    let v = p.params.get(name).map(|v| v.quantity());
    v.ok_or_else(|| CalcError::missing(p, name))
}

/// Équilibre au point fixe, sans vitesse d'avance.
pub fn settle(m: &Motor, p: &Prop, air: &Air, cmd: f64, vb: f64) -> Settled {
    settle_at(m, p, air, cmd, vb, 0.0)
}

/// Équilibre d'une hélice qui avance à `axial` m/s selon son axe.
pub(crate) fn settle_at(m: &Motor, p: &Prop, air: &Air, cmd: f64, vb: f64, axial: f64) -> Settled {
    let moving = [0.0, 0.0, axial];
    let k = 1.0 / m.kv_rad_s_v;
    // Au-delà, même un moteur sans hélice freine.
    let (mut lo, mut hi) = (0.0, vb * m.kv_rad_s_v);
    for _ in 0..60 {
        let w = 0.5 * (lo + hi);
        let torque = k * (esc_current(m, cmd, vb, w) - m.i0_a);
        if torque > loads(p, air, w, moving).torque {
            lo = w;
        } else {
            hi = w;
        }
    }
    let current = esc_current(m, cmd, vb, lo);
    Settled {
        omega: lo,
        current,
        bus_a: (lo * k + m.r_eff_ohm * current) * current / vb,
        thrust_n: loads(p, air, lo, moving).thrust,
    }
}

struct Fit {
    r: f64,
    i0: f64,
    kf: f64,
    kq: f64,
    sigma_motor: f64,
    sigma_prop: f64,
}

/// Moindres carrés relatifs. `kf` : connu d'ailleurs, quand le banc ne donne pas le régime.
///
/// La commande de l'ESC n'est connue qu'à plein gaz : ailleurs, seule la puissance compte.
fn fit(b: &Bench, kv_rpm_v: f64, kf: Option<Quantity>) -> Option<Fit> {
    let k = 1.0 / rad(kv_rpm_v);
    let density = b.rho_kg_m3.unwrap_or(RHO_REF) / RHO_REF;
    // Le ralenti n'a pas de commande connue.
    let useful = |r: &&Row| r.throttle > 0.0 && r.thrust_n > 0.0 && r.amp > 0.0;
    let rows: Vec<(&Row, f64)> = b
        .rows
        .iter()
        .filter(useful)
        .filter_map(|r| {
            let estimated = || kf.map(|kf| (r.thrust_n / (density * kf.v)).sqrt());
            Some((r, r.rpm.map(rad).or_else(estimated)?))
        })
        .collect();
    if rows.len() < 3 {
        return None;
    }
    let count = rows.len() as f64;
    let ratios: Vec<f64> = rows
        .iter()
        .map(|(r, w)| density * w * w / r.thrust_n)
        .collect();
    let kf_fit = ratios.iter().sum::<f64>() / ratios.iter().map(|x| x * x).sum::<f64>();
    let kf_cost: f64 = ratios.iter().map(|x| (kf_fit * x - 1.0).powi(2)).sum();

    // Pour une résistance donnée : courant moteur de chaque ligne, puis I0 et kq en ligne droite.
    let try_r = |r_ohm: f64| {
        let points: Vec<_> = rows
            .iter()
            .map(|(r, w)| {
                let e = w * k;
                let current = match b.current {
                    Side::Motor => r.amp,
                    Side::Bus => {
                        let power = r.volt * r.amp;
                        2.0 * power / (e + (e * e + 4.0 * r_ohm * power).sqrt())
                    }
                };
                (current, density * w * w / k)
            })
            .collect();
        let (mut a11, mut a12, mut a22, mut b1, mut b2) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, x) in &points {
            let (u, v) = (1.0 / i, x / i);
            a11 += u * u;
            a12 += u * v;
            a22 += v * v;
            b1 += u;
            b2 += v;
        }
        let i0 = ((b1 * a22 - b2 * a12) / (a11 * a22 - a12 * a12)).max(0.0);
        let kq = (b2 - i0 * a12) / a22;
        let mut cost = 0.0;
        for ((r, w), (current, x)) in rows.iter().zip(&points) {
            let model = i0 + kq * x;
            cost += (model / current - 1.0).powi(2);
            if r.throttle >= 0.999 {
                cost += ((w * k + r_ohm * model) / r.volt - 1.0).powi(2);
            }
        }
        (cost, i0, kq)
    };
    // Balayage de 1 mΩ à 10 Ω, puis section dorée autour du meilleur.
    let at = |n: f64| 1e-3 * 10f64.powf(n / 50.0);
    let cost = |n: f64| try_r(at(n)).0;
    let best = (0..=200)
        .map(f64::from)
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))?;
    let (mut lo, mut hi) = (best - 1.0, best + 1.0);
    for _ in 0..60 {
        let (a, b) = (hi - 0.618 * (hi - lo), lo + 0.618 * (hi - lo));
        if cost(a) < cost(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let r = at(0.5 * (lo + hi));
    let (cost, i0, kq) = try_r(r);
    if kq <= 0.0 || !cost.is_finite() {
        return None;
    }
    let rms = (cost / count).sqrt();
    let zone = rows
        .iter()
        .filter(|(r, _)| (0.2..=0.4).contains(&r.throttle));
    let poor = zone.count() < 2 || kf.is_some();
    let known = kf.map_or(0.0, |kf| kf.sigma);
    Some(Fit {
        r,
        i0,
        kf: kf_fit,
        kq,
        sigma_motor: rms.max(if poor { POOR_SIGMA } else { FIT_SIGMA }),
        sigma_prop: rms.max((kf_cost / count).sqrt()).max(FIT_SIGMA).max(known),
    })
}

/// Bancs permis de toutes les pièces, avec le KV du vrai moteur de chacun.
fn usable(parts: &[Part]) -> Vec<(&Bench, f64)> {
    let mut all: Vec<_> = parts
        .iter()
        .flat_map(|p| &p.bench)
        .filter(|b| !b.held_out)
        .filter_map(|b| Some((b, kv_of(parts, &b.motor)?)))
        .collect();
    // L'ordre du catalogue ne compte pas ; celui des bancs d'une même fiche, si.
    all.sort_by(|a, b| a.0.motor.cmp(&b.0.motor));
    all
}

fn kv_of(parts: &[Part], motor: &PartId) -> Option<f64> {
    let part = parts.iter().find(|p| p.id == *motor)?;
    part.params.get("kv_rpm_v").map(|v| v.v)
}

fn quantity(v: f64, src: Src, sigma: f64) -> Quantity {
    Quantity { v, src, sigma }
}

/// Un ajustement est un calcul, jamais une mesure.
fn bench_src(b: &Bench) -> Src {
    Src::combine([b.src, b.volt_src.unwrap_or(b.src)])
}

/// kf et kq d'une hélice d'après un banc avec régime, sur n'importe quel moteur.
fn tested(prop: &PartId, benches: &[(&Bench, f64)]) -> Option<(Quantity, Quantity)> {
    let with_rpm = |b: &Bench| b.prop == *prop && b.rows.iter().any(|r| r.rpm.is_some());
    let mut own = benches.iter().filter(|(b, _)| with_rpm(b));
    own.find_map(|(b, kv)| {
        let f = fit(b, *kv, None)?;
        let of = |v| quantity(v, bench_src(b), f.sigma_prop);
        Some((of(f.kf), of(f.kq)))
    })
}

/// Similitude depuis l'hélice essayée la plus proche, dans un domaine étroit. [Supposé]
fn similar(
    prop: &Part,
    parts: &[Part],
    benches: &[(&Bench, f64)],
) -> Result<Option<(Quantity, Quantity)>, CalcError> {
    let shape = |p: &Part| -> Result<[f64; 3], CalcError> {
        let (d, pitch) = (param(p, "diameter_m")?.v, param(p, "pitch_m")?.v);
        Ok([d, pitch / d, param(p, "blades")?.v])
    };
    let [d, slope, blades] = shape(prop)?;
    let mut best: Option<(f64, Quantity, Quantity)> = None;
    for p in parts.iter().filter(|p| p.kind == Kind::Prop) {
        // Une hélice mal décrite ne sert pas de modèle.
        let Ok([d0, slope0, blades0]) = shape(p) else {
            continue;
        };
        let (size, pitch) = (d / d0, slope / slope0);
        let gap = (size - 1.0).abs() + (pitch - 1.0).abs();
        let close = blades == blades0 && (size - 1.0).abs() <= 0.15 && (pitch - 1.0).abs() <= 0.2;
        if !close || best.as_ref().is_some_and(|b| b.0 <= gap) {
            continue;
        }
        if let Some((kf, kq)) = tested(&p.id, benches) {
            let scaled = |q: Quantity, power| {
                let sigma = q.sigma.max(SIMILAR_SIGMA);
                quantity(q.v * size.powi(power) * pitch, q.src, sigma)
            };
            best = Some((gap, scaled(kf, 4), scaled(kq, 5)));
        }
    }
    Ok(best.map(|(_, kf, kq)| (kf, kq)))
}

fn no_bench(prop: &Part, motor: &Part, parts: &[Part], benches: &[(&Bench, f64)]) -> CalcError {
    let known = |id: &&PartId| parts.iter().any(|p| p.id == **id) && tested(id, benches).is_some();
    let on_motor = benches.iter().filter(|(b, _)| b.motor == motor.id);
    let suggest = on_motor.chain(benches).map(|(b, _)| &b.prop).find(known);
    CalcError {
        code: "NO_BENCH",
        what: prop.id.to_string(),
        reason: "aucun essai de cette hélice, ni d'une hélice assez proche".into(),
        suggest: suggest.cloned(),
    }
}

/// Moteur et hélice ensemble. `parts` : catalogue, avec ses bancs. Un banc mis de côté n'est
/// jamais lu.
pub fn drive(motor: &Part, prop: &Part, parts: &[Part]) -> Result<Drive, CalcError> {
    let kv = param(motor, "kv_rpm_v")?;
    let benches = usable(parts);
    // Le vrai moteur d'abord, un voisin sinon ; dans l'ordre de la fiche.
    let pick = |prop: Option<&PartId>| {
        let own = || {
            let kept = motor.bench.iter().filter(|b| !b.held_out);
            kept.filter(|b| prop.is_none_or(|p| b.prop == *p))
        };
        own().find(|b| b.motor == motor.id).or_else(|| own().next())
    };
    let fitted = |b: &Bench| -> Result<Option<Fit>, CalcError> {
        let bench_kv = if b.motor == motor.id {
            kv.v
        } else {
            kv_of(parts, &b.motor).ok_or_else(|| CalcError {
                code: "MISSING",
                what: b.motor.to_string(),
                reason: format!("moteur du banc de {}, absent du catalogue", motor.id),
                suggest: None,
            })?
        };
        if b.rows.iter().any(|r| r.rpm.is_some()) {
            return Ok(fit(b, bench_kv, None));
        }
        // Aucun régime : il se déduit de la poussée, si l'hélice est connue d'ailleurs.
        let mut known = tested(&b.prop, &benches);
        if let (None, Some(p)) = (&known, parts.iter().find(|p| p.id == b.prop)) {
            known = similar(p, parts, &benches)?;
        }
        Ok(known.and_then(|(kf, _)| fit(b, bench_kv, Some(kf))))
    };
    let motor_side = |b: &Bench, f: &Fit| {
        let (src, sigma) = if b.motor == motor.id {
            (bench_src(b), f.sigma_motor)
        } else {
            (Src::Suppose, f.sigma_motor.max(POOR_SIGMA))
        };
        (quantity(f.r, src, sigma), quantity(f.i0, src, sigma))
    };

    if let Some(b) = pick(Some(&prop.id))
        && let Some(f) = fitted(b)?
    {
        let (r_eff_ohm, i0_a) = motor_side(b, &f);
        return Ok(Drive {
            kv,
            r_eff_ohm,
            i0_a,
            kf: quantity(f.kf, r_eff_ohm.src, f.sigma_prop),
            kq: quantity(f.kq, r_eff_ohm.src, f.sigma_prop),
            fitted_on: if b.motor == motor.id {
                Origin::Bench
            } else {
                Origin::NeighbourMotor
            },
        });
    }

    let (fitted_on, (kf, kq)) = match tested(&prop.id, &benches) {
        Some(k) => (Origin::Combined, k),
        None => match similar(prop, parts, &benches)? {
            Some(k) => (Origin::Similarity, k),
            None => return Err(no_bench(prop, motor, parts, &benches)),
        },
    };
    let on_motor = match pick(None) {
        Some(b) => fitted(b)?.map(|f| motor_side(b, &f)),
        None => None,
    };
    let (r_eff_ohm, i0_a) = match on_motor {
        Some(found) => found,
        None => (
            quantity(
                R_FACTOR * param(motor, "r_ohm")?.v,
                Src::Suppose,
                POOR_SIGMA,
            ),
            quantity(param(motor, "i0_a")?.v, Src::Suppose, POOR_SIGMA),
        ),
    };
    Ok(Drive {
        kv,
        r_eff_ohm,
        i0_a,
        kf,
        kq,
        fitted_on,
    })
}

/// Table générique de l'avance, celle des drones livrés : j, poussée, couple. [Supposé]
pub(crate) const ADVANCE: [[f64; 5]; 3] = [
    [-0.3, 0.0, 0.45, 0.9, 1.5],
    [1.15, 1.0, 0.6, 0.0, -0.9],
    [1.05, 1.0, 0.75, 0.2, -0.6],
];

/// Gaz les plus bas qui pourraient suffire là où le calcul demande `command`.
///
/// [Mesuré] Sur les bancs publiés, un ESC tourne plus vite que « commande = gaz » : jusqu'à 12
/// points de gaz d'écart à bas gaz, 8 à partir de 75 %. Le calcul n'est pas corrigé.
pub fn command_low(command: f64) -> f64 {
    let gap = if command < 0.75 { 0.12 } else { 0.08 };
    (command - gap).max(0.0)
}

/// Refait le banc, limite de courant levée : sinon le plein gaz serait juste par construction.
/// La commande de l'ESC est supposée égale aux gaz.
pub fn replay(d: &Drive, bench: &Bench) -> Vec<BenchError> {
    let motor = Motor {
        kv_rad_s_v: rad(d.kv.v),
        r_eff_ohm: d.r_eff_ohm.v,
        i0_a: d.i0_a.v,
        i_drive_max_a: f64::INFINITY,
        i_brake_max_a: f64::INFINITY,
    };
    let table = |y: &[f64]| Table::new(&ADVANCE[0], y).expect("table contrôlée");
    let prop = Prop {
        // Sans vitesse d'avance ni pertes de Mach, le diamètre ne sert pas.
        diameter_m: 0.1,
        kf: d.kf.v,
        kq: d.kq.v,
        lambda: 0.0,
        kh: 0.0,
        km: 0.0,
        v_perp_max: 0.0,
        ct: table(&ADVANCE[1]),
        cq: table(&ADVANCE[2]),
    };
    let density_ratio = bench.rho_kg_m3.unwrap_or(RHO_REF) / RHO_REF;
    let air = Air {
        density_ratio,
        ..Air::default()
    };
    let side = |current: f64, bus: f64| match bench.current {
        Side::Motor => current,
        Side::Bus => bus,
    };
    let k = 1.0 / motor.kv_rad_s_v;
    let useful = |r: &&Row| r.throttle > 0.0 && r.thrust_n > 0.0 && r.amp > 0.0;
    let line = |r: &Row| {
        let s = settle(&motor, &prop, &air, r.throttle, r.volt);
        let omega = (r.thrust_n / (density_ratio * prop.kf)).sqrt();
        let current = motor.i0_a + loads(&prop, &air, omega, [0.0; 3]).torque / k;
        let bus = (omega * k + motor.r_eff_ohm * current) * current / r.volt;
        BenchError {
            throttle: r.throttle,
            thrust: s.thrust_n / r.thrust_n - 1.0,
            rpm: r.rpm.map(|v| s.omega / rad(v) - 1.0),
            current: side(s.current, s.bus_a) / r.amp - 1.0,
            rpm_at_thrust: r.rpm.map(|v| omega / rad(v) - 1.0),
            current_at_thrust: side(current, bus) / r.amp - 1.0,
        }
    };
    bench.rows.iter().filter(useful).map(line).collect()
}
