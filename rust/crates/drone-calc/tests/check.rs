mod common;

use common::Build;
use drone_calc::{Finding, Findings, check, full_throttle, seat, steady};
use drone_power::Air;
use drone_spec::{Part, PartId, Shape};

const G: f64 = 9.80665;

fn checked(b: &Build) -> Findings {
    check(&b.assembly(), &b.physics(), &Air::default(), &b.parts).unwrap()
}

fn codes(list: &[Finding]) -> Vec<&'static str> {
    list.iter().map(|f| f.code).collect()
}

/// Refusé pour cette seule raison.
fn refused(b: &Build, code: &str) -> Finding {
    let f = checked(b).refusals;
    assert_eq!(codes(&f), [code], "{f:?}");
    f[0].clone()
}

fn accepted(b: &Build) {
    let f = checked(b).refusals;
    assert!(f.is_empty(), "{f:?}");
}

fn place(b: &mut Build, slot: &str) -> usize {
    b.sheet.placed.iter().position(|p| p.slot == slot).unwrap()
}

/// Charge posée au centre de gravité, sans toucher aux hélices : elle ne change que le poids.
fn load(kg: f64) -> Build {
    let mut b = Build::generic();
    let part = b.part("payload/generic");
    part.params.get_mut("mass_kg").unwrap().v = kg;
    b
}

/// Charge pour laquelle `measure`, qui croît avec elle, atteint `target`.
fn load_for(target: f64, measure: impl Fn(&Build) -> f64) -> Build {
    let (mut lo, mut hi) = (0.01, 4.0);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if measure(&load(mid)) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    load(lo)
}

#[test]
fn generic_has_nothing_to_report() {
    let f = checked(&Build::generic());
    assert_eq!((codes(&f.refusals), codes(&f.warnings)), (vec![], vec![]));
}

/// Bas et haut d'une pièce droite.
fn span(b: &Build, slot: &str) -> [f64; 2] {
    let p = b.sheet.placed.iter().find(|p| p.slot == slot).unwrap();
    let part = b.parts.iter().find(|q| q.id == p.part).unwrap();
    let Shape::Box { size_m } = part.shape else {
        panic!("{slot} : boîte attendue")
    };
    [-0.5, 0.5].map(|side| p.pos_m[2] + side * size_m[2])
}

#[test]
fn two_parts_never_share_a_place() {
    let sink = |slot: &str, m: f64| {
        let mut b = Build::generic();
        // La batterie est livrée 1 mm au-dessus du châssis.
        let i = place(&mut b, slot);
        b.sheet.placed[i].pos_m[2] -= m;
        b
    };
    accepted(&sink("battery", 0.0029));
    let f = refused(&sink("battery", 0.0031), "PARTS_CROSS");
    assert_eq!((&*f.slot, f.limit), ("battery", 0.002));
    assert!((f.value - 0.0021).abs() < 1e-9, "{f:?}");
    // Électronique l'une dans l'autre ; dans le châssis, elle est chez elle.
    assert_eq!(refused(&sink("fc", 0.006), "PARTS_CROSS").slot, "fc");
}

/// Une batterie plus haute monte ; sous le châssis, elle descend.
#[test]
fn a_battery_stays_on_its_side_of_the_frame() {
    for side in [1.0, -1.0] {
        let mut b = Build::generic();
        let i = place(&mut b, "battery");
        b.sheet.placed[i].pos_m[2] *= side;
        let start = b.sheet.placed[i].clone();
        let old = b.part("battery/generic").clone();
        let mut new = old.clone();
        new.id = PartId::new("battery/haute").unwrap();
        new.shape = Shape::Box {
            size_m: [0.075, 0.036, 0.062],
        };
        b.parts.push(new.clone());
        let contact = |b: &Build| span(b, "battery")[usize::from(side < 0.0)];
        let before = contact(&b);
        seat(&mut b.sheet.placed[i], &old, &new);
        assert!((contact(&b) - before).abs() < 1e-9, "{side}");
        seat(&mut b.sheet.placed[i], &new, &old);
        assert_eq!(b.sheet.placed[i], start);
    }
}

