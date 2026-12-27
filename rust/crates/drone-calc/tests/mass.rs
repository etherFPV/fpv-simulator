use drone_calc::{MassProps, Piece, balance, boxes, mass, misc, part_mass};
use drone_spec::{Assembly, CORNERS, Part, PartId, Placed, Shape, Sheet, Src, Value};

const BOX: Shape = Shape::Box {
    size_m: [0.075, 0.035, 0.030],
};

fn piece(mass_kg: f64, shape: Shape, pos_m: [f64; 3], rot_deg: [f64; 3]) -> Piece {
    Piece {
        mass_kg,
        shape,
        pos_m,
        rot_deg,
    }
}

fn close(got: f64, expected: f64) {
    let gap = (got - expected).abs() / expected.abs();
    assert!(gap < 1e-9, "{got} au lieu de {expected}");
}

#[test]
fn box_inertia() {
    let (_, i) = balance(&[piece(0.2, BOX, [0.0; 3], [0.0; 3])]);
    close(i[0][0], 4.25e-4 / 12.0);
    close(i[1][1], 1.305e-3 / 12.0);
    close(i[2][2], 1.37e-3 / 12.0);
    assert_eq!((i[0][1], i[0][2], i[1][2]), (0.0, 0.0, 0.0));

    // Cylindre d'axe z : m·r²/2 autour de z, m·(3r² + h²)/12 autour de x.
    let can = Shape::Cylinder {
        radius_m: 0.014,
        height_m: 0.02,
    };
    let (_, i) = balance(&[piece(0.03, can, [0.0; 3], [0.0; 3])]);
    close(i[2][2], 2.94e-6);
    close(i[0][0], 2.47e-6);
    // Couché, son axe suit x.
    let (_, i) = balance(&[piece(0.03, can, [0.0; 3], [0.0, 90.0, 0.0])]);
    close(i[0][0], 2.94e-6);

    // Deux masses de 0,2 kg à ±0,1 m selon x et ±0,05 m selon z, autour d'un point décalé.
    let two = [1.0, -1.0].map(|s| piece(0.2, BOX, [0.3 + 0.1 * s, 0.0, 0.05 * s], [0.0; 3]));
    let (cg, i) = balance(&two);
    close(cg[0], 0.3);
    close(i[0][0], 2.0 * 4.25e-4 / 12.0 + 0.4 * 0.0025);
    close(i[1][1], 2.0 * 1.305e-3 / 12.0 + 0.4 * 0.0125);
    close(i[2][2], 2.0 * 1.37e-3 / 12.0 + 0.4 * 0.01);
    close(i[0][2], -0.4 * 0.005);
}

#[test]
fn rotated_part() {
    let turned = |deg| balance(&[piece(0.2, BOX, [0.0; 3], [0.0, 0.0, deg])]).1;
    let (straight, quarter, eighth) = (turned(0.0), turned(90.0), turned(45.0));
    close(quarter[0][0], straight[1][1]);
    close(quarter[1][1], straight[0][0]);
    // Le grand côté va alors vers x et y positifs : produit d'inertie négatif.
    close(eighth[0][1], (straight[0][0] - straight[1][1]) / 2.0);
    close(eighth[2][2], straight[2][2]);
    // Piqué positif : le nez descend. Roulis positif : le côté gauche monte.
    let nose = balance(&[piece(0.2, BOX, [0.0; 3], [0.0, 45.0, 0.0])]).1;
    close(nose[0][2], (straight[2][2] - straight[0][0]) / 2.0);
    let left = balance(&[piece(0.2, BOX, [0.0; 3], [45.0, 0.0, 0.0])]).1;
    close(left[1][2], (straight[1][1] - straight[2][2]) / 2.0);
}

