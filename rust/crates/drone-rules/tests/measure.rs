//! Une trajectoire fabriquée par mesure, dont la valeur est connue à l'avance.
mod common;
use common::*;
use drone_course::Gate;
use drone_rules::*;
use glam::{DQuat, DVec3, dvec3};

const EPS: f64 = 1e-6;

const ZONES: &str = r#"
[[zone]]
id = "bulle"
shape = "sphere"
center_m = [0.0, 10.0, 2.0]
radius_m = 1.0
[[zone]]
id = "boite"
shape = "box"
center_m = [0.0, 0.0, 5.0]
half_m = [1.0, 2.0, 0.5]
"#;

/// Une leçon d'une étape, réussie dès que `condition` est vraie.
fn until(condition: &str, gates: Vec<Gate>) -> Flying {
    let mut f = teach(
        &lesson_text(&format!("{ZONES}{}", step_text(condition, ""))),
        gates,
    );
    f.take_off();
    assert_eq!(f.told, [(AIRBORNE, LessonEvent::Step { index: 0 })]);
    f
}

/// Réussie au dernier pas de `path`, ni avant, ni jamais.
fn succeeds(condition: &str, gates: Vec<Gate>, path: &impl Fn(&mut Flying)) -> bool {
    let mut f = until(condition, gates);
    path(&mut f);
    match f.ends()[..] {
        [] => false,
        [(at, Outcome::Success, None)] => at == f.steps,
        ref other => panic!("{condition} : {other:?}"),
    }
}

/// Vraie à aucun moment de `path`.
fn never(condition: &str, path: impl Fn(&mut Flying)) -> bool {
    let mut f = until(condition, vec![]);
    path(&mut f);
    f.ends().is_empty()
}

/// À la fin de `path`, la mesure vaut `value` à 1e-6 près.
fn worth(measure: &str, value: f64, gates: &[Gate], path: impl Fn(&mut Flying)) {
    let between = |min: f64, max: f64| {
        let condition = format!("{{ measure = {measure}, min = {min:.9}, max = {max:.9} }}");
        succeeds(&condition, gates.to_vec(), &path)
    };
    assert!(between(value - EPS, value + EPS), "{measure} : pas {value}");
    assert!(
        !between(value + EPS, value + 3.0 * EPS),
        "{measure} plus grand"
    );
    assert!(
        !between(value - 3.0 * EPS, value - EPS),
        "{measure} plus petit"
    );
}

fn at(x: f64, y: f64, z: f64) -> DVec3 {
    HOME + dvec3(x, y, z)
}

#[test]
fn inside_a_sphere_or_a_box() {
    for (zone, within, out) in [
        ("bulle", at(0.0, 10.0, 2.999), at(0.0, 10.0, 3.001)),
        ("bulle", at(0.7, 10.7, 2.0), at(0.8, 10.8, 2.0)),
        ("boite", at(0.999, -1.999, 5.499), at(0.999, -1.999, 5.501)),
        ("boite", at(-0.999, 0.0, 5.0), at(-1.001, 0.0, 5.0)),
        ("boite", at(0.0, 1.999, 5.0), at(0.0, 2.001, 5.0)),
    ] {
        let condition = format!("{{ measure = \"inside\", target = \"{zone}\" }}");
        for (place, expected) in [(within, true), (out, false)] {
            let seen = succeeds(&condition, vec![], &|f: &mut Flying| {
                f.fly([place]);
            });
            assert_eq!(seen, expected, "{zone} en {place}");
        }
    }
}

#[test]
fn where_the_drone_is_and_how_fast() {
    let far = "\"distance_m\", target = \"bulle\"";
    worth(far, 5.0, &[], |f| {
        f.fly([at(3.0, 14.0, 2.0)]);
    });
    worth("\"height_m\"", 7.25, &[], |f| {
        f.fly([at(3.0, 4.0, 7.25)]);
    });
    worth("\"height_m\"", -1.5, &[], |f| {
        f.fly([at(0.0, 0.0, -1.5)]);
    });
    worth("\"speed_mps\"", 13.0, &[], |f| {
        f.velocity = dvec3(3.0, 4.0, -12.0);
        f.fly([HOME]);
    });
    worth("\"vertical_speed_mps\"", -12.0, &[], |f| {
        f.velocity = dvec3(3.0, 4.0, -12.0);
        f.fly([HOME]);
    });
    for (turn, tilt) in [
        (DQuat::from_rotation_x(0.5), 0.5),
        (
            DQuat::from_rotation_z(1.0) * DQuat::from_rotation_y(2.0),
            2.0,
        ),
        (DQuat::from_rotation_x(1e-5), 1e-5),
    ] {
        worth("\"tilt_deg\"", f64::to_degrees(tilt), &[], |f| {
            f.attitude = turn;
            f.fly([HOME]);
        });
    }
}