#[test]
fn trapped_builds() {
    // Hélices de 156 mm d'entraxe.
    let mut b = Build::generic();
    b.set("prop/generic", "diameter_m", 0.158);
    b.part("prop/generic").shape = Shape::Cylinder {
        radius_m: 0.079,
        height_m: 0.008,
    };
    // Batterie et charge relevées : l'hélice passe dessous.
    for p in &mut b.sheet.placed {
        if ["battery", "payload"].contains(&p.slot.as_str()) {
            p.pos_m[2] += 0.02;
        }
    }
    let f = refused(&b, "PROPS_TOUCH");
    assert!((f.value + 0.002).abs() < 1e-9 && f.limit == 0.0, "{f:?}");
    b.set("prop/generic", "diameter_m", 0.1559);
    b.part("prop/generic").shape = Shape::Cylinder {
        radius_m: 0.07795,
        height_m: 0.008,
    };
    accepted(&b);

    // Hélices descendues dans un corps de châssis très large.
    let mut b = Build::generic();
    b.part("frame/generic-arms").shape = Shape::Box {
        size_m: [0.16, 0.16, 0.03],
    };
    for p in b
        .sheet
        .placed
        .iter_mut()
        .filter(|p| p.slot.starts_with("prop."))
    {
        p.pos_m[2] = 0.012;
    }
    let f = refused(&b, "PROP_HITS");
    assert!(f.slot.starts_with("prop."), "{f:?}");

    for mount in [12.0, 19.0] {
        let mut b = Build::generic();
        b.set("motor/generic", "mount_mm", mount);
        let f = refused(&b, "MOUNT");
        assert_eq!((f.value, f.limit), (mount, 16.0));
    }

    for id in ["motor/generic", "esc/generic"] {
        let mut b = Build::generic();
        b.set(id, "max_cells", 4.0);
        let f = refused(&b, "VOLTAGE");
        assert_eq!((f.value, f.limit), (6.0, 4.0));
    }

    let mut b = Build::generic();
    let i = place(&mut b, "motor.front_left");
    b.sheet.placed[i].rot_deg = [0.0, 5.0, 0.0];
    assert_eq!(refused(&b, "TILTED").slot, "motor.front_left");
    // Tourner sur son axe ne penche pas.
    b.sheet.placed[i].rot_deg = [0.0, 0.0, 45.0];
    accepted(&b);

    // 6 éléments de 1,3 Ah.
    for (per, ok) in [(16.0, false), (17.1, true), (44.9, true), (46.0, false)] {
        let mut b = Build::generic();
        let kg = per * 6.0 * 1.3 / 1000.0;
        b.part("battery/generic")
            .params
            .get_mut("mass_kg")
            .unwrap()
            .v = kg;
        if ok {
            accepted(&b);
            assert_eq!(codes(&checked(&b).warnings), ["BATTERY_MASS"]);
        } else {
            assert!((refused(&b, "BATTERY_MASS").value - per).abs() < 1e-9);
        }
    }
}

/// Un drone lourd dépasse d'abord 70 % des gaz : pour isoler la poussée, l'ESC limite le
/// courant, ce qui réduit le plein gaz sans changer le stationnaire.
#[test]
fn thrust_limit() {
    let ratio = |b: &Build| {
        let p = b.physics().params;
        full_throttle(&p, &Air::default(), true).thrust_n / (G * p.body.mass_kg)
    };
    let with = |target: f64| {
        let (mut lo, mut hi) = (1.0, 45.0);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            let mut b = Build::generic();
            b.set("esc/generic", "i_max_a", mid);
            if ratio(&b) < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let mut b = Build::generic();
        b.set("esc/generic", "i_max_a", hi);
        b
    };
    let f = refused(&with(1.49), "THRUST");
    assert!((f.value - 1.49).abs() < 1e-6 && f.limit == 1.5, "{f:?}");
    accepted(&with(1.5));
}

#[test]
fn hover_limit() {
    let command = |b: &Build| {
        let p = b.physics().params;
        let weight = G * p.body.mass_kg;
        steady(&p, &Air::default(), weight, 0.5).map_or(1.0, |s| s.command)
    };
    let f = refused(&load_for(0.71, command), "HOVER");
    assert!((f.value - 0.71).abs() < 1e-6 && f.limit == 0.7, "{f:?}");
    accepted(&load_for(0.70, command));
}

