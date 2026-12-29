//! Contrôles d'un montage : conception de l'atelier, section 7.
use crate::drive::param;
use crate::endurance::{G, full_throttle, steady};
use crate::physics::at;
use crate::{CalcError, Origin, Physics, Piece, part_mass, physics};
use content_id::ContentId;
use drone_power::Air;
use drone_spec::{Assembly, CORNERS, Kind, Part, PartId, Placed, Shape};

const MIN_THRUST: f64 = 1.5;
const MAX_HOVER: f64 = 0.7;
/// Grammes par élément et par Ah.
const BATTERY_REFUSED: [f64; 2] = [17.0, 45.0];
const BATTERY_ODD: [f64; 2] = [21.0, 33.0];
const MAX_OFFSET_M: f64 = 0.010;
const MAX_MACH: f64 = 0.7;
/// Mousse et sangle qui s'écrasent, formes arrondies. [Supposé]
const MAX_OVERLAP_M: f64 = 0.002;
/// Un moteur tourné sur son axe reste droit, aux arrondis près.
const MAX_TILT_DEG: f64 = 0.01;

/// Valeur et limite en unités SI, sauf : degrés, vis en mm, batterie en g par élément et par Ah.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub slot: String,
    pub value: f64,
    pub limit: f64,
    /// Pièce du catalogue qui supprime ce refus sans en créer un autre.
    pub suggest: Option<PartId>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Findings {
    pub refusals: Vec<Finding>,
    pub warnings: Vec<Finding>,
}

fn finding(code: &'static str, slot: impl Into<String>, value: f64, limit: f64) -> Finding {
    Finding {
        code,
        slot: slot.into(),
        value,
        limit,
        suggest: None,
    }
}

/// Garde le pire de chaque défaut : la plus petite marge.
fn worst(list: impl Iterator<Item = (f64, Finding)>) -> Option<Finding> {
    list.filter(|(margin, _)| *margin < 0.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, f)| f)
}

/// Refus et avertissements. `parts` : catalogue où chercher une pièce de remplacement.
pub fn check(a: &Assembly, p: &Physics, air: &Air, parts: &[Part]) -> Result<Findings, CalcError> {
    let mut refusals = refusals(a, p, air)?;
    for i in 0..refusals.len() {
        refusals[i].suggest = suggest(a, &refusals, i, air, parts);
    }
    Ok(Findings {
        refusals,
        warnings: warnings(a, p, air)?,
    })
}

fn piece(placed: &Placed, part: &Part) -> Piece {
    Piece {
        mass_kg: 0.0,
        shape: part.shape,
        pos_m: placed.pos_m,
        rot_deg: placed.rot_deg,
    }
}

/// Pose `new` à la place de `old` : une batterie garde sa face contre le châssis, sinon une plus
/// haute s'y enfoncerait. Les autres pièces gardent leur centre.
pub fn seat(placed: &mut Placed, old: &Part, new: &Part) {
    if new.kind == Kind::Battery {
        let half = |part| piece(placed, part).half_extent()[2];
        let z = placed.pos_m[2];
        let moved = z + (half(new) - half(old)) * z.signum();
        // Au micron : aller et retour rendent la même place.
        placed.pos_m[2] = (moved * 1e6).round() / 1e6;
    }
    placed.part = new.id.clone();
}

/// Ces deux pièces ne peuvent pas occuper la même place. Les hélices ont leurs contrôles.
fn solid(frame: &Part, one: &Part, two: &Part) -> bool {
    let inside = |kind| match kind {
        // La forme du châssis enveloppe ses bras et l'électronique.
        Kind::Battery | Kind::Payload => param(frame, "ducted").map_or(0.0, |q| q.v) == 0.0,
        _ => false,
    };
    match (one.kind, two.kind) {
        (Kind::Prop, _) | (_, Kind::Prop) => false,
        (Kind::Frame, other) | (other, Kind::Frame) => inside(other),
        _ => true,
    }
}

/// De combien deux pièces se traversent, au plus court.
fn overlap(one: &Piece, two: &Piece) -> f64 {
    let (a, b) = (one.half_extent(), two.half_extent());
    let depth = |k: usize| a[k] + b[k] - (one.pos_m[k] - two.pos_m[k]).abs();
    depth(0).min(depth(1)).min(depth(2))
}

struct Disc<'a> {
    slot: &'a str,
    pos_m: [f64; 3],
    radius_m: f64,
    half_height_m: f64,
}

fn discs(a: &Assembly) -> Result<Vec<Disc<'_>>, CalcError> {
    let one = |corner| {
        let (placed, part) = at(a, &format!("prop.{corner}"));
        Ok(Disc {
            slot: &placed.slot,
            pos_m: placed.pos_m,
            radius_m: param(part, "diameter_m")?.v / 2.0,
            half_height_m: match part.shape {
                Shape::Box { size_m } => size_m[2] / 2.0,
                Shape::Cylinder { height_m, .. } => height_m / 2.0,
            },
        })
    };
    CORNERS.into_iter().map(one).collect()
}

