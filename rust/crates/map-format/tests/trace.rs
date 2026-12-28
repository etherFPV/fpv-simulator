//! Un tracé ne se lit que pour sa carte et son drone, et seulement s'il se suit.
use map_format::{MAX_TRACE, Trace, TracePass, TracePoint, TraceRefused};
use serde_json::{Value, json};
use std::fs;

const MAP: &str = "b3:carte";
const DRONE: &str = "drone";

/// Carré de 10 m de côté, parcouru à 5 m/s.
fn square() -> Trace {
    let at = |k: u32| {
        let corner = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let ahead = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
        let (c, d) = (corner[k as usize % 4], ahead[k as usize % 4]);
        TracePoint {
            position_m: [c[0], c[1], 1.5],
            direction: [d[0], d[1], 0.0],
            curvature: [0.0, 0.0, 0.1],
            along_m: 10.0 * f64::from(k),
            speed_mps: 5.0,
            time_s: 2.0 * f64::from(k),
        }
    };
    let pass = |point, element: &str, counted| TracePass {
        point,
        element: element.into(),
        counted,
    };
    Trace {
        format: 1,
        rules: "1.2.0".into(),
        content_id: "local/carre".into(),
        version: "1.0.0".into(),
        map_hash: MAP.into(),
        drone_id: "etherfpv.base/essai".into(),
        params_blake3: DRONE.into(),
        approach: vec![at(0)],
        points: (0..5).map(at).collect(),
        passes: vec![pass(0, "g1", true), pass(2, "w1", false)],
    }
}

fn read(value: &Value) -> Result<Trace, TraceRefused> {
    Trace::from_json(value.to_string().as_bytes(), MAP, DRONE)
}

#[test]
fn a_trace_is_read_back_for_its_map_and_its_drone_only() {
    let trace = square();
    let text = trace.to_json().unwrap();
    let read = |map, drone| Trace::from_json(text.as_bytes(), map, drone);
    assert_eq!(read(MAP, DRONE).unwrap(), trace);
    let e = read("b3:autre", DRONE).unwrap_err();
    assert!(matches!(e, TraceRefused::OtherMap(id) if id == "local/carre 1.0.0"));
    let e = read(MAP, "autre").unwrap_err();
    assert!(matches!(e, TraceRefused::OtherDrone(id) if id == "etherfpv.base/essai"));
}

#[test]
fn a_trace_that_cannot_be_followed_is_refused() {
    let good = serde_json::to_value(square()).unwrap();
    read(&good).unwrap();
    type Change = fn(&mut Value);
    let cases: [(&str, Change); 13] = [
        ("arrivée absente", |t| t["approach"] = json!([])),
        ("tour absent", |t| t["points"] = json!([t["points"][0]])),
        ("unitaire", |t| t["points"][1][4] = json!(0.9)),
        ("vitesse négative", |t| t["points"][1][10] = json!(-1)),
        ("recule", |t| t["points"][1][9] = json!(25)),
        ("recule", |t| t["points"][1][11] = json!(5)),
        ("non fermé", |t| t["points"][4][0] = json!(0.01)),
        ("aucun passage", |t| t["passes"] = json!([])),
        ("aucun passage", |t| {
            t["passes"][0]["counted"] = json!(false)
        }),
        ("désordre", |t| t["passes"][0]["point"] = json!(3)),
        ("désordre", |t| t["passes"][0]["point"] = json!(2)),
        ("hors du tour", |t| t["passes"][1]["point"] = json!(4)),
        ("illisible", |t| t["points"][1] = json!([1, 2, 3])),
    ];
    for (why, change) in cases {
        let mut bad = good.clone();
        change(&mut bad);
        let e = read(&bad).unwrap_err().to_string();
        assert!(e.contains(why), "{why} : {e}");
    }
    let mut infinite = square();
    infinite.approach[0].curvature[1] = f64::INFINITY;
    let e = infinite.to_json().unwrap_err().to_string();
    assert!(e.contains("infini"), "{e}");
}

/// Un format futur se dit tel, même si ses champs ont changé.
#[test]
fn an_unknown_format_is_named() {
    for t in [json!({ "format": 2 }), json!({ "format": 0, "points": 3 })] {
        let e = read(&t).unwrap_err();
        assert!(matches!(e, TraceRefused::UnknownFormat(_)), "{e}");
    }
    let mut more = serde_json::to_value(square()).unwrap();
    more["surprise"] = json!(1);
    assert!(matches!(read(&more), Err(TraceRefused::Unreadable(_))));
}

#[test]
fn a_file_is_read_without_following_links_nor_reading_too_much() {
    let dir = std::env::temp_dir().join(format!("trace-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("1.0.0.trace.json");
    fs::write(&file, square().to_json().unwrap()).unwrap();
    assert_eq!(Trace::read(&file, MAP, DRONE).unwrap(), square());
    let link = dir.join("lien.trace.json");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let e = Trace::read(&link, MAP, DRONE).unwrap_err();
    assert!(matches!(e, TraceRefused::Io(_)), "{e}");
    let e = Trace::read(&dir, MAP, DRONE).unwrap_err();
    assert!(matches!(e, TraceRefused::Broken(_)), "{e}");
    // Un trou : la taille sans les octets. Bien plus gros que la mémoire.
    let huge = fs::File::create(&file).unwrap();
    huge.set_len(MAX_TRACE << 12).unwrap();
    let e = Trace::read(&file, MAP, DRONE).unwrap_err();
    assert!(matches!(e, TraceRefused::TooBig), "{e}");
    fs::remove_dir_all(&dir).unwrap();
}
