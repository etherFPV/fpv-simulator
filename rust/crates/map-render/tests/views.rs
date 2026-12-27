//! Images : repère, contenu et répétition.
use drone_params::DroneParams;
use map_check::{Checked, Drone, check};
use map_core::{Build, Document, Quality, build};
use map_render::{Image, RenderError, View, default_views, picture, sheet};
use serde_json::{Value, json};

/// Anneau de 10 portiques ; une haie dans l'angle sud-est, hors du parcours.
fn ring(change: impl FnOnce(&mut Value)) -> (Document, Build, Checked) {
    let text = include_str!("../../../../maps/tests/anneau-10.json");
    let mut map: Value = serde_json::from_str(text).unwrap();
    change(&mut map);
    let sheet =
        include_str!("../../../../extensions/etherfpv.base/data/drones/5inch-6s/physics.toml");
    let drone = Drone::new(&DroneParams::from_toml(sheet).unwrap()).unwrap();
    let d = Document::from_json(&map.to_string()).unwrap();
    let b = build(&d, Quality::Final).unwrap();
    let c = check(&d, &b, &drone);
    (d, b, c)
}

/// Milieu des points d'une couleur proche de l'orange des portiques, en part de l'image.
fn orange(image: &Image, area: impl Fn(f64, f64) -> bool) -> (usize, f64, f64) {
    let (mut n, mut sx, mut sy) = (0, 0.0, 0.0);
    for (k, p) in image.rgb.chunks(3).enumerate() {
        let x = (k % image.width) as f64 / image.width as f64;
        let y = (k / image.width) as f64 / image.height as f64;
        if p[0] > 140 && p[1] < p[0] / 4 * 3 && p[2] < p[1] / 2 && area(x, y) {
            (n, sx, sy) = (n + 1, sx + x, sy + y);
        }
    }
    (n, sx / n.max(1) as f64, sy / n.max(1) as f64)
}

#[test]
fn the_plan_has_north_up_and_east_right() {
    // La même carte, avec puis sans une maison dans l'angle nord-est.
    let plan = |house: bool| {
        let (d, b, c) = ring(|m| {
            if house {
                let params = json!({ "xy_m": [70, 52], "size_m": [8, 6] });
                let layer = json!({ "id": "maison", "gen": "building.interior", "params": params });
                m["layers"].as_array_mut().unwrap().push(layer);
            }
        });
        picture(&d, &b, &c, &View::Plan, [600, 450]).unwrap()
    };
    let (with, without) = (plan(true), plan(false));
    let points = with.rgb.chunks(3).zip(without.rgb.chunks(3)).enumerate();
    let changed: Vec<_> = points
        .filter(|(_, (a, b))| a != b)
        .map(|(k, _)| k)
        .collect();
    assert!(changed.len() > 500, "{} points", changed.len());
    for k in changed {
        let (x, y) = (k % 600, k / 600);
        assert!(x > 450 && y < 120, "{x} {y}");
    }
}

#[test]
fn the_pilot_sees_the_next_gate_ahead() {
    let (d, b, c) = ring(|_| ());
    let image = picture(&d, &b, &c, &View::Fpv { pass: 1 }, [600, 400]).unwrap();
    let (n, x, y) = orange(&image, |x, y| {
        (0.2..0.8).contains(&x) && (0.2..0.8).contains(&y)
    });
    assert!(n > 50, "{n} points");
    assert!((x - 0.5).abs() < 0.2 && (y - 0.5).abs() < 0.2, "{x} {y}");
}

#[test]
fn a_sheet_is_a_png_of_bounded_size_and_never_changes() {
    let (d, b, c) = ring(|m| m["course"]["elements"][3]["width_m"] = 0.5.into());
    let views = default_views(&b, &c);
    let bytes = sheet(&d, &b, &c, &views, "anneau-10@1").unwrap();
    assert_eq!(bytes, sheet(&d, &b, &c, &views, "anneau-10@1").unwrap());
    let reader = png::Decoder::new(std::io::Cursor::new(&bytes));
    let reader = reader.read_info().unwrap();
    let size = (reader.info().width, reader.info().height);
    assert!(size.0 <= 1_400 && size.1 <= 1_400, "{size:?}");

    let none = sheet(&d, &b, &c, &[], "");
    assert_eq!(none, Err(RenderError::Views(0)));
    let absent = sheet(&d, &b, &c, &[View::Fpv { pass: 99 }], "");
    assert_eq!(absent, Err(RenderError::NoPass(99)));
}