/// Pièce de `grams` grammes, ou sans masse.
fn part(id: &str, grams: Option<f64>, src: &str, more: &str) -> Part {
    let kind = id.split('/').next().unwrap();
    let mass = grams.map_or(String::new(), |g| {
        let kg = g / 1000.0;
        format!("mass_kg = {{ v = {kg}, src = \"{src}\", sigma = 0.02, ref = \"s\" }}\n")
    });
    let shape = match kind {
        "prop" => "kind = \"cylinder\"\nradius_m = 0.0635\nheight_m = 0.008",
        "frame" => "kind = \"box\"\nsize_m = [0.16, 0.04, 0.03]",
        "camera" => "kind = \"box\"\nsize_m = [0.02, 0.02, 0.02]",
        _ => "kind = \"box\"\nsize_m = [0.03, 0.03, 0.01]",
    };
    Part::from_toml(&format!(
        "schema = 1\nid = \"{id}\"\nkind = \"{kind}\"\n[params]\n{mass}{more}\n[shape]\n{shape}\n\
         [sources.s]\nurl = \"u\"\ndate = \"d\"\nlicense = \"l\"\n"
    ))
    .unwrap()
}

/// Pièces de 400 g en tout, batterie de 150 g comprise.
fn catalog(id: &PartId) -> Option<Part> {
    let grams = match id.as_str() {
        "frame/a" => 85.0,
        "motor/a" => 30.0,
        "motor/heavy" => 32.0,
        "prop/a" => 4.0,
        "battery/a" => 150.0,
        "battery/big" => 200.0,
        "esc/a" => 12.0,
        "fc/a" => 7.0,
        "camera/a" => 10.0,
        _ => return None,
    };
    Some(part(id.as_str(), Some(grams), "publie_mesure", ""))
}

fn sheet(published_kg: Option<f64>) -> Sheet {
    let place = |slot: String, pos_m| Placed {
        part: PartId::new(&format!("{}/a", slot.split('.').next().unwrap())).unwrap(),
        slot,
        pos_m,
        rot_deg: [0.0; 3],
    };
    let mut placed: Vec<_> = [
        ("frame", [0.0, 0.0, 0.0]),
        ("battery", [0.0, 0.0, 0.03]),
        ("esc", [0.0, 0.0, 0.005]),
        ("fc", [0.0, 0.0, 0.01]),
        ("camera", [0.08, 0.0, 0.01]),
    ]
    .into_iter()
    .map(|(slot, pos)| place(slot.into(), pos))
    .collect();
    for corner in CORNERS {
        let x = if corner.starts_with("front") {
            0.08
        } else {
            -0.08
        };
        let y = if corner.ends_with("left") {
            0.08
        } else {
            -0.08
        };
        placed.push(place(format!("motor.{corner}"), [x, y, 0.01]));
        placed.push(place(format!("prop.{corner}"), [x, y, 0.03]));
    }
    Sheet {
        schema: 1,
        name: "Essai".into(),
        from: None,
        placed,
        published_mass: published_kg.map(|v| Value {
            v,
            src: Src::Fabricant,
            sigma: 0.01,
            source: Some("s".into()),
        }),
        misc: None,
        yaw_motors_reversed: false,
    }
}

#[test]
fn battery_mass_rule() {
    let battery = |src: &str| {
        let more = format!(
            "cells = {{ v = 6, src = \"fabricant\", sigma = 0, ref = \"s\" }}\n\
             capacity_ah = {{ v = 1.3, src = \"{src}\", sigma = 0.05, ref = \"s\" }}"
        );
        part_mass(&part("battery/a", None, "", &more)).unwrap()
    };
    let m = battery("fabricant");
    assert!((m.v - 0.19438).abs() < 1e-9, "{}", m.v);
    assert_eq!((m.src, m.sigma), (Src::Calcule, 0.15));
    assert_eq!(battery("suppose").src, Src::Suppose);
    // Aucune règle pour les autres pièces : refus, jamais zéro.
    let e = part_mass(&part("esc/a", None, "", "")).unwrap_err();
    assert!(e.to_string().contains("esc/a"), "{e}");
}

/// Fiche dont « câbles et divers » est calculé, comme à la création.
fn created(published_kg: f64) -> Sheet {
    let mut s = sheet(Some(published_kg));
    s.misc = misc(&Assembly::new(s.clone(), catalog).unwrap()).unwrap();
    s
}

fn swap(s: &mut Sheet, kind: &str, part: &str) {
    for p in s.placed.iter_mut().filter(|p| p.slot.starts_with(kind)) {
        p.part = PartId::new(part).unwrap();
    }
}