/// Un carré de 3 m : la longueur du chemin, pas l'écart au départ.
#[test]
fn path_is_the_way_flown() {
    worth("\"path_m\"", 12.0, &[], |f| {
        for side in [DVec3::X, DVec3::Y, DVec3::NEG_X, DVec3::NEG_Y] {
            let from = match side {
                s if s == DVec3::X => HOME,
                s if s == DVec3::Y => at(3.0, 0.0, 0.0),
                s if s == DVec3::NEG_X => at(3.0, 3.0, 0.0),
                _ => at(0.0, 3.0, 0.0),
            };
            f.fly((1..=300).map(|k| from + side * 0.01 * f64::from(k)));
        }
    });
}

/// Cinq portiques vers l'est, tous les 10 m, centrés à la hauteur du départ.
fn five() -> Vec<Gate> {
    let gate = |k: u32| gate(&format!("g{k}"), at(10.0 * f64::from(k), 0.0, 0.0), 0.0);
    (1..=5).map(gate).collect()
}

/// Passe devant le plan du portique `k` avec cet écart, à gauche et en haut.
fn cross(f: &mut Flying, k: u32, left: f64, up: f64) {
    let x = 10.0 * f64::from(k);
    f.fly([at(x - 0.05, left, up), at(x + 0.05, left, up)]);
}

#[test]
fn gates_are_counted_from_the_first() {
    // Ni avant le décollage, ni après la fin ; ni ligne, ni tour.
    let one = step_text("{ measure = \"gates_passed\", min = 5 }", "");
    let mut f = teach(&lesson_text(&one), five());
    f.impulse = 0.005;
    cross(&mut f, 1, 0.0, 0.0);
    assert_eq!(f.passes(), [0; 0]);
    f.impulse = 0.0;
    f.take_off();
    (1..=5).for_each(|k| cross(&mut f, k, 0.0, 0.0));
    cross(&mut f, 1, 0.0, 0.0);
    assert_eq!((f.passes(), f.ends().len()), (vec![0, 1, 2, 3, 4], 1));
    let line = |e: &GameEvent| matches!(e, GameEvent::LapStart { .. });
    assert!(!f.seen.iter().any(line));

    worth("\"gates_passed\"", 5.0, &five(), |f| {
        (1..=5).for_each(|k| cross(f, k, 0.0, 0.0));
    });
    // Un portique manqué n'avance pas, et le suivant n'est pas encore attendu.
    worth("\"gates_passed\"", 1.0, &five(), |f| {
        cross(f, 1, 1.5, 0.0);
        cross(f, 2, 0.0, 0.0);
        cross(f, 1, 0.0, 0.0);
    });
}

/// Ouvertures de 2 m sur 2 m, drone de 0,2 m de rayon.
#[test]
fn gate_margin_and_offsets() {
    worth("\"gate_margin_m\"", 0.3, &five(), |f| {
        cross(f, 1, 0.5, 0.0);
    });
    // La plus petite, même si le portique suivant est mieux passé.
    let least = "{ measure = \"gate_margin_m\", max = 0.300001 }, \
                 { measure = \"gates_passed\", min = 2 }";
    assert!(succeeds(least, five(), &|f: &mut Flying| {
        cross(f, 1, 0.5, 0.0);
        cross(f, 2, 0.0, 0.0);
    }));
    // Manqué de 0,5 m : négative.
    worth("\"gate_margin_m\"", -0.7, &five(), |f| {
        cross(f, 1, 0.0, 1.5);
    });
    worth("\"gate_offset_up_m\"", -0.4, &five(), |f| {
        cross(f, 1, 0.1, 0.6);
        cross(f, 2, 0.1, -0.4);
    });
    worth("\"gate_offset_side_m\"", 1.25, &five(), |f| {
        cross(f, 1, 1.25, 0.0);
    });
}

/// À gauche du pilote, même quand le portique se passe à l'envers de son azimut.
#[test]
fn side_is_seen_by_the_pilot() {
    let text = lesson_text(&step_text(
        "{ measure = \"gate_offset_side_m\", min = 0.4, max = 0.6 }",
        "",
    ));
    for (left, expected) in [(0.5, true), (-0.5, false)] {
        let mut f = teach_backward(&text, at(10.0, 0.0, 0.0));
        f.take_off();
        // Vers l'ouest : la gauche est au sud.
        f.fly([at(10.05, -left, 0.0), at(9.95, -left, 0.0)]);
        assert_eq!(f.ends().len(), usize::from(expected), "{left}");
    }
}

fn teach_backward(text: &str, center: DVec3) -> Flying {
    teach_with(text, vec![gate("a", center, 0.0)], None, |c| {
        c.passes[0].direction = drone_course::Direction::Backward;
    })
}

