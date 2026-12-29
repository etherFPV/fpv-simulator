//! Bras du châssis : ce qu'ils pèsent, ce qu'ils freinent, et ce que change chaque forme.
mod common;

use common::Build;
use drone_calc::{Finding, Form, Layout, MassProps, arms, check, mass, mounted_mass};
use drone_params::DroneParams;
use drone_power::Air;
use drone_spec::{PartId, Shape};

const START: f64 = 0.1103;

fn close(got: f64, expected: f64, tolerance: f64) {
    let gap = (got - expected).abs();
    assert!(gap <= tolerance, "{got} au lieu de {expected}");
}

fn on_frame(id: &str) -> Build {
    let mut b = Build::generic();
    let frame = b.sheet.placed.iter_mut().find(|p| p.slot == "frame");
    frame.unwrap().part = PartId::new(id).unwrap();
    b
}

fn shaped(layout: Layout, front_m: f64, rear_m: f64) -> Build {
    let mut b = on_frame("frame/generic-arms");
    Form {
        layout,
        front_m,
        rear_m,
    }
    .place(&mut b.sheet);
    b
}

fn weigh(b: &Build) -> MassProps {
    mass(&b.assembly()).unwrap()
}

fn params(b: &Build) -> DroneParams {
    b.physics().params
}

fn refusals(b: &Build) -> Vec<Finding> {
    let found = check(&b.assembly(), &b.physics(), &Air::default(), &b.parts);
    found.unwrap().refusals
}

/// Valeurs du 29/12/2026, avant les bras : un drone gardé avec ce châssis vole pareil.
#[test]
fn a_frame_without_arms_is_unchanged() {
    let b = on_frame("frame/generic");
    assert!(arms(&b.assembly()).is_empty());
    let body = params(&b).body;
    close(body.mass_kg, 0.672, 1e-12);
    let inertia = [0, 1, 2].map(|k| body.inertia_kg_m2[k][k]);
    for (got, expected) in inertia.into_iter().chain(body.cda_m2).zip([
        0.0013278557127688667,
        0.002156913470238095,
        0.002795973924135894,
        0.008401093012883122,
        0.012439771643709472,
        0.015689016521552655,
    ]) {
        close(got, expected, 1e-12);
    }
}

#[test]
fn an_arm_goes_from_the_center_to_its_motor() {
    let b = shaped(Layout::DeadCat, 0.115, 0.105);
    let a = b.assembly();
    let all = arms(&a);
    assert_eq!(all.len(), 4);
    for (arm, corner) in all.iter().zip(drone_spec::CORNERS) {
        let (motor, _) = (a.placed())
            .find(|(p, _)| p.slot == format!("motor.{corner}"))
            .unwrap();
        let Shape::Box { size_m } = arm.piece.shape else {
            panic!("boîte attendue")
        };
        let (sin, cos) = arm.piece.rot_deg[2].to_radians().sin_cos();
        // Le bout est sous l'axe du moteur, et la face du bras touche sa base.
        for (k, dir) in [cos, sin].into_iter().enumerate() {
            close(2.0 * arm.piece.pos_m[k], motor.pos_m[k], 1e-12);
            close(size_m[0] * dir, motor.pos_m[k], 1e-12);
        }
        close(
            arm.piece.pos_m[2] + size_m[2] / 2.0,
            motor.pos_m[2] - 0.010,
            1e-12,
        );
        let expected = if corner.starts_with("front") {
            0.115
        } else {
            0.105
        };
        close(size_m[0], expected, 1e-4);
    }
}

