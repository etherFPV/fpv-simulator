//! Drones livrés, tracé et vitesses.
mod common;

use common::{drone, errors, gate, judged, listed};
use drone_course::GateKind;
use glam::DVec3;
use map_core::{Document, ENGINE, Quality, build};
use map_format::{Check, Level};
use serde_json::{Value, json};

fn map(elements: Value, passes: Value) -> Value {
    json!({ "schema_version": 1, "id": "t", "name": "Tracé", "seed": 1, "engine": ENGINE,
        "size_m": [120, 80], "profile": "standard",
        "layers": [{ "id": "sol", "gen": "terrain.flat" }],
        "course": { "laps": 1, "target_lap_s": 12, "v_max_mps": 18,
            "start": { "xy_m": [20, 15], "yaw_deg": 0 },
            "elements": elements, "passes": passes, "finish": 0 } })
}

/// Tailles et poussées tirées des fiches, à la main : poussée du banc moins 20 % de réserve.
#[test]
fn each_drone_has_its_own_size_and_strength() {
    let [five, reference, small] = ["5inch-6s", "reference-5inch-6s", "whoop-65-1s"].map(drone);
    let near = |a: f64, b: f64, by: f64| assert!((a - b).abs() < by, "{a} au lieu de {b}");
    near(five.radius_m, 0.078 * 2f64.sqrt() + 0.0635, 1e-9);
    near(reference.radius_m, 0.076 * 2f64.sqrt() + 0.06475, 1e-9);
    near(small.radius_m, 0.0513, 2e-4);
    assert!(five.thrust_mps2 > reference.thrust_mps2 && reference.thrust_mps2 > small.thrust_mps2);
    assert!(five.top_speed_mps > 1.5 * small.top_speed_mps);
}

/// Chaque sorte d'élément, un objet franchi dans les deux sens et un point de contournement.
#[test]
fn the_line_crosses_everything_in_order_and_the_right_way() {
    let elements = json!([
        gate("a", 35.0, 15.0, 0.0),
        { "id": "drapeau", "kind": "flag", "xy_m": [60, 15], "center_height_m": 1.5, "width_m": 0.6,
          "opening_height_m": 3, "yaw_deg": 20, "side": "right" },
        { "id": "haie", "kind": "hurdle", "xy_m": [80, 30], "center_height_m": 0.5, "width_m": 3,
          "opening_height_m": 1, "yaw_deg": 90 },
        { "id": "large", "kind": "waypoint", "xy_m": [70, 50], "center_height_m": 3 },
        gate("b", 40.0, 50.0, 0.0),
        { "id": "retour", "kind": "waypoint", "xy_m": [12, 30], "center_height_m": 2 }]);
    let passes = json!([{ "use": "a" }, { "use": "drapeau" }, { "use": "haie" }, { "use": "large" },
        { "use": "b", "direction": "backward" }, { "use": "retour" }]);
    let map = map(elements, passes);
    let c = judged(&map, &drone("5inch-6s"));
    assert!(c.report.passed(), "{}", listed(&c));

    let d = Document::from_json(&map.to_string()).unwrap();
    let b = build(&d, Quality::Final).unwrap();
    let mut crossed = vec![];
    // Juste avant la ligne d'arrivée, puis tout le tour.
    let points = &c.line.points;
    let before = points[0].position_m - points[0].direction * 0.1;
    let path: Vec<DVec3> = std::iter::once(before)
        .chain(points.iter().map(|p| p.position_m))
        .collect();
    for pair in path.windows(2) {
        for g in &b.course.gates {
            if let Some(x) = g.crossed(pair[0].to_array(), pair[1].to_array())
                && (g.kind == GateKind::Gate
                    || pair[0].distance(DVec3::from_array(g.center_m)) < 3.0)
            {
                crossed.push((g.id.as_str(), x.forward));
            }
        }
    }
    // Le dernier point boucle le tour, sur la ligne du premier passage.
    let expected = [
        ("a", true),
        ("drapeau", true),
        ("haie", true),
        ("b", false),
        ("a", true),
    ];
    assert_eq!(crossed, expected);
}

