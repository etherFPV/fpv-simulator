//! Un parcours sain, puis le même avec un seul piège : chacun est refusé pour sa raison.
mod common;

use common::{block, cable, drone, errors, gate, judged, listed, oval, tight};
use map_core::{Document, confirm_overrides};
use map_format::{Check, Level};
use serde_json::{Value, json};

#[test]
fn the_healthy_course_passes_and_never_changes() {
    let c = judged(&oval(), &drone("5inch-6s"));
    assert_eq!(c.report.problems, []);
    assert!(c.report.passed() && !c.report.drone.calibrated);
    assert_eq!(judged(&oval(), &drone("5inch-6s")), c);
}

type Trap = (
    &'static str,
    fn(&mut Value),
    &'static [(Check, &'static str)],
);

const TRAPS: &[Trap] = &[
    (
        "aucun passage",
        |m| m["course"]["passes"] = json!([]),
        &[(Check::Empty, "course")],
    ),
    (
        "ouverture de 5 cm",
        |m| {
            m["course"]["elements"][1]["width_m"] = 0.05.into();
            m["course"]["elements"][1]["opening_height_m"] = 0.05.into();
        },
        &[(Check::Opening, "course/g2")],
    ),
    (
        "mur percé trop étroit",
        |m| {
            let hole = json!({ "width_m": 1.2, "height_m": 2.0, "bottom_m": 0.2 });
            block(m, [47.0, 15.0, 0.0], [6.0, 0.3, 3.0], hole);
        },
        &[(Check::Opening, "fil/bloc")],
    ),
    (
        "poteau près du tracé",
        |m| block(m, [47.0, 15.9, 0.0], [0.1, 0.1, 4.0], Value::Null),
        &[(Check::Clearance, "fil/bloc")],
    ),
    (
        "portique dans un mur plein",
        |m| block(m, [60.0, 40.0, 0.0], [0.2, 8.0, 4.0], Value::Null),
        &[
            (Check::Clearance, "fil/bloc"),
            (Check::PassageClearance, "fil/bloc"),
            (Check::Hidden, "course/g3"),
        ],
    ),
    (
        "câble au milieu du portique",
        |m| cable(m, json!([[60, 10, 1.2], [60, 20, 1.2]])),
        &[(Check::PassageClearance, "piege/c0")],
    ),
    (
        "portique à moitié enterré",
        |m| m["course"]["elements"][1]["center_height_m"] = 0.1.into(),
        &[
            (Check::Opening, "course/g2"),
            (Check::GroundClearance, "sol"),
        ],
    ),
    (
        "portiques opposés à 1 m",
        |m| m["course"]["elements"][2] = gate("g3", 61.0, 15.0, 180.0),
        &[
            // Face à face : la ligne prend chacun aussi à l'envers.
            (Check::Unplanned, "course/g2"),
            (Check::Unplanned, "course/g3"),
            (Check::Turn, "course/g3"),
        ],
    ),
    (
        "demi-tour sur 20 cm",
        |m| m["course"]["elements"][2] = gate("g3", 60.0, 15.4, 180.0),
        &[
            (Check::PassageClearance, "course/g2"),
            (Check::PassageClearance, "course/g3"),
            (Check::Overlap, "course/g2"),
            (Check::Overlap, "course/g3"),
            (Check::Unplanned, "course/g2"),
            (Check::Unplanned, "course/g3"),
            (Check::Turn, "course/g3"),
        ],
    ),
    (
        "portiques superposés",
        |m| m["course"]["elements"][2] = gate("g3", 60.0, 15.0, 0.0),
        &[
            (Check::Overlap, "course/g2"),
            (Check::Overlap, "course/g3"),
            (Check::Spacing, "course/g3"),
        ],
    ),
    (
        "portique caché derrière un pilier",
        |m| {
            tight(m);
            block(m, [63.7, 24.2, 0.0], [1.6, 1.6, 6.0], Value::Null);
        },
        &[(Check::Hidden, "course/g3")],
    ),
    (
        "départ dans un poteau",
        |m| block(m, [20.0, 15.0, 0.0], [0.4, 0.4, 3.0], Value::Null),
        &[
            (Check::Hidden, "course/g1"),
            (Check::StartSpace, "fil/bloc"),
        ],
    ),
    (
        "départ sur une marche",
        |m| block(m, [19.0, 15.0, 0.0], [0.1, 4.0, 0.08], Value::Null),
        &[(Check::StartSpace, "fil/bloc")],
    ),
    (
        "mur entre le départ et le premier portique",
        |m| {
            m["course"]["start"]["xy_m"][0] = 12.into();
            block(m, [17.0, 15.0, 0.0], [0.2, 8.0, 5.0], Value::Null);
        },
        &[(Check::Clearance, "fil/bloc"), (Check::Hidden, "course/g1")],
    ),
    (
        // Le drone s'y arrête, le regard passe.
        "filet entre le départ et le premier portique",
        |m| {
            m["course"]["start"]["xy_m"][0] = 12.into();
            block(m, [17.0, 15.0, 0.0], [0.2, 8.0, 5.0], Value::Null);
            m["overrides"][0]["material"] = "net".into();
        },
        &[(Check::Clearance, "fil/bloc")],
    ),
    (
        "départ dos au parcours",
        |m| m["course"]["start"]["yaw_deg"] = 180.into(),
        &[(Check::OutOfView, "course/g1")],
    ),
    (
        "tour demandé en 1 s",
        |m| m["course"]["target_lap_s"] = 1.into(),
        &[(Check::Duration, "course")],
    ),
];

