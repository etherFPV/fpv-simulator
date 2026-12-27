use drone_course::{Course, CourseError, Direction, Gate, GateKind, Side, map_hash};

/// Exemple du document de conception, plus un drapeau et une haie.
const EXAMPLE: &str = r#"{
  "schema": 1,
  "start": { "position_m": [0, 0, 0.05], "azimuth_deg": 90 },
  "gates": [
    { "id": "g1", "kind": "gate", "center_m": [0, 20, 1.5], "azimuth_deg": 90, "tilt_deg": 0, "width_m": 1.5, "height_m": 1.5 },
    { "id": "f1", "kind": "flag", "center_m": [5, 30, 1], "azimuth_deg": 0, "tilt_deg": 0, "width_m": 0.6, "height_m": 2, "side": "left" },
    { "id": "h1", "kind": "hurdle", "center_m": [9, 30, 1], "azimuth_deg": 0, "tilt_deg": 0, "width_m": 3, "height_m": 2 }
  ],
  "passes": [{ "gate": "g1", "direction": 1 }, { "gate": "f1", "direction": 1 }, { "gate": "g1", "direction": -1 }],
  "finish": 0,
  "default_laps": 3
}"#;

#[test]
fn reads_the_documented_example() {
    let c = Course::from_json(EXAMPLE).unwrap();
    assert_eq!(c.start.position_m, [0.0, 0.0, 0.05]);
    assert_eq!(c.gates[0].kind, GateKind::Gate);
    assert_eq!(c.gates[1].side, Some(Side::Left));
    assert_eq!(c.passes[2].direction, Direction::Backward);
    assert_eq!(c.default_laps, 3);
}

/// Les nombres doivent revenir au bit près : ils entrent dans l'empreinte.
#[test]
fn round_trip_is_exact() {
    let mut c = Course::from_json(EXAMPLE).unwrap();
    for i in 1..2000 {
        let x = f64::from(i);
        c.start.position_m = [x.sqrt() * 100.0, x.ln() / 7.0, x.sin()];
        assert_eq!(Course::from_json(&c.to_json().unwrap()), Ok(c.clone()));
    }
}

#[test]
fn free_flight_map_has_no_pass() {
    let text = r#"{ "schema": 1, "start": { "position_m": [0, 0, 0], "azimuth_deg": 0 },
        "gates": [], "passes": [], "finish": 0, "default_laps": 1 }"#;
    assert!(Course::from_json(text).is_ok());
}

#[test]
fn malformed_json_is_refused() {
    for (from, to) in [
        (r#""finish": 0"#, r#""finish": 0, "bonus": 1"#),
        (r#""side": "left""#, r#""side": "left", "color": 2"#),
        (r#""side": "left""#, r#""side": "up""#),
        (r#""default_laps": 3"#, r#""default_laps": -3"#),
        (r#""finish": 0,"#, ""),
        (r#""direction": -1"#, r#""direction": 0"#),
        (r#""kind": "hurdle""#, r#""kind": "tunnel""#),
        (r#""width_m": 0.6"#, r#""width_m": 1e999"#),
    ] {
        let bad = EXAMPLE.replacen(from, to, 1);
        assert_ne!(bad, EXAMPLE);
        assert!(
            matches!(Course::from_json(&bad), Err(CourseError::Json(_))),
            "{to}"
        );
    }
}

#[test]
fn future_schema_is_named_even_with_other_fields() {
    let text = r#"{ "schema": 2, "nouveau": true }"#;
    assert_eq!(Course::from_json(text), Err(CourseError::UnknownSchema(2)));
}

#[test]
fn invalid_content_is_refused_and_named() {
    type Break = fn(&mut Course);
    let cases: [(&str, Break); 17] = [
        // Finies, mais sans mesure avec une carte.
        ("start.position_m", |c| c.start.position_m[0] = 1e300),
        ("gates[0].width_m", |c| c.gates[0].width_m = 1e300),
        ("start.position_m", |c| c.start.position_m[1] = f64::NAN),
        ("start.azimuth_deg", |c| c.start.azimuth_deg = 361.0),
        ("gates[0].id", |c| c.gates[0].id.clear()),
        ("gates[2].id", |c| c.gates[2].id = "g1".into()),
        ("gates[0].center_m", |c| {
            c.gates[0].center_m[2] = f64::INFINITY
        }),
        ("gates[0].azimuth_deg", |c| {
            c.gates[0].azimuth_deg = f64::NAN
        }),
        ("gates[0].tilt_deg", |c| c.gates[0].tilt_deg = -91.0),
        ("gates[1].tilt_deg", |c| c.gates[1].tilt_deg = 10.0),
        ("gates[0].width_m", |c| c.gates[0].width_m = 0.0),
        ("gates[0].height_m", |c| c.gates[0].height_m = f64::NAN),
        ("gates[1].side", |c| c.gates[1].side = None),
        ("gates[0].side", |c| c.gates[0].side = Some(Side::Left)),
        ("passes[1].gate", |c| c.passes[1].gate = "absent".into()),
        ("finish", |c| c.finish = 3),
        ("default_laps", |c| c.default_laps = 0),
    ];
    for (expected, break_it) in cases {
        let mut c = Course::from_json(EXAMPLE).unwrap();
        break_it(&mut c);
        match c.to_json() {
            Err(CourseError::Invalid { field, .. }) => assert_eq!(field, expected),
            other => panic!("{expected} : {other:?}"),
        }
    }
    let bad = EXAMPLE.replacen(r#""gate": "f1""#, r#""gate": "f2""#, 1);
    assert!(Course::from_json(&bad).is_err(), "lecture aussi contrôlée");
}

#[test]
fn map_hash_depends_on_both_files_and_their_boundary() {
    let reference = map_hash(b"ab", b"c");
    assert_ne!(reference, map_hash(b"ab", b"d"));
    assert_ne!(reference, map_hash(b"xb", b"c"));
    assert_ne!(reference, map_hash(b"a", b"bc"));
}

/// Un fichier énorme, reçu d'ailleurs, bloquerait le jeu à l'ouverture.
#[test]
fn a_course_has_a_maximum_size() {
    let mut course = Course::from_json(EXAMPLE).unwrap();
    course.passes = vec![course.passes[0].clone(); 10_000];
    course.validate().unwrap();
    course.passes.push(course.passes[0].clone());
    assert!(course.validate().is_err());

    let mut course = Course::from_json(EXAMPLE).unwrap();
    let extra = |i| Gate {
        id: format!("autre-{i}"),
        ..course.gates[0].clone()
    };
    let mut gates = course.gates.clone();
    gates.extend((gates.len()..1_000).map(extra));
    course.gates = gates;
    course.validate().unwrap();
    let mut last = course.gates[0].clone();
    last.id = "de-trop".into();
    course.gates.push(last);
    assert!(course.validate().is_err());
}