/// Grammes par élément et par Ah.
fn battery_density(a: &Assembly) -> Result<f64, CalcError> {
    let (_, b) = at(a, "battery");
    let size = param(b, "cells")?.v * param(b, "capacity_ah")?.v;
    Ok(part_mass(b)?.v * 1000.0 / size)
}

fn outside(v: f64, [low, high]: [f64; 2]) -> Option<f64> {
    if v < low {
        Some(low)
    } else {
        (v > high).then_some(high)
    }
}

fn refusals(a: &Assembly, p: &Physics, air: &Air) -> Result<Vec<Finding>, CalcError> {
    let mut out = vec![];
    let discs = discs(a)?;
    let level = |z: f64, half: f64, d: &Disc| (z - d.pos_m[2]).abs() < half + d.half_height_m;

    let pairs = (0..4).flat_map(|i| (0..i).map(move |j| (i, j)));
    out.extend(worst(pairs.filter_map(|(i, j)| {
        let (one, two) = (&discs[i], &discs[j]);
        let [x, y] = [0, 1].map(|k| one.pos_m[k] - two.pos_m[k]);
        let gap = x.hypot(y) - one.radius_m - two.radius_m;
        level(two.pos_m[2], two.half_height_m, one)
            .then(|| (gap, finding("PROPS_TOUCH", one.slot, gap, 0.0)))
    })));

    let mut hits = vec![];
    for (placed, part) in a.placed() {
        let half = piece(placed, part).half_extent();
        for d in &discs {
            let corner = d.slot.trim_start_matches("prop.");
            let own = part.kind == Kind::Motor && placed.slot.ends_with(corner);
            if part.kind == Kind::Prop || own || !level(placed.pos_m[2], half[2], d) {
                continue;
            }
            let [x, y] = [0, 1].map(|k| ((d.pos_m[k] - placed.pos_m[k]).abs() - half[k]).max(0.0));
            let gap = x.hypot(y) - d.radius_m;
            hits.push((gap, finding("PROP_HITS", d.slot, gap, 0.0)));
        }
    }
    out.extend(worst(hits.into_iter()));

    let frame = at(a, "frame").1;
    let all: &Vec<_> = &a.placed().collect();
    let pairs = (0..all.len()).flat_map(|i| (0..i).map(move |j| (all[i], all[j])));
    let pairs = pairs.filter(|((_, one), (_, two))| solid(frame, one, two));
    out.extend(worst(pairs.map(|(one, two)| {
        let depth = overlap(&piece(one.0, one.1), &piece(two.0, two.1));
        // La batterie d'abord : c'est elle qu'on change.
        let slot = if two.1.kind == Kind::Battery {
            two
        } else {
            one
        };
        let slot = &slot.0.slot;
        let found = finding("PARTS_CROSS", slot, depth, MAX_OVERLAP_M);
        (MAX_OVERLAP_M - depth, found)
    })));

    let mount = param(frame, "mount_mm")?.v;
    let cells = param(at(a, "battery").1, "cells")?.v;
    let (mut mounts, mut volts, mut tilts) = (vec![], vec![], vec![]);
    for corner in CORNERS {
        let slot = format!("motor.{corner}");
        let (placed, motor) = at(a, &slot);
        let own = param(motor, "mount_mm")?.v;
        mounts.push((-(own - mount).abs(), finding("MOUNT", &slot, own, mount)));
        let most = param(motor, "max_cells")?.v;
        volts.push((most - cells, finding("VOLTAGE", &slot, cells, most)));
        let tilt = piece(placed, motor).rotation()[2][2].clamp(-1.0, 1.0);
        let tilt = tilt.acos().to_degrees();
        tilts.push((MAX_TILT_DEG - tilt, finding("TILTED", &slot, tilt, 0.0)));
    }
    let most = param(at(a, "esc").1, "max_cells")?.v;
    volts.push((most - cells, finding("VOLTAGE", "esc", cells, most)));
    let esc = volts.split_off(4);
    for list in [mounts, volts, esc, tilts] {
        out.extend(worst(list.into_iter()));
    }

    let density = battery_density(a)?;
    if let Some(limit) = outside(density, BATTERY_REFUSED) {
        out.push(finding("BATTERY_MASS", "battery", density, limit));
    }

    let weight = p.params.body.mass_kg * G;
    let ratio = full_throttle(&p.params, air, true).thrust_n / weight;
    if ratio < MIN_THRUST {
        out.push(finding("THRUST", "motor", ratio, MIN_THRUST));
    }
    // À mi-charge. Impossible à tenir : au-delà du plein gaz.
    let hover = steady(&p.params, air, weight, 0.5).map_or(1.0, |s| s.command);
    if hover > MAX_HOVER {
        out.push(finding("HOVER", "motor", hover, MAX_HOVER));
    }
    Ok(out)
}