#[test]
fn every_trap_is_refused_for_its_own_reason() {
    let drone = drone("5inch-6s");
    let mut wrong = vec![];
    for (name, spoil, expected) in TRAPS {
        let mut map = oval();
        spoil(&mut map);
        let c = judged(&map, &drone);
        if errors(&c) != *expected {
            wrong.push(format!("{name} : {}", listed(&c)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Ce qui gêne sans empêcher de voler est dit, sans refus.
#[test]
fn a_nuisance_is_only_a_warning() {
    let warned = |spoil: fn(&mut Value)| {
        let mut map = oval();
        spoil(&mut map);
        let c = judged(&map, &drone("5inch-6s"));
        assert!(c.report.passed(), "{}", listed(&c));
        let all = c.report.problems.iter();
        all.map(|p| (p.check, p.object.clone())).collect::<Vec<_>>()
    };
    let near = warned(|m| cable(m, json!([[47, 17.5, 1.2], [50, 17.5, 1.2]])));
    assert_eq!(near, [(Check::Cable, "piege/c0".into())]);
    let easy = warned(|m| m["course"]["target_lap_s"] = 20.into());
    assert_eq!(easy, [(Check::Duration, "course".into())]);
}

/// Le même mur, percé assez large, laisse passer ; la marge réduite ne vaut que dans l'ouverture.
#[test]
fn a_wide_enough_opening_is_a_passage() {
    let through = |width: f64| {
        let mut map = oval();
        let hole = json!({ "width_m": width, "height_m": 2.0, "bottom_m": 0.2 });
        block(&mut map, [47.0, 15.0, 0.0], [6.0, 0.3, 3.0], hole);
        judged(&map, &drone("5inch-6s")).report.passed()
    };
    assert!(through(1.6) && !through(1.4));
}

/// Un refus dit de combien : poteau à 0,85 m de l'axe, drone de 17,4 cm.
#[test]
fn a_refusal_gives_place_and_values() {
    let mut map = oval();
    block(&mut map, [47.0, 15.9, 0.0], [0.1, 0.1, 4.0], Value::Null);
    let c = judged(&map, &drone("5inch-6s"));
    let p = &c.report.problems[0];
    assert_eq!(
        (p.level, p.allowed, p.unit.as_str()),
        (Level::Error, 0.8, "m")
    );
    assert!((p.measured - (0.85 - 0.1738)).abs() < 0.002, "{p:?}");
    assert!((p.position_m[0] - 47.0).abs() < 0.1, "{p:?}");
}

/// 10 000 passages : un refus, vite, et pas un blocage.
#[test]
fn an_endless_course_is_refused_quickly() {
    let mut map = oval();
    let passes = ["g1", "g2", "g3", "g4"].iter().cycle().take(10_000);
    map["course"]["passes"] = passes.map(|g| json!({ "use": g })).collect();
    let start = std::time::Instant::now();
    let c = judged(&map, &drone("5inch-6s"));
    assert_eq!(errors(&c), [(Check::Length, "course")]);
    assert!(start.elapsed().as_secs_f64() < 2.0);
}

/// Sur une pente raide, le milieu du bord bas touche le sol et un coin est dessous.
#[test]
fn an_opening_partly_under_a_slope_is_refused() {
    let on = |amp: f64| {
        let mut map = oval();
        map["seed"] = 15.into();
        map["size_m"] = json!([140, 160]);
        let relief = json!({ "amp_m": amp, "scale_m": 26 });
        map["layers"] = json!([{ "id": "sol", "gen": "terrain.noise", "params": relief }]);
        let mut low = gate("g2", 86.472, 115.848, 241.83);
        low["center_height_m"] = 0.762.into();
        low["width_m"] = 1.524.into();
        low["opening_height_m"] = 1.524.into();
        map["course"]["elements"][1] = low;
        let c = judged(&map, &drone("5inch-6s"));
        let mut all = c.report.problems.into_iter();
        all.find(|p| p.check == Check::Opening && p.object == "course/g2")
    };
    let p = on(28.0).expect("coin sous terre");
    assert!(p.measured < 1.3 && p.allowed == 1.5, "{p:?}");
    assert_eq!(on(0.5), None);
}

/// Un portique qui en traverse un autre est refusé, même hors du parcours ; empilés ou côte à
/// côte, non.
#[test]
fn gates_never_cross_each_other() {
    let with = |x: f64, y: f64, z: f64, yaw: f64| {
        let mut map = oval();
        let mut extra = gate("plus", x, y, yaw);
        extra["center_height_m"] = z.into();
        map["course"]["elements"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        let c = judged(&map, &drone("5inch-6s"));
        let mut all = c.report.problems.iter();
        all.any(|p| p.check == Check::Overlap)
    };
    let own = oval()["course"]["elements"][1].clone();
    let z = own["center_height_m"].as_f64().unwrap();
    let (w, h) = (
        own["width_m"].as_f64().unwrap(),
        own["opening_height_m"].as_f64().unwrap(),
    );
    assert!(with(60.0, 15.0, z, 90.0) && with(60.05, 15.0, z, 0.0));
    assert!(with(60.0, 15.0 + w / 2.0, z, 60.0));
    assert!(!with(60.0, 15.0, z + h, 0.0) && !with(60.0, 15.0 + w, z, 0.0));
}

/// Le générateur aplanit le terrain sous le départ ; une retouche peut encore ôter le plancher.
#[test]
fn a_start_without_its_floor_is_refused() {
    let text = include_str!("../../../../maps/tests/maison-controle.json");
    let mut house: Value = serde_json::from_str(text).unwrap();
    let holed = json!([{ "id": "o", "op": "remove", "target": "maison/e0/p0/sol" }]);
    house["overrides"] = holed;
    let mut document = Document::from_json(&house.to_string()).unwrap();
    confirm_overrides(&mut document).unwrap();
    let house = serde_json::from_str(&document.to_json().unwrap()).unwrap();
    let c = judged(&house, &drone("whoop-65-1s"));
    assert!(
        errors(&c).contains(&(Check::StartGround, "start")),
        "{}",
        listed(&c)
    );
}

/// `laps` à zéro déclare une carte de vol libre : ni passage, ni tracé, mais le départ compte.
#[test]
fn free_flight_is_declared_and_its_start_is_checked() {
    let free = |spoil: fn(&mut Value)| {
        let mut map = oval();
        map["course"]["laps"] = 0.into();
        map["course"]["passes"] = json!([]);
        map["course"]["elements"] = json!([gate("g1", 35.0, 15.0, 0.0)]);
        spoil(&mut map);
        judged(&map, &drone("5inch-6s"))
    };
    let c = free(|_| ());
    assert_eq!(c.report.problems, []);
    assert!(c.report.free_flight && c.line.points.is_empty() && c.report.lap_s == 0.0);
    let c = free(|m| block(m, [21.0, 15.0, 0.0], [0.4, 0.4, 3.0], Value::Null));
    assert_eq!(errors(&c), [(Check::StartSpace, "fil/bloc")]);
    let c = free(|m| cable(m, json!([[18, 17.5, 1.2], [22, 17.5, 1.2]])));
    assert!(c.report.passed(), "{}", listed(&c));
    assert_eq!(c.report.problems[0].check, Check::Cable);
    assert!(!judged(&oval(), &drone("5inch-6s")).report.free_flight);
}

/// La publication refuse cette carte : le contrôle ne doit pas la laisser passer sans le dire.
#[test]
fn a_lost_override_is_told() {
    let mut map = oval();
    map["overrides"] = json!([{ "id": "o", "op": "remove", "target": "fil/absent" }]);
    let c = judged(&map, &drone("5inch-6s"));
    assert_eq!(errors(&c), [(Check::Override, "fil/absent")]);
}

/// Sans parcours, un mauvais portique n'arrête rien, mais il se dit.
#[test]
fn free_flight_warns_about_its_gates() {
    let told = |elements: Value| {
        let mut map = oval();
        map["course"]["laps"] = 0.into();
        map["course"]["passes"] = json!([]);
        map["course"]["elements"] = elements;
        let c = judged(&map, &drone("5inch-6s"));
        assert!(c.report.passed(), "{}", listed(&c));
        let all = c.report.problems.into_iter();
        all.map(|p| (p.check, p.object)).collect::<Vec<_>>()
    };
    let good = gate("g1", 35.0, 15.0, 0.0);
    let mut small = good.clone();
    small["width_m"] = 0.3.into();
    let mut buried = good.clone();
    buried["center_height_m"] = 0.1.into();
    assert_eq!(told(json!([good])), []);
    for bad in [small, buried] {
        assert_eq!(told(json!([bad])), [(Check::Opening, "course/g1".into())]);
    }
    // Plusieurs portiques et aucun passage : peut-être un oubli.
    let two = json!([good, gate("g2", 60.0, 15.0, 0.0)]);
    assert_eq!(told(two), [(Check::Empty, "course".into())]);
}
