use drone_shape::{Piece, pieces};
use drone_spec::{Assembly, CORNERS, Kind, Part, PartId, Placed, Shape, Sheet, Value};
use hangar_core::catalog::{Catalog, model};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use std::collections::HashMap;
use std::path::Path;

fn catalog() -> Catalog {
    Catalog::load(Path::new("/dossier/absent")).unwrap()
}

/// Modèle livré, pièces changées par `edit`.
fn build(sheet: Sheet, edit: impl Fn(&mut Part)) -> Assembly {
    let all = catalog();
    let find = |id: &_| {
        let mut part = all.find(id)?;
        edit(&mut part);
        Some(part)
    };
    Assembly::new(sheet, find).unwrap()
}

fn set(part: &mut Part, name: &str, v: f64) {
    let known: Value = part.params["mass_kg"].clone();
    part.params.insert(name.into(), Value { v, ..known });
}

fn five_inch() -> Sheet {
    model("generic-5in").unwrap()
}

/// Bras avant écartés, caméra levée, corps décalé, moteurs inversés.
fn dead_cat() -> Sheet {
    let mut sheet = five_inch();
    sheet.yaw_motors_reversed = true;
    for p in &mut sheet.placed {
        let kind = p.slot.split('.').next().unwrap();
        if matches!(kind, "motor" | "prop") {
            let [x, y] = if p.slot.contains("front") {
                [0.060, 0.098]
            } else {
                [-0.082, 0.072]
            };
            (p.pos_m[0], p.pos_m[1]) = (x, y * p.pos_m[1].signum());
            if p.slot == "prop.front_left" {
                p.rot_deg[0] = -10.0;
            }
        }
        match kind {
            "camera" => p.rot_deg = [0.0, -40.0, 0.0],
            "battery" => p.rot_deg = [10.0, 20.0, 30.0],
            "frame" => p.pos_m = [0.002, 0.001, -0.001],
            _ => {}
        }
    }
    sheet
}

/// Ancien châssis, sans bras.
fn no_arms() -> Sheet {
    let mut sheet = five_inch();
    let frame = sheet.placed.iter_mut().find(|p| p.slot == "frame");
    frame.unwrap().part = PartId::new("frame/generic").unwrap();
    sheet
}

fn drones() -> [Assembly; 3] {
    let two = |part: &mut Part| {
        if part.kind == Kind::Prop {
            set(part, "blades", 2.0);
        }
    };
    [
        build(no_arms(), |_| ()),
        build(five_inch(), |_| ()),
        build(dead_cat(), two),
    ]
}

/// Points de la pièce dans son propre repère, comme dans sa fiche.
fn local<'a>(at: &Placed, all: impl Iterator<Item = &'a Piece>) -> Vec<[f64; 3]> {
    let [(sx, cx), (sy, cy), (sz, cz)] = at.rot_deg.map(|d| d.to_radians().sin_cos());
    let points = all.flat_map(|p| &p.points_m);
    let back = |p: &[f32; 3]| {
        let [x, y, z] = std::array::from_fn(|k| f64::from(p[k]) - at.pos_m[k]);
        let (x, y) = (cz * x + sz * y, cz * y - sz * x);
        let (x, z) = (cy * x - sy * z, cy * z + sy * x);
        [x, cx * y + sx * z, cx * z - sx * y]
    };
    points.map(back).collect()
}

fn half(shape: Shape) -> [f64; 3] {
    match shape {
        Shape::Box { size_m } => size_m.map(|s| s / 2.0),
        Shape::Cylinder { radius_m, height_m } => [radius_m, radius_m, height_m / 2.0],
    }
}

/// Les points remplissent la forme de la fiche, au dixième de micron.
fn check_size(a: &Assembly, all: &[Piece]) {
    for (at, part) in a.placed() {
        let own = all.iter().filter(|p| p.slot == at.slot && !p.uncounted);
        let points = local(at, own);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-7 * (1.0 + 10.0 * b.abs());
        let reach = |f: &dyn Fn(&[f64; 3]) -> f64| points.iter().map(f).fold(f64::MIN, f64::max);
        let mut size = half(part.shape);
        if matches!(part.kind, Kind::Prop | Kind::Motor) {
            size[0] = size[0].min(size[1]);
            if part.kind == Kind::Prop {
                size[0] = part.params["diameter_m"].v / 2.0;
            }
            let round = reach(&|p| p[0].hypot(p[1]));
            assert!(near(round, size[0]), "{} : rayon {round}", at.slot);
        } else {
            for k in 0..2 {
                let ends = [reach(&|p| p[k]), reach(&|p| -p[k])];
                assert!(
                    ends.iter().all(|e| near(*e, size[k])),
                    "{} {ends:?}",
                    at.slot
                );
            }
        }
        let ends = [reach(&|p| p[2]), reach(&|p| -p[2])];
        assert!(
            ends.iter().all(|e| near(*e, size[2])),
            "{} {ends:?}",
            at.slot
        );
    }
}

