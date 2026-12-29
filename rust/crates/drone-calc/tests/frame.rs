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
    assert!(arms(&b.assembly()).unwrap().is_empty());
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

/// Attache et rayon de la platine de la fiche.
const ROOT: [f64; 2] = [0.029, 0.017];
const PLATE: f64 = 0.0112;

#[test]
fn an_arm_goes_from_its_screws_to_its_motor() {
    let a = shaped(Layout::DeadCat, 0.115, 0.105).assembly();
    let all = arms(&a).unwrap();
    assert_eq!(all.len(), 4);
    for (arm, corner) in all.iter().zip(drone_spec::CORNERS) {
        let slot = format!("motor.{corner}");
        let motor = a.placed().find(|(p, _)| p.slot == slot).unwrap().0.pos_m;
        let base = motor[2] - 0.010;
        assert_eq!(arm.plate.pos_m[..2], motor[..2]);
        close(arm.plate.pos_m[2] + 0.0025, base, 1e-12);
        close(arm.bar.pos_m[2] + 0.0025, base, 1e-12);

        let Shape::Box { size_m } = arm.bar.shape else {
            panic!("boîte attendue")
        };
        let (sin, cos) = arm.bar.rot_deg[2].to_radians().sin_cos();
        for (k, dir) in [cos, sin].into_iter().enumerate() {
            // Un bout sur les vis du corps, du côté du moteur.
            let foot = arm.bar.pos_m[k] - dir * size_m[0] / 2.0;
            close(foot, ROOT[k] * motor[k].signum(), 1e-12);
            // Dans l'axe du moteur.
            let far = (motor[0] - ROOT[0] * motor[0].signum())
                .hypot(motor[1] - ROOT[1] * motor[1].signum());
            close(foot + dir * far, motor[k], 1e-12);
        }
    }
}

/// Le contour réel, barre jusqu'à l'axe et platine ronde, découpé en petits carrés.
/// Rend l'aire, l'aire hors du corps et du moteur, puis les moments ∫x² et ∫y².
fn counted() -> [f64; 4] {
    const STEP: f64 = 5e-5;
    let far = [0.078 - ROOT[0], 0.078 - ROOT[1]];
    let length = far[0].hypot(far[1]);
    let u = far.map(|v| v / length);
    let mut sums = [0.0; 4];
    for i in 0..2000 {
        for j in 0..2000 {
            let [x, y] = [i, j].map(|n| (f64::from(n) + 0.5) * STEP);
            let (dx, dy) = (x - ROOT[0], y - ROOT[1]);
            let (along, across) = (dx * u[0] + dy * u[1], dy * u[0] - dx * u[1]);
            let bar = (0.0..=length).contains(&along) && across.abs() <= 0.006;
            let axis = (x - 0.078).hypot(y - 0.078);
            if !bar && axis > PLATE {
                continue;
            }
            let cell = STEP * STEP;
            // Le corps coupe la barre tout droit, à la sortie de son milieu.
            let out = along > (0.0225 - ROOT[1]) / u[1];
            sums[0] += cell;
            sums[1] += if out && axis > 0.014 { cell } else { 0.0 };
            sums[2] += cell * x * x;
            sums[3] += cell * y * y;
        }
    }
    sums
}

#[test]
fn shared_matter_counts_once() {
    let b = shaped(Layout::X, START, START);
    let a = b.assembly();
    let [area, open, xx, yy] = counted();
    let kg_m2 = 0.093 / 0.012;
    let frame = a.placed().find(|(p, _)| p.slot == "frame").unwrap().1;
    let whole = mounted_mass(&a, frame).unwrap().v;
    let arms = 4.0 * kg_m2 * area;
    // Quatre bras de 9,3 g, au centième de gramme.
    close(whole, 0.092635 + arms, 1e-5);
    close(whole, 0.130, 1e-5);
    let lines = a.placed().map(|(_, p)| mounted_mass(&a, p).unwrap().v);
    close(lines.sum(), weigh(&b).mass.v, 1e-12);

    // Les mêmes bras sans poids : l'écart d'inertie en lacet est le leur, plus celui du décalage
    // du centre de gravité.
    let mut light = b.clone();
    light.set("frame/generic-arms", "arm_kg_m", 0.001);
    let share = 1.0 - 0.001 / 0.093;
    let (full, bare) = (weigh(&b), weigh(&light));
    let shift = |m: &MassProps| m.mass.v * m.cg_m[0] * m.cg_m[0];
    let gap = full.inertia_kg_m2[2][2] - bare.inertia_kg_m2[2][2];
    let own = 4.0 * kg_m2 * (xx + yy) * share;
    let expected = own - shift(&full) + shift(&bare);
    // La coupe droite à la place de l'arc, et le pas de la grille : un millième.
    close(gap / expected, 1.0, 1e-3);

    // De dessus, rien sous le moteur ni dans le corps. De face et de côté : la barre jusqu'à la
    // platine, puis toute la platine.
    let old = params(&on_frame("frame/generic")).body.cda_m2;
    let new = params(&b).body.cda_m2;
    close((new[2] - old[2]) / (4.0 * open), 1.0, 2e-3);
    let out = (0.0225 - ROOT[1]) / (0.078 - ROOT[1]);
    let front = 0.005 * ((0.078 - ROOT[1]) * (1.0 - out) + PLATE);
    let side = 0.005 * ((0.078 - ROOT[0]) * (1.0 - out) + PLATE);
    close(new[0] - old[0], 4.0 * front, 1e-12);
    close(new[1] - old[1], 4.0 * side, 1e-12);
}

/// Platine plus large que le moteur : seul l'anneau qui dépasse s'ajoute, vu de dessus.
#[test]
fn a_wide_plate_shows_around_the_motor() {
    let top = |radius: f64| {
        let mut b = shaped(Layout::X, START, START);
        b.set("frame/generic-arms", "arm_plate_radius_m", radius);
        params(&b).body.cda_m2[2]
    };
    // Cachée sous le moteur, sa taille ne compte pas.
    close(top(0.010), top(0.0139), 1e-12);
    let ring = std::f64::consts::PI * (0.018 * 0.018 - 0.014 * 0.014);
    let gain = (top(0.018) - top(0.014)) / 4.0;
    // Moins ce que l'anneau recouvre de la barre, large de 12 mm sur 4 mm environ.
    close(gain, ring - 0.012 * 0.0042, 2e-6);
}

#[test]
fn a_motor_on_its_own_screws_is_refused() {
    let tried = |m: f64| shaped(Layout::X, m, START).try_physics();
    // Attache à 33,6 mm du centre : moteur en deçà, puis platine posée sur les vis du corps.
    for length in [0.020, 0.038] {
        let e = tried(length).unwrap_err();
        assert_eq!((e.code, e.what.as_str()), ("ARM", "motor.front_right"));
    }
    assert!(tried(0.060).is_ok());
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
    // Étiré, à diagonale égale : même masse à 1 g près, l'attache étant fixe ; plus vif en roulis, moins en tangage.
    let long = weigh(&shaped(Layout::StretchedX, START, START));
    close(long.mass.v, x.mass.v, 1e-3);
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