/// Position, direction et courbure continues : un vrai drone ne change pas d'inclinaison d'un coup.
/// Et nulle part plus que l'accélération permise.
#[test]
fn the_line_is_smooth_and_stays_under_the_limit() {
    let elements = json!([
        gate("a", 35.0, 15.0, 0.0),
        gate("b", 70.0, 30.0, 60.0),
        gate("c", 60.0, 60.0, 170.0),
        gate("d", 25.0, 40.0, -100.0)
    ]);
    let passes = json!([{ "use": "a" }, { "use": "b" }, { "use": "c" }, { "use": "d" }]);
    let c = judged(&map(elements, passes), &drone("5inch-6s"));
    let p = &c.line.points;
    let (first, last) = (p[0], p[p.len() - 1]);
    assert!(first.position_m.distance(last.position_m) < 1e-9);
    assert!((first.speed_mps - last.speed_mps).abs() < 0.05);
    for w in p.windows(2).chain([&[last, first][..]]) {
        assert!(w[0].position_m.distance(w[1].position_m) < 0.15);
        assert!(w[0].direction.dot(w[1].direction) > 0.995);
        assert!(w[0].curvature.distance(w[1].curvature) < 0.02, "{w:?}");
    }
    for w in p.windows(3) {
        let v = |i: usize| w[i].direction * w[i].speed_mps;
        let accel = (v(2) - v(0)) / (w[2].time_s - w[0].time_s);
        let felt = (accel + DVec3::Z * 9.80665).length() / 9.80665;
        assert!(felt < 2.05, "{felt} g en {}", w[1].position_m);
    }
}

/// Cercle de 20 m de rayon : 2 g ressentis donnent v² = √3·g·r, soit 18,4 m/s ; 10 m, 13,0 m/s.
#[test]
fn a_known_circle_gives_the_known_speed() {
    let r = 10.0;
    let elements: Value = (0..8)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
            gate(
                &format!("g{k}"),
                50.0 + r * libm::sin(a),
                40.0 - r * libm::cos(a),
                a.to_degrees(),
            )
        })
        .collect();
    let passes: Value = (0..8).map(|k| json!({ "use": format!("g{k}") })).collect();
    let c = judged(&map(elements, passes), &drone("5inch-6s"));
    let expected = (3f64.sqrt() * 9.80665 * r).sqrt();
    for p in &c.line.points {
        assert!(
            (p.speed_mps / expected - 1.0).abs() < 0.02,
            "{} au lieu de {expected}",
            p.speed_mps
        );
    }
    assert!((c.report.lap_m / (std::f64::consts::TAU * r) - 1.0).abs() < 1e-3);
}

/// Une maison : le petit drone passe la porte et fait ses demi-tours, le 5 pouces est refusé.
#[test]
fn a_house_is_for_the_small_drone_only() {
    let text = include_str!("../../../../maps/tests/maison-controle.json");
    let house: Value = serde_json::from_str(text).unwrap();
    let c = judged(&house, &drone("whoop-65-1s"));
    assert!(c.report.passed(), "{}", listed(&c));
    let big = judged(&house, &drone("5inch-6s"));
    assert!(errors(&big).contains(&(Check::Opening, "course/porte")));

    // Portique dans la cloison pleine, à côté de la porte.
    let mut walled = house.clone();
    let y = walled["course"]["elements"][0]["xy_m"][1].as_f64().unwrap();
    walled["course"]["elements"][0]["xy_m"][1] = (y - 1.0).into();
    let c = judged(&walled, &drone("whoop-65-1s"));
    assert!(
        errors(&c).contains(&(Check::PassageClearance, "maison/e0/cloison")),
        "{}",
        listed(&c)
    );
}

/// Verdict des cartes livrées. S'il change, une nouvelle version est à publier.
#[test]
fn verdict_on_the_shipped_maps() {
    let judge = |text: &str, name| judged(&serde_json::from_str(text).unwrap(), &drone(name));
    let ring = include_str!("../../../../maps/tests/anneau-10.json");
    for name in ["5inch-6s", "reference-5inch-6s"] {
        let c = judge(ring, name);
        assert!(c.report.passed(), "{}", listed(&c));
        assert!(
            c.report
                .problems
                .iter()
                .all(|p| p.level == Level::Warning && p.check == Check::Duration)
        );
    }
    let bando = judge(
        include_str!("../../../../maps/tests/bando.json"),
        "5inch-6s",
    );
    assert!(errors(&bando).contains(&(Check::Clearance, "hangar/e0/t0_1/ouest")));
    let room = judge(
        include_str!("../../../../maps/tests/piece.json"),
        "whoop-65-1s",
    );
    assert_eq!(errors(&room), [(Check::Spacing, "course/porte")]);
}