#[test]
fn warnings_do_not_refuse() {
    let warned = |b: &Build, code: &str| {
        let f = checked(b);
        assert!(f.refusals.is_empty(), "{:?}", f.refusals);
        assert_eq!(codes(&f.warnings), [code], "{:?}", f.warnings);
        f.warnings[0].clone()
    };
    // Centre de gravité à 11 mm du milieu des moteurs, puis à 9.
    let shifted = |to: f64| {
        let mut b = Build::generic();
        let p = b.physics().params;
        let kg = b.part("payload/generic").params["mass_kg"].v;
        let i = place(&mut b, "payload");
        // `frame_origin_m` : origine du châssis vue du centre de gravité.
        let now = -p.body.frame_origin_m[0];
        b.sheet.placed[i].pos_m[0] -= (to + now) * p.body.mass_kg / kg;
        // Au-dessus de la batterie, qu'elle traverserait.
        b.sheet.placed[i].pos_m[2] += 0.03;
        b
    };
    let f = warned(&shifted(0.011), "BALANCE");
    assert!((f.value - 0.011).abs() < 1e-6, "{f:?}");
    assert!(checked(&shifted(0.009)).warnings.is_empty());

    // Un son plus lent : même drone, bout de pale à Mach 0,71 puis 0,69.
    let b = Build::generic();
    let p = b.physics();
    let tip = 0.0635 * full_throttle(&p.params, &Air::default(), true).omega;
    for (mach, expected) in [(0.71, vec!["MACH"]), (0.69, vec![])] {
        let air = Air {
            sound_speed: tip / mach,
            ..Air::default()
        };
        let f = check(&b.assembly(), &p, &air, &b.parts).unwrap();
        assert_eq!((codes(&f.refusals), codes(&f.warnings)), (vec![], expected));
    }

    let mut b = Build::generic();
    let mut near = b.part("prop/generic").clone();
    near.id = PartId::new("prop/near").unwrap();
    b.parts.push(near);
    for p in b
        .sheet
        .placed
        .iter_mut()
        .filter(|p| p.slot.starts_with("prop."))
    {
        p.part = PartId::new("prop/near").unwrap();
    }
    warned(&b, "PROP_UNTESTED");

    let mut b = Build::generic();
    b.set("frame/generic-arms", "ducted", 1.0);
    warned(&b, "DUCTED");

    for (id, code) in [
        ("motor/generic", "MOTOR_CURRENT"),
        ("esc/generic", "ESC_CURRENT"),
    ] {
        let mut b = Build::generic();
        b.set(id, "i_max_a", 25.0);
        let f = warned(&b, code);
        assert!(f.value > f.limit && f.limit == 25.0, "{f:?}");
    }
    let mut b = Build::generic();
    b.set("battery/generic", "i_max_a", 80.0);
    warned(&b, "BATTERY_CURRENT");
}

#[test]
fn suggestion_works() {
    let mut b = Build::generic();
    let twin = |b: &mut Build, of: &str, id: &str, change: (&str, f64)| {
        let mut p: Part = b.part(of).clone();
        p.id = PartId::new(id).unwrap();
        p.params.get_mut(change.0).unwrap().v = change.1;
        b.parts.push(p);
    };
    // Une mauvaise solution, puis la bonne.
    twin(&mut b, "motor/generic", "motor/five", ("max_cells", 5.0));
    twin(&mut b, "motor/generic", "motor/six", ("max_cells", 6.0));
    b.set("motor/generic", "max_cells", 4.0);
    let f = refused(&b, "VOLTAGE");
    assert_eq!(f.suggest, Some(PartId::new("motor/six").unwrap()));
    for p in b
        .sheet
        .placed
        .iter_mut()
        .filter(|p| p.slot.starts_with("motor."))
    {
        p.part = f.suggest.clone().unwrap();
    }
    accepted(&b);

    // Rien au catalogue : aucune pièce proposée.
    let mut b = Build::generic();
    b.set("motor/generic", "max_cells", 4.0);
    assert_eq!(refused(&b, "VOLTAGE").suggest, None);
}