/// Chaque arête sert autant dans un sens que dans l'autre, et chaque volume séparé est positif :
/// triangles dans le sens direct, vus du dehors.
fn check_closed(p: &Piece) {
    assert_eq!(p.roles.len(), p.triangles.len());
    let mut edges = HashMap::<_, i32>::new();
    // Premier point de chaque volume.
    let mut first: Vec<usize> = (0..p.points_m.len()).collect();
    fn root(first: &mut [usize], mut i: usize) -> usize {
        while first[i] != i {
            first[i] = first[first[i]];
            i = first[i];
        }
        i
    }
    for t in &p.triangles {
        for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((i, j)).or_default() += 1;
            *edges.entry((j, i)).or_default() -= 1;
            let [i, j] = [i, j].map(|v| root(&mut first, v as usize));
            first[i] = j;
        }
    }
    assert!(edges.values().all(|n| *n == 0), "{} ouvert", p.slot);
    let mut volumes = HashMap::<_, f64>::new();
    for t in &p.triangles {
        let base = root(&mut first, t[0] as usize);
        let [a, b, c]: [[f64; 3]; 3] = t.map(|i| {
            let (q, o) = (p.points_m[i as usize], p.points_m[base]);
            std::array::from_fn(|k| f64::from(q[k]) - f64::from(o[k]))
        });
        *volumes.entry(base).or_default() += a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
    }
    assert!(volumes.values().all(|v| *v > 0.0), "{} retourné", p.slot);
}

#[test]
fn same_size_as_the_sheets() {
    for a in drones() {
        check_size(&a, &pieces(&a));
    }
}

#[test]
fn closed_and_facing_out() {
    for a in drones() {
        pieces(&a).iter().for_each(check_closed);
    }
}

/// Châssis sans bras : corps seul. Sinon, la barre et la platine du calcul, à leur place.
#[test]
fn arms_are_those_of_the_flight() {
    let [plain, x, cat] = drones();
    let count = |a: &Assembly| {
        let all = pieces(a);
        all.iter().filter(|p| p.slot.starts_with("arm.")).count()
    };
    assert_eq!([count(&plain), count(&x), count(&cat)], [0, 4, 4]);
    for a in [x, cat] {
        let all = pieces(&a);
        for (corner, arm) in CORNERS.into_iter().zip(drone_calc::arms(&a).unwrap()) {
            let slot = format!("arm.{corner}");
            let own = all.iter().find(|p| p.slot == slot).unwrap();
            let (Shape::Box { size_m }, Shape::Cylinder { radius_m, height_m }) =
                (arm.bar.shape, arm.plate.shape)
            else {
                panic!("formes du calcul")
            };
            let near =
                |a: f64, b: f64| assert!((a - b).abs() < 1e-7, "{slot} : {a} au lieu de {b}");
            let (s, c) = arm.bar.rot_deg[2].to_radians().sin_cos();
            // Depuis l'attache : le début de la barre du calcul.
            let seen = own.points_m.iter().map(|p| {
                let [x, y, z] = std::array::from_fn(|k| f64::from(p[k]) - arm.bar.pos_m[k]);
                [c * x + s * y + size_m[0] / 2.0, c * y - s * x, z]
            });
            let seen: Vec<_> = seen.collect();
            let most = |f: &dyn Fn(&[f64; 3]) -> f64| seen.iter().map(f).fold(f64::MIN, f64::max);
            let gap = [0, 1].map(|k| arm.plate.pos_m[k] - arm.bar.pos_m[k]);
            let length = gap[0].hypot(gap[1]) + size_m[0] / 2.0;
            near(most(&|p| p[0]), length + radius_m);
            // Le pied s'arrondit autour de sa vis, dans la matière du corps.
            near(most(&|p| -p[0]), size_m[1] / 2.0);
            let bar = |p: &[f64; 3]| {
                if p[0] < length - radius_m {
                    p[1].abs()
                } else {
                    0.0
                }
            };
            near(most(&bar), size_m[1] / 2.0);
            near(most(&|p| p[2].abs()), height_m / 2.0);
            near(most(&|p| -p[2]), size_m[2] / 2.0);
        }
    }
}

/// Moteur trop près de l'attache : ni le calcul ni le dessin n'ont de bras.
#[test]
fn no_arm_where_the_flight_has_none() {
    // Sur la platine, plus près du centre que l'attache, puis possible.
    for (half, count) in [(0.020, 0), (0.010, 0), (0.040, 4)] {
        let mut sheet = five_inch();
        for p in &mut sheet.placed {
            if p.slot.contains('.') {
                for v in &mut p.pos_m[..2] {
                    *v = half * v.signum();
                }
            }
        }
        let a = build(sheet, |_| ());
        let all = pieces(&a);
        let arms = all.iter().filter(|p| p.slot.starts_with("arm.")).count();
        let flown = drone_calc::arms(&a).map_or(0, |all| all.len());
        assert_eq!((arms, flown), (count, count), "{half}");
    }
}