fn warnings(a: &Assembly, p: &Physics, air: &Air) -> Result<Vec<Finding>, CalcError> {
    let mut out = vec![];
    let mut above = |code, slot: &str, value: f64, limit: f64| {
        if value > limit {
            out.push(finding(code, slot, value, limit));
        }
    };
    // Ce que les moteurs demanderaient si rien ne limitait le courant.
    let free = full_throttle(&p.params, air, false);
    for corner in CORNERS {
        let slot = format!("motor.{corner}");
        let limit = param(at(a, &slot).1, "i_max_a")?.v;
        above("MOTOR_CURRENT", &slot, free.motor_a, limit);
    }
    above(
        "ESC_CURRENT",
        "esc",
        free.motor_a,
        param(at(a, "esc").1, "i_max_a")?.v,
    );
    let flown = full_throttle(&p.params, air, true);
    // Courant maximal rarement publié : sans lui, rien à comparer.
    if let Ok(limit) = param(at(a, "battery").1, "i_max_a") {
        above("BATTERY_CURRENT", "battery", flown.bus_a, limit.v);
    }
    let middle = [0, 1].map(|k| p.params.rotors.iter().map(|r| r.pos_m[k]).sum::<f64>() / 4.0);
    above(
        "BALANCE",
        "battery",
        middle[0].hypot(middle[1]),
        MAX_OFFSET_M,
    );
    let radius = discs(a)?.iter().map(|d| d.radius_m).fold(0.0, f64::max);
    above(
        "MACH",
        "prop",
        radius * flown.omega / air.sound_speed,
        MAX_MACH,
    );
    for (corner, d) in CORNERS.iter().zip(&p.drives) {
        let untested = f64::from(u8::from(d.fitted_on == Origin::Similarity));
        above("PROP_UNTESTED", &format!("prop.{corner}"), untested, 0.0);
    }
    let ducted = param(at(a, "frame").1, "ducted").map_or(0.0, |q| q.v);
    above("DUCTED", "frame", ducted, 0.0);

    let density = battery_density(a)?;
    if outside(density, BATTERY_REFUSED).is_none()
        && let Some(limit) = outside(density, BATTERY_ODD)
    {
        out.push(finding("BATTERY_MASS", "battery", density, limit));
    }
    // Quatre fois le même moteur ou la même hélice : une seule ligne.
    out.dedup_by(|b, a| b.code == a.code);
    Ok(out)
}

/// Essaie chaque pièce du catalogue à la place de celle en cause.
fn suggest(
    a: &Assembly,
    refusals: &[Finding],
    i: usize,
    air: &Air,
    parts: &[Part],
) -> Option<PartId> {
    let bad = &refusals[i];
    let kinds: &[Kind] = match bad.code {
        "PROPS_TOUCH" | "PROP_HITS" => &[Kind::Prop],
        "MOUNT" => &[Kind::Motor],
        "VOLTAGE" if bad.slot == "esc" => &[Kind::Esc, Kind::Battery],
        "VOLTAGE" => &[Kind::Motor, Kind::Battery],
        "THRUST" | "HOVER" => &[Kind::Motor, Kind::Prop],
        "BATTERY_MASS" => &[Kind::Battery],
        "PARTS_CROSS" if bad.slot == "battery" => &[Kind::Battery],
        _ => &[],
    };
    let id = ContentId::new("local/essai").expect("identifiant valide");
    let solves = |part: &&Part| {
        let mut sheet = a.sheet().clone();
        for p in &mut sheet.placed {
            let old = a.placed().map(|(_, o)| o).find(|o| o.id == p.part);
            if let Some(old) = old.filter(|_| p.part.kind() == part.kind) {
                seat(p, old, part);
            }
        }
        let find = |id: &PartId| {
            let own = a.placed().map(|(_, p)| p).find(|p| p.id == *id);
            own.or_else(|| parts.iter().find(|p| p.id == *id)).cloned()
        };
        let Ok(b) = Assembly::new(sheet, find) else {
            return false;
        };
        let left = physics(&b, parts, &id, 0).and_then(|p| self::refusals(&b, &p, air));
        left.is_ok_and(|left| {
            left.iter().all(|f| {
                let known = |o: &Finding| o.code == f.code && o.slot == f.slot;
                !known(bad) && refusals.iter().any(known)
            })
        })
    };
    let of = |kind: Kind| parts.iter().filter(move |p| p.kind == kind);
    let found = kinds.iter().copied().flat_map(of).find(solves);
    found.map(|p| p.id.clone())
}
