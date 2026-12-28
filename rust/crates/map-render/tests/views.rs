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

/// Maison de contrôle, avec le petit drone.
fn house(change: impl FnOnce(&mut Value)) -> (Document, Build, Checked) {
    let text = include_str!("../../../../maps/tests/maison-controle.json");
    let mut map: Value = serde_json::from_str(text).unwrap();
    change(&mut map);
    let sheet =
        include_str!("../../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml");
    let drone = Drone::new(&DroneParams::from_toml(sheet).unwrap()).unwrap();
    let d = Document::from_json(&map.to_string()).unwrap();
    let b = build(&d, Quality::Final).unwrap();
    let c = check(&d, &b, &drone);
    (d, b, c)
}

fn at(image: &Image, x: usize, y: usize) -> [u8; 3] {
    let k = 3 * (y * image.width + x);
    [image.rgb[k], image.rgb[k + 1], image.rgb[k + 2]]
}

/// Le trait d'échelle, contre la largeur connue d'une maison de 10 m.
#[test]
fn the_scale_bar_tells_the_truth() {
    let (d, b, c) = house(|_| ());
    let image = picture(&d, &b, &c, &View::Plan, [700, 460]).unwrap();
    let sky = [214, 226, 238];
    // Une ligne sans nom ni trait, à mi-hauteur de l'image.
    let row = 60;
    let wide = (0..700).filter(|x| at(&image, *x, row) != sky).count();
    let bar = (12..700)
        .take_while(|x| at(&image, *x, 449) == [20, 24, 32])
        .count();
    let metres = bar as f64 / (wide as f64 / 10.0);
    assert!(
        (metres - 2.0).abs() < 0.05,
        "{metres} m, maison de {wide} points"
    );
}

/// La coupe ôte le toit et noircit les murs coupés ; sous le toit, le tracé est en pointillé.
#[test]
fn a_section_opens_the_roof() {
    let (d, b, c) = house(|_| ());
    let count = |view: View, wanted: fn([u8; 3]) -> bool| {
        let image = picture(&d, &b, &c, &view, [700, 460]).unwrap();
        let all = image.rgb.chunks(3).filter(|p| wanted([p[0], p[1], p[2]]));
        all.count()
    };
    let wall = |p| p == [44, 48, 58];
    let section = View::Section { z_m: 2.0 };
    assert_eq!(count(View::Plan, wall), 0);
    assert!(count(section, wall) > 3_000);
    // Points du trait seul, bleu à rouge : les étiquettes, noires et blanches, ne comptent pas.
    let bare = Checked {
        line: Default::default(),
        ..c.clone()
    };
    let drawn = |view: View| {
        let [with, without] = [&c, &bare].map(|c| picture(&d, &b, c, &view, [700, 460]).unwrap());
        let pairs = with.rgb.chunks(3).zip(without.rgb.chunks(3));
        let line = |p: &[u8]| p[0].max(p[2]) > p[1].saturating_add(60);
        pairs.filter(|(a, b)| a != b && line(a)).count()
    };
    let (hidden, seen) = (drawn(View::Plan), drawn(section));
    assert!(hidden > 300 && 3 * hidden < seen, "{hidden} {seen}");
}

/// Le numéro d'un problème est écrit à sa place.
#[test]
fn problems_are_numbered_where_they_are() {
    let (d, b, c) = ring(|m| {
        m["course"]["elements"][5]["width_m"] = 0.5.into();
        m["course"]["target_lap_s"] = 9.3.into();
    });
    assert_eq!(c.report.problems.len(), 1);
    let [x, y, _] = c.report.problems[0].position_m;
    let image = picture(&d, &b, &c, &View::Plan, [700, 460]).unwrap();
    let [w, h] = d.size_m;
    let scale = (660.0 / w).min(400.0 / h);
    let px = (350.0 + (x - w / 2.0) * scale).round() as usize;
    let py = (238.0 - (y - h / 2.0) * scale).round() as usize;
    // Le chiffre 1, clair sur un disque rouge.
    let digit = [
        "  1  ", " 11  ", "  1  ", "  1  ", "  1  ", "  1  ", " 111 ",
    ];
    let ink = [[208, 20, 32], [250, 250, 248]];
    let reads = |dx: usize, dy: usize| {
        digit.iter().enumerate().all(|(row, line)| {
            let mut line = line.chars().enumerate();
            line.all(|(column, c)| {
                at(&image, px + dx - 3 + column, py + dy - 4 + row) == ink[usize::from(c == '1')]
            })
        })
    };
    // À un point près : l'arrondi.
    let found = (0..9).any(|k| reads(k % 3, k / 3));
    assert!(found, "pas de 1 en {px} {py}");
}