/// Même sens de rotation que le calcul, et bord d'attaque en haut.
#[test]
fn blades_push_up() {
    let all = catalog();
    let id = content_id::ContentId::new("local/essai").unwrap();
    for sheet in [five_inch(), dead_cat()] {
        let a = build(sheet, |_| ());
        let spins = drone_calc::physics(&a, &all.parts(), &id, 1)
            .unwrap()
            .params;
        let drawn = pieces(&a);
        for (corner, rotor) in CORNERS.into_iter().zip(&spins.rotors) {
            let slot = format!("prop.{corner}");
            let (at, _) = a.placed().find(|(p, _)| p.slot == slot).unwrap();
            let points = local(at, drawn.iter().filter(|p| p.slot == slot));
            // Première pale, le long de x : le côté où elle va est le plus haut.
            let blade = points.iter().filter(|q| q[0] > 0.03 && q[0] < 0.05);
            let lean: f64 = blade.map(|q| q[1] * q[2]).sum();
            assert!(lean * rotor.spin > 0.0, "{corner}");
            let piece = drawn.iter().find(|p| p.slot == slot).unwrap();
            let spin = piece.spin.unwrap();
            assert_eq!(spin.direct, rotor.spin > 0.0, "{corner}");
            assert_eq!(spin.center_m, at.pos_m.map(|v| v as f32));
            // L'axe d'une hélice penchée de 10° vers la gauche.
            let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 1e-7;
            let (sin, cos) = at.rot_deg[0].to_radians().sin_cos();
            assert!(near(spin.axis[1], -sin) && near(spin.axis[2], cos));
        }
    }
}

/// Le 5 pouces du jeu garde tous ses détails, et reste léger.
#[test]
fn nothing_lost_on_the_shipped_drone() {
    let [_, x, _] = drones();
    let mut all = HashMap::<_, usize>::new();
    for p in pieces(&x) {
        *all.entry(p.slot).or_default() += p.triangles.len();
    }
    let of = |slot: &str| all[slot];
    assert_eq!(
        [of("frame"), of("arm.rear_left"), of("motor.rear_left")],
        [1120, 396, 980]
    );
    assert_eq!(all.values().sum::<usize>(), 10_592);
}

/// L'axe et le support ne sont pas dans les fiches ; tout le reste y est.
#[test]
fn uncounted_pieces_are_marked() {
    let [_, x, _] = drones();
    let all = pieces(&x);
    let marked = all.iter().filter(|p| p.uncounted).map(|p| p.slot.as_str());
    let mut expected: Vec<_> = CORNERS.map(|c| format!("motor.{c}")).into();
    expected.push("payload".into());
    let mut marked: Vec<_> = marked.collect();
    marked.sort();
    expected.sort();
    assert_eq!(marked, expected);
}

/// Toute mesure permise par une fiche se dessine : bonne taille, volumes fermés, aucune panne.
#[test]
fn strange_sheets_still_draw() {
    let mut rng = ChaCha8Rng::seed_from_u64(7);
    let mut pick = |low: f64, high: f64| {
        let q = f64::from(rng.next_u32()) / f64::from(u32::MAX);
        low * (high / low).powf(q)
    };
    for round in 0..300 {
        let mut sheet = five_inch();
        // Une hélice reste au-dessus de son moteur : `Assembly` l'exige.
        let grown = [0; 3].map(|_| pick(0.2, 3.0));
        for p in &mut sheet.placed {
            let own = p.slot.contains('.');
            p.pos_m =
                std::array::from_fn(|k| p.pos_m[k] * if own { grown[k] } else { pick(0.2, 3.0) });
        }
        let sizes: Vec<_> = (0..64).map(|_| pick(1e-3, 0.4)).collect();
        let edit = |part: &mut Part| {
            let rank = 5 * part.kind as usize;
            part.shape = if round % 3 == 0 {
                Shape::Cylinder {
                    radius_m: sizes[rank],
                    height_m: sizes[rank + 1],
                }
            } else {
                Shape::Box {
                    size_m: [sizes[rank], sizes[rank + 1], sizes[rank + 2]],
                }
            };
            match part.kind {
                Kind::Prop => {
                    set(part, "diameter_m", 0.01 + sizes[rank + 3]);
                    set(part, "pitch_m", sizes[rank + 4]);
                    set(part, "blades", f64::from(2 + round % 7));
                }
                Kind::Frame => {
                    set(part, "arm_width_m", sizes[50] / 4.0);
                    set(part, "arm_thickness_m", sizes[51] / 8.0);
                    set(part, "arm_plate_radius_m", sizes[52] / 4.0);
                    set(part, "arm_root_x_m", sizes[53] / 4.0);
                    set(part, "arm_root_y_m", sizes[54] / 4.0);
                    set(part, "mount_mm", 1.0 + sizes[55] * 200.0);
                }
                _ => {}
            }
        };
        let a = build(sheet, edit);
        let all = pieces(&a);
        assert!(
            all.iter()
                .flat_map(|p| p.points_m.as_flattened())
                .all(|v| v.is_finite())
        );
        check_size(&a, &all);
        all.iter().for_each(check_closed);
    }
}