/// À la main : bras de 78·√2 mm, à 93 g/m.
#[test]
fn arms_count_in_mass_inertia_and_drag() {
    let b = shaped(Layout::X, START, START);
    let a = b.assembly();
    let length = 0.078 * 2_f64.sqrt();
    let frame = a.placed().find(|(p, _)| p.slot == "frame").unwrap().1;
    let whole = mounted_mass(&a, frame).unwrap().v;
    close(whole, 0.08896 + 4.0 * 0.093 * length, 1e-12);
    let lines = a.placed().map(|(_, p)| mounted_mass(&a, p).unwrap().v);
    close(lines.sum(), weigh(&b).mass.v, 1e-12);

    // Les mêmes bras sans poids : l'écart d'inertie en lacet est le leur, plus celui du décalage
    // du centre de gravité, nul ici en y et connu en x.
    let mut light = b.clone();
    light.set("frame/generic-arms", "arm_kg_m", 1e-9);
    let (full, bare) = (weigh(&b), weigh(&light));
    let arm = 0.093 * length;
    let own = 4.0 * arm * (length * length / 3.0 + 0.012 * 0.012 / 12.0);
    let shift = |m: &MassProps| m.mass.v * m.cg_m[0] * m.cg_m[0];
    close(
        full.inertia_kg_m2[2][2] - bare.inertia_kg_m2[2][2],
        own - shift(&full) + shift(&bare),
        1e-10,
    );

    // Dehors : du corps, 22,5 mm de demi-largeur, au moteur, 14 mm de rayon.
    let free = length - 0.0225 * 2_f64.sqrt() - 0.014;
    let old = params(&on_frame("frame/generic")).body.cda_m2;
    let new = params(&b).body.cda_m2;
    let side = 4.0 * free * 0.005 / 2_f64.sqrt();
    for (k, extra) in [side, side, 4.0 * free * 0.012].into_iter().enumerate() {
        close(new[k] - old[k], extra, 1e-12);
    }
}

#[test]
fn each_setting_moves_the_right_value() {
    let x = weigh(&shaped(Layout::X, START, START));
    let diagonal = |m: &MassProps| [0, 1, 2].map(|k| m.inertia_kg_m2[k][k]);
    let base = diagonal(&x);

    // Bras avant plus longs : plus lourd, équilibre vers l'avant, moins vif sur chaque axe.
    let front = weigh(&shaped(Layout::X, 0.120, START));
    assert!(front.mass.v > x.mass.v && front.cg_m[0] > x.cg_m[0]);
    assert!((0..3).all(|k| diagonal(&front)[k] > base[k]));
    // Bras arrière plus longs : équilibre vers l'arrière.
    let rear = weigh(&shaped(Layout::X, START, 0.120));
    assert!(rear.mass.v > x.mass.v && rear.cg_m[0] < x.cg_m[0]);
    // Étiré, à longueur égale : même masse, plus vif en roulis, moins en tangage.
    let long = weigh(&shaped(Layout::StretchedX, START, START));
    close(long.mass.v, x.mass.v, 1e-5);
    assert!(diagonal(&long)[0] < base[0] && diagonal(&long)[1] > base[1]);
    // DeadCat : l'avant s'écarte et recule.
    let cat = weigh(&shaped(Layout::DeadCat, START, START));
    assert!(cat.cg_m[0] < x.cg_m[0] && diagonal(&cat)[0] > base[0]);
}

#[test]
fn starting_forms_fly_and_short_arms_do_not() {
    for layout in [Layout::X, Layout::StretchedX, Layout::DeadCat] {
        let start = Form::start(layout);
        let found = refusals(&shaped(layout, start.front_m, start.rear_m));
        assert!(found.is_empty(), "{layout:?} : {found:?}");
        let found = refusals(&shaped(layout, 0.080, 0.080));
        let touch = found.iter().find(|f| f.code == "PROPS_TOUCH");
        assert!(touch.is_some_and(|f| f.value < 0.0), "{layout:?}");
    }
}

/// Le X de départ est le drone livré par l'atelier.
#[test]
fn the_starting_x_is_the_model() {
    let model = Build::generic();
    let mut again = model.clone();
    Form::start(Layout::X).place(&mut again.sheet);
    assert_eq!(again.sheet, model.sheet);
}