#[test]
fn a_section_shows_walls_whatever_their_foot() {
    // Pied enterré, au ras du sol, puis au-dessus : trois murs coupés, donc trois fois la même tache.
    let dark = |foot: f64| {
        let (d, b, c) = ring(|m| {
            m["layers"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "fil", "gen": "cable.span",
                "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
            // Un toit posé sur le mur, comme le filet d'une arène.
            m["overrides"] = json!([{ "id": "mur", "op": "add", "target": "fil/mur",
                "offset_m": [3, 0, foot - 1.0], "size_m": [4, 1, 5] },
                { "id": "toit", "op": "add", "target": "fil/toit",
                "offset_m": [3, 0, foot + 4.0], "size_m": [4, 1, 0.1] }]);
        });
        let image = picture(&d, &b, &c, &View::Section { z_m: 2.0 }, [400, 400]).unwrap();
        image.rgb.chunks(3).filter(|p| *p == [44, 48, 58]).count()
    };
    let above = dark(0.5);
    assert!(above > 50, "{above}");
    assert_eq!([dark(0.0), dark(-0.5)], [above; 2]);
}

#[test]
fn a_net_hides_nothing_from_above() {
    // L'arène du duel : ses murs touchent son filet.
    let plan = |roof: Option<&str>| {
        let (d, b, c) = ring(|m| {
            let text = include_str!("../../../../maps/duel/arene.json");
            *m = serde_json::from_str(text).unwrap();
            let pieces = m["overrides"].as_array_mut().unwrap();
            let net = pieces.iter().position(|p| p["id"] == "filet").unwrap();
            match roof {
                Some(material) => pieces[net]["material"] = material.into(),
                None => drop(pieces.remove(net)),
            }
        });
        let image = picture(&d, &b, &c, &View::Plan, [300, 300]).unwrap();
        // Mur ou sol : la teinte de deux murs qui se chevauchent n'est pas fixée.
        let ground = image.rgb[..3].to_vec();
        let walls = image.rgb.chunks(3).map(|p| p != ground);
        walls.collect::<Vec<_>>()
    };
    let bare = plan(None);
    let changed = |roof| {
        let with = plan(Some(roof));
        with.iter().zip(&bare).filter(|(a, b)| a != b).count()
    };
    assert_eq!(changed("net"), 0);
    assert!(changed("steel") > 10_000);
}

#[test]
fn a_section_fills_crossed_walls() {
    // La croix entière est la réunion de ses deux bras.
    let dark = |arms: &[(&str, f64)]| {
        let (d, b, c) = ring(|m| {
            m["layers"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "fil", "gen": "cable.span",
                "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
            let arm = |(id, yaw): &(&str, f64)| {
                json!({ "id": id, "op": "add", "target": format!("fil/{id}"),
                    "offset_m": [4, 1, -1.5], "size_m": [10, 1, 6], "yaw_deg": yaw })
            };
            m["overrides"] = arms.iter().map(arm).collect();
        });
        let image = picture(&d, &b, &c, &View::Section { z_m: 2.0 }, [600, 600]).unwrap();
        let dark = image.rgb.chunks(3).map(|p| p == [44, 48, 58]);
        dark.collect::<Vec<_>>()
    };
    let arms = [("a", 20.0), ("b", 110.0)];
    let (one, other, both) = (dark(&arms[..1]), dark(&arms[1..]), dark(&arms));
    let wrong = (0..both.len()).filter(|k| both[*k] != (one[*k] || other[*k]));
    assert_eq!(wrong.count(), 0);
}

#[test]
fn the_line_under_a_net_stays_plain() {
    // Un tracé caché est dessiné en pointillé, plus fin.
    let plan = |roof: Option<&str>| {
        let (d, b, c) = ring(|m| {
            m["layers"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "fil", "gen": "cable.span",
                "params": { "points": [[5, 5, 1], [6, 5, 1]], "poles": false } }));
            if let Some(material) = roof {
                m["overrides"] = json!([{ "id": "toit", "op": "add", "target": "fil/toit",
                    "offset_m": [30, 25, 11], "size_m": [60, 60, 0.1], "material": material }]);
            }
        });
        picture(&d, &b, &c, &View::Plan, [300, 300]).unwrap().rgb
    };
    assert!(plan(Some("net")) == plan(None));
    assert!(plan(Some("steel")) != plan(None));
}
