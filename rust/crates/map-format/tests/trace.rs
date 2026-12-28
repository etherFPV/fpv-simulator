//! Un tracé ne se lit que pour sa carte et son drone, et seulement s'il se suit.
use map_format::{MAX_TRACE, Trace, TracePass, TracePoint, TraceRefused};
use serde_json::{Value, json};
use std::fs;

const MAP: &str = "b3:carte";
const DRONE: &str = "drone";

/// Cercle de 10 m de rayon, un point tous les 50 cm environ, parcouru à 5 m/s.
fn circle() -> Trace {
    const COUNT: u32 = 126;
    let at = |k: u32| {
        let turn = f64::from(k % COUNT) * std::f64::consts::TAU / f64::from(COUNT);
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        let along_m = f64::from(k) * 10.0 * std::f64::consts::TAU / f64::from(COUNT);
        TracePoint {
            position_m: [10.0 * c, 10.0 * s, 1.5],
            direction: [-s, c, 0.0],
            curvature: [-0.1 * c, -0.1 * s, 0.0],
            along_m,
            speed_mps: 5.0,
            time_s: along_m / 5.0,
        }
    };
    let pass = |point, element: &str, counted| TracePass {
        point,
        element: element.into(),
        counted,
    };
    // Départ arrêté, 50 cm plus bas.
    let up = |z, along_m, speed_mps, time_s| TracePoint {
        position_m: [10.0, 0.0, z],
        direction: [0.0, 0.0, 1.0],
        curvature: [0.0; 3],
        along_m,
        speed_mps,
        time_s,
    };
    Trace {
        format: 1,
        rules: "1.2.0".into(),
        content_id: "local/cercle".into(),
        version: "1.0.0".into(),
        map_hash: MAP.into(),
        drone_id: "etherfpv.base/essai".into(),
        params_blake3: DRONE.into(),
        approach: vec![up(1.0, 0.0, 0.0, 0.0), up(1.5, 0.5, 5.0, 0.2)],
        points: (0..=COUNT).map(at).collect(),
        passes: vec![pass(0, "g1", true), pass(60, "w1", false)],
    }
}

fn read(value: &Value) -> Result<Trace, TraceRefused> {
    Trace::from_json(value.to_string().as_bytes(), MAP, DRONE)
}

#[test]
fn a_trace_is_read_back_for_its_map_and_its_drone_only() {
    let trace = circle();
    let text = trace.to_json().unwrap();
    let read = |map, drone| Trace::from_json(text.as_bytes(), map, drone);
    assert_eq!(read(MAP, DRONE).unwrap(), trace);
    let e = read("b3:autre", DRONE).unwrap_err();
    assert!(matches!(e, TraceRefused::OtherMap(id) if id == "local/cercle 1.0.0"));
    let e = read(MAP, "autre").unwrap_err();
    assert!(matches!(e, TraceRefused::OtherDrone(id) if id == "etherfpv.base/essai"));
}

#[test]
fn a_trace_that_cannot_be_followed_is_refused() {
    let good = serde_json::to_value(circle()).unwrap();
    read(&good).unwrap();
    type Change = fn(&mut Value);
    let cases: [(&str, Change); 29] = [
        ("arrivée absente", |t| t["approach"] = json!([])),
        ("tour absent", |t| t["points"] = json!([t["points"][0]])),
        ("unitaire", |t| t["points"][1][4] = json!(0.9)),
        ("trop loin", |t| t["points"][1][2] = json!(1e300)),
        ("trop loin", |t| t["points"][1][0] = json!(-10_001)),
        ("trop serré", |t| t["points"][1][8] = json!(101)),
        ("trop serré", |t| t["points"][1][6] = json!(-1e300)),
        ("vitesse impossible", |t| t["points"][1][10] = json!(-1)),
        ("vitesse impossible", |t| t["points"][1][10] = json!(201)),
        ("part pas de zéro", |t| t["points"][0][9] = json!(-1)),
        ("part pas de zéro", |t| t["approach"][0][11] = json!(1e300)),
        ("recule", |t| t["points"][2][9] = json!(0.4)),
        ("recule", |t| t["points"][2][11] = json!(0.05)),
        ("saut", |t| t["points"][1][2] = json!(3)),
        ("distance fausse", |t| t["points"][126][9] = json!(1000)),
        ("distance fausse", |t| t["points"][1][9] = json!(0.1)),
        ("durée fausse", |t| t["points"][126][11] = json!(1000)),
        ("durée fausse", |t| {
            for p in t["points"].as_array_mut().unwrap() {
                p[11] = json!(0);
            }
        }),
        ("à l'envers", |t| t["points"][0][4] = json!(-1)),
        ("drone arrêté", |t| t["points"][5][10] = json!(0)),
        ("drone arrêté", |t| t["points"][0][10] = json!(0)),
        ("drone arrêté", |t| t["approach"][1][10] = json!(0)),
        ("arrivée loin", |t| {
            t["approach"] = json!([[10, 0, 0.4, 0, 0, 1, 0, 0, 0, 0, 0, 0]])
        }),
        ("non fermé", |t| t["points"][126][0] = json!(10.01)),
        ("aucun passage", |t| t["passes"] = json!([])),
        ("aucun passage", |t| {
            t["passes"][0]["counted"] = json!(false)
        }),
        ("désordre", |t| t["passes"][0]["point"] = json!(60)),
        ("hors du tour", |t| t["passes"][1]["point"] = json!(126)),
        ("illisible", |t| t["points"][1] = json!([1, 2, 3])),
    ];
    for (why, change) in cases {
        let mut bad = good.clone();
        change(&mut bad);
        let e = read(&bad).unwrap_err().to_string();
        assert!(e.contains(why), "{why} : {e}");
    }
    let mut infinite = circle();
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
    let mut more = serde_json::to_value(circle()).unwrap();
    more["surprise"] = json!(1);
    assert!(matches!(read(&more), Err(TraceRefused::Unreadable(_))));
}

#[test]
fn a_file_is_read_without_following_links_nor_reading_too_much() {
    let dir = std::env::temp_dir().join(format!("trace-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("1.0.0.trace.json");
    fs::write(&file, circle().to_json().unwrap()).unwrap();
    assert_eq!(Trace::read(&file, MAP, DRONE).unwrap(), circle());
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

/// Un tube sans personne à l'autre bout ferait attendre pour toujours.
#[test]
fn a_pipe_is_refused_at_once() {
    let path = std::env::temp_dir().join(format!("trace-tube-{}", std::process::id()));
    let _ = fs::remove_file(&path);
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.unwrap().success());
    let (done, wait) = std::sync::mpsc::channel();
    let pipe = path.clone();
    std::thread::spawn(move || done.send(Trace::read(&pipe, MAP, DRONE).is_err()));
    let refused = wait.recv_timeout(std::time::Duration::from_secs(5));
    fs::remove_file(&path).unwrap();
    assert_eq!(refused, Ok(true));
}

/// Deux drones, même de noms proches, n'ont jamais le même fichier.
#[test]
fn each_drone_has_its_own_file() {
    let name = |id| Trace::file_name("1.0.0", &content_id::ContentId::new(id).unwrap());
    assert_eq!(
        name("etherfpv.base/5inch-6s"),
        "1.0.0.etherfpv.base+5inch-6s.trace.json"
    );
    assert_ne!(name("a.b/c"), name("a/b.c"));
}