#[test]
fn touchdown_is_the_fall_just_before_contact() {
    let touch = |f: &mut Flying, down: f64| {
        f.velocity = dvec3(5.0, 0.0, -down);
        f.fly([HOME; 30]);
        f.impulse = 0.4;
        // Le contact arrête la descente dans le même pas.
        f.velocity = DVec3::ZERO;
        f.fly([HOME]);
        f.impulse = 0.0;
    };
    worth("\"touchdown_speed_mps\"", 0.8, &[], |f| touch(f, 0.8));
    // Un rebond plus doux n'efface pas le premier contact.
    let hard = "{ measure = \"touchdown_speed_mps\", min = 0.8 }, \
                { measure = \"speed_mps\", min = 40 }";
    assert!(succeeds(hard, vec![], &|f: &mut Flying| {
        touch(f, 0.8);
        touch(f, 0.1);
        f.velocity = DVec3::X * 50.0;
        f.fly([HOME]);
    }));
    // Glisser au sol, contact tous les 10 pas : un seul posé.
    let twice = "{ measure = \"touchdown_speed_mps\", min = 2.0 }";
    assert!(never(twice, |f| {
        touch(f, 0.8);
        for _ in 0..20 {
            f.velocity = DVec3::NEG_Z * 3.0;
            f.fly([HOME; 9]);
            f.impulse = 0.4;
            f.fly([HOME]);
            f.impulse = 0.0;
        }
    }));
}

/// Gaz de 0 à 1.
fn throttle(f: &mut Flying, values: impl IntoIterator<Item = f64>) {
    for x in values {
        f.sticks[2] = 2.0 * x - 1.0;
        f.fly([HOME]);
    }
}

#[test]
fn throttle_reversals() {
    // Montées et descentes de 40 ms chacune.
    let shake = |f: &mut Flying, size: f64, times: u32| {
        for _ in 0..times {
            throttle(f, (1..=40).map(|k| 0.5 + size * f64::from(k) / 40.0));
            throttle(f, (0..40).rev().map(|k| 0.5 + size * f64::from(k) / 40.0));
        }
    };
    let any = "{ measure = \"throttle_reversals_per_s\", min = 0.1 }";
    let count = |size: f64, times: u32| {
        let mut f = until(any, vec![]);
        throttle(&mut f, [0.5]);
        shake(&mut f, size, times);
        f.ends().len()
    };
    assert_eq!(count(0.04, 20), 0, "tremblement de 4 %");
    assert_eq!(count(0.06, 1), 1, "aller-retour de 6 %");
    // Trois allers-retours : cinq changements de sens, comptés sur 2 s.
    let five = "{ measure = \"throttle_reversals_per_s\", min = 2.5, max = 2.5 }";
    let mut f = until(five, vec![]);
    throttle(&mut f, [0.5]);
    shake(&mut f, 0.2, 3);
    assert_eq!(f.ends().len(), 1);
    // Une montée lente et régulière n'en est pas une.
    let mut f = until(any, vec![]);
    throttle(&mut f, (0..1_000).map(|k| f64::from(k) * 1e-3));
    assert_eq!(f.ends().len(), 0);
    // Deux secondes plus tard, elles ne comptent plus.
    let calm = "{ measure = \"throttle_reversals_per_s\", max = 0, for_s = 1.9 }, \
                { measure = \"height_m\", min = 5 }";
    let mut f = until(calm, vec![]);
    throttle(&mut f, [0.5]);
    shake(&mut f, 0.2, 3);
    f.fly(std::iter::repeat_n(at(0.0, 0.0, 6.0), 3_800));
    assert_eq!(f.ends().len(), 0);
    f.fly(std::iter::repeat_n(at(0.0, 0.0, 6.0), 200));
    assert_eq!(f.ends().len(), 1);
}

#[test]
fn each_stick_has_its_name() {
    for (k, name) in ["roll", "pitch", "throttle", "yaw"].iter().enumerate() {
        worth(
            &format!("\"axis_moved\", target = \"{name}\""),
            -0.35,
            &[],
            |f| {
                f.sticks = [0.9; 4];
                f.fly([HOME]);
                f.sticks[k] = -0.35;
                f.fly([HOME]);
            },
        );
    }
}

/// Posé : en contact et sous 0,1 m/s pendant une demi-seconde.
#[test]
fn landed_needs_half_a_second_of_rest() {
    let landed = "{ measure = \"landed\" }";
    let rest = |speed: f64, steps: usize, touching: bool| {
        move |f: &mut Flying| {
            f.impulse = if touching { 0.005 } else { 0.0 };
            f.velocity = DVec3::X * speed;
            f.fly(std::iter::repeat_n(HOME, steps));
        }
    };
    assert!(succeeds(landed, vec![], &rest(0.09, 500, true)));
    assert!(never(landed, rest(0.09, 499, true)));
    assert!(never(landed, rest(0.11, 1_000, true)));
    assert!(never(landed, rest(0.0, 1_000, false)), "immobile en l'air");
}