fn weigh(s: &Sheet) -> MassProps {
    mass(&Assembly::new(s.clone(), catalog).unwrap()).unwrap()
}

#[test]
fn misc_survives_a_swap() {
    let mut s = created(0.436);
    let before = weigh(&s);
    assert!((before.misc.unwrap().v - 0.036).abs() < 1e-12);
    close(before.mass.v, 0.436);
    assert_eq!(before.mass.src, Src::Suppose);
    // Les 36 g suivent le châssis, plus bas que le reste : ils comptent dans l'équilibre.
    let bare = weigh(&sheet(None));
    close(before.cg_m[2], bare.cg_m[2] * 0.400 / 0.436);

    swap(&mut s, "motor.", "motor/heavy");
    close(weigh(&s).mass.v, 0.444);
}

/// Total publié à 1 % près : les pièces et « divers » sont liés, leurs erreurs se compensent.
#[test]
fn misc_error_is_tied_to_the_parts() {
    let mut s = created(0.700);
    let new = weigh(&s);
    close(new.mass.v, 0.700);
    close(new.mass.sigma, 0.01);
    close(new.inertia_sigma, 0.3_f64.hypot(0.01));
    // « Divers » seul : 7 g d'erreur du total, et celle de chaque pièce, 2 %.
    let terms = [85.0, 120.0, 16.0, 150.0, 12.0, 7.0, 10.0];
    let parts: f64 = terms.iter().map(|g| (g * 0.02_f64).powi(2)).sum();
    let misc = new.misc.unwrap();
    close(misc.sigma * misc.v, (49.0 + parts).sqrt() / 1000.0);

    // Autre batterie, 200 g au lieu de 150 : « divers » ne change pas ; le total prend
    // l'erreur de l'ancienne, 3 g, et celle de la nouvelle, 4 g, rien d'autre.
    swap(&mut s, "battery", "battery/big");
    let swapped = weigh(&s);
    assert_eq!(swapped.misc, new.misc);
    close(swapped.mass.v, 0.750);
    close(
        swapped.mass.sigma * 0.750,
        (49.0_f64 + 9.0 + 16.0).sqrt() / 1000.0,
    );
    // L'ancienne remise : comme au départ.
    swap(&mut s, "battery", "battery/a");
    assert_eq!(weigh(&s), new);
}

#[test]
fn negative_misc() {
    let a = Assembly::new(sheet(Some(0.390)), catalog).unwrap();
    let e = misc(&a).unwrap_err().to_string();
    assert!(e.contains("0.3900") && e.contains("0.4000"), "{e}");
    // Que des masses publiées et mesurées : l'inertie reste un calcul.
    let m = mass(&Assembly::new(sheet(None), catalog).unwrap()).unwrap();
    assert_eq!((m.mass.src, m.inertia_src), (Src::Calcule, Src::Calcule));
    // Quatre moteurs identiques : leurs erreurs s'ajoutent.
    let terms = [85.0, 120.0, 16.0, 150.0, 12.0, 7.0, 10.0];
    let error = terms
        .iter()
        .map(|g| (g * 0.02_f64).powi(2))
        .sum::<f64>()
        .sqrt();
    close(m.mass.sigma, error / 400.0);
    close(m.inertia_sigma, 0.3_f64.hypot(m.mass.sigma));
}

#[test]
fn boxes_cover_what_sticks_out() {
    let mut s = sheet(None);
    // Batterie en travers : sa boîte aussi. L'ESC, dans le châssis, n'en a pas.
    let battery = s.placed.iter_mut().find(|p| p.slot == "battery").unwrap();
    battery.rot_deg = [0.0, 90.0, 0.0];
    let a = Assembly::new(s, catalog).unwrap();
    let cg = mass(&a).unwrap().cg_m;
    let all = boxes(&a, cg);
    // Châssis, batterie, caméra, quatre moteurs. FC et ESC restent dedans.
    assert_eq!(all.len(), 7, "{all:?}");
    let battery = all
        .iter()
        .find(|b| (b.pos_m[2] + cg[2] - 0.03).abs() < 1e-12);
    let half = battery.unwrap().half_m;
    for (got, expected) in half.into_iter().zip([0.005, 0.015, 0.015]) {
        close(got, expected);
    }
}
