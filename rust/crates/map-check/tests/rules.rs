//! Chaque règle à sa vraie valeur : juste au-dessus et juste au-dessous du seuil.
mod common;

use common::{block, cable, drone, errors, gate, judged, listed, oval};
use map_check::Checked;
use map_core::{Document, confirm_overrides};
use map_format::{Check, Level};
use serde_json::{Value, json};

fn five(spoil: impl FnOnce(&mut Value)) -> Checked {
    let mut map = oval();
    spoil(&mut map);
    judged(&map, &drone("5inch-6s"))
}

fn has(c: &Checked, level: Level, check: Check, object: &str) -> bool {
    let mut all = c.report.problems.iter();
    all.any(|p| (p.level, p.check, p.object.as_str()) == (level, check, object))
}

/// Portiques à 6 m : le drone monte d'abord, et une plaque à 3 m l'arrête.
#[test]
fn the_climb_is_checked_above_the_free_zone() {
    let high = |m: &mut Value| {
        for k in 0..4 {
            m["course"]["elements"][k]["center_height_m"] = 6.into();
        }
    };
    let c = five(high);
    assert!(c.report.passed(), "{}", listed(&c));
    let c = five(|m| {
        high(m);
        block(m, [20.0, 15.0, 3.0], [2.0, 2.0, 0.1], Value::Null);
    });
    assert!(
        has(&c, Level::Error, Check::Clearance, "fil/bloc"),
        "{}",
        listed(&c)
    );
}

/// Départ derrière le premier portique, tourné vers lui : il faudrait un demi-tour sur place.
#[test]
fn the_way_to_the_first_gate_can_be_flown() {
    let c = five(|m| {
        m["course"]["start"] = json!({ "xy_m": [38.5, 15], "yaw_deg": 180 });
    });
    assert!(
        has(&c, Level::Error, Check::Turn, "course/g1"),
        "{}",
        listed(&c)
    );
}

/// Un portique oublié dans `passes`, mais posé sur le tracé, est traversé quand même.
#[test]
fn a_forgotten_gate_on_the_line_counts() {
    let with = |x: f64, y: f64| {
        five(|m| {
            let mut extra = gate("plus", x, y, 0.0);
            extra["width_m"] = 1.0.into();
            extra["opening_height_m"] = 1.0.into();
            m["course"]["elements"].as_array_mut().unwrap().push(extra);
        })
    };
    // Sur le tour, puis sur l'arrivée depuis le départ.
    for x in [47.0, 28.0] {
        let c = with(x, 15.0);
        assert!(
            has(&c, Level::Error, Check::Opening, "course/plus"),
            "{x} {}",
            listed(&c)
        );
    }
    let c = with(47.0, 27.0);
    assert!(c.report.passed(), "{}", listed(&c));
}

/// Une pièce ajoutée n'est ni un sol, ni une dalle, ni un câble, quel que soit son nom.
#[test]
fn a_name_never_softens_a_rule() {
    for name in ["bloc", "sol", "dalle", "plafond", "c9"] {
        let key = format!("fil/{name}");
        let c = five(|m| {
            // À 60 cm du drone : trop près d'un obstacle, assez loin d'un sol.
            block(m, [47.0, 15.85, 0.0], [0.1, 0.1, 4.0], Value::Null);
            m["overrides"][0]["target"] = key.as_str().into();
        });
        assert!(
            has(&c, Level::Error, Check::Clearance, &key),
            "{name} {}",
            listed(&c)
        );
    }
}

/// Marge au sol de 30 cm, sous le drone de 17,4 cm de rayon.
#[test]
fn the_ground_margin_is_thirty_centimetres() {
    let at = |height: f64| {
        five(|m| {
            let low = json!({ "id": "bas", "kind": "waypoint", "xy_m": [47, 15], "center_height_m": height });
            m["course"]["elements"].as_array_mut().unwrap().push(low);
            let passes = m["course"]["passes"].as_array_mut().unwrap();
            passes.insert(1, json!({ "use": "bas" }));
        })
    };
    let c = at(0.49);
    assert!(c.report.passed(), "{}", listed(&c));
    let c = at(0.46);
    assert_eq!(
        errors(&c),
        [(Check::GroundClearance, "sol")],
        "{}",
        listed(&c)
    );
}

/// Le tour dure 8,95 s : 10 % d'écart passent, plus se dit.
#[test]
fn ten_percent_on_the_duration() {
    let said = |target: f64| {
        let c = five(|m| m["course"]["target_lap_s"] = target.into());
        c.report.problems.first().map(|p| (p.level, p.check))
    };
    assert_eq!(said(9.8), None);
    assert_eq!(said(10.1), Some((Level::Warning, Check::Duration)));
    assert_eq!(said(8.2), None);
    assert_eq!(said(8.0), Some((Level::Error, Check::Duration)));
}

/// Plafond abaissé par une retouche : au-dessus du départ, une dalle est un obstacle.
#[test]
fn a_slab_over_the_start_is_an_obstacle() {
    let text = include_str!("../../../../maps/tests/maison-controle.json");
    let with = |down: f64| {
        let mut house: Value = serde_json::from_str(text).unwrap();
        house["course"]["start"]["xy_m"] = json!([1.5, 4.0]);
        house["overrides"] = json!([{ "id": "o", "op": "move", "target": "maison/e0/p0/plafond",
            "offset_m": [0, 0, -down] }]);
        let mut document = Document::from_json(&house.to_string()).unwrap();
        confirm_overrides(&mut document).unwrap();
        let house = serde_json::from_str(&document.to_json().unwrap()).unwrap();
        let c = judged(&house, &drone("5inch-6s"));
        has(&c, Level::Error, Check::StartSpace, "maison/e0/p0/plafond")
    };
    assert!(with(0.6) && !with(0.2));
}

/// Le 65 mm garde 10 cm sous un plafond, comme au-dessus du sol, et non 15.
#[test]
fn the_small_drone_may_fly_near_a_ceiling() {
    let text = include_str!("../../../../maps/tests/maison-controle.json");
    let under = |gap: f64| {
        let mut house: Value = serde_json::from_str(text).unwrap();
        let top = house["layers"][1]["params"]["ceiling_m"].as_f64().unwrap();
        // Un seul sommet, à égale distance de ses voisins : le tracé y est à plat.
        let peak = top - gap - 0.0513;
        for (k, xy, height) in [
            (1, [6.5, 4.2], 1.9),
            (2, [8.0, 2.9], peak),
            (3, [6.5, 1.6], 1.9),
        ] {
            house["course"]["elements"][k]["xy_m"] = json!(xy);
            house["course"]["elements"][k]["center_height_m"] = height.into();
        }
        let c = judged(&house, &drone("whoop-65-1s"));
        errors(&c).iter().any(|e| e.1.ends_with("/plafond"))
    };
    assert!(!under(0.12) && under(0.08));
}

/// Demi-tour vertical de 3,8 m : trop serré pour un virage, permis à une figure.
#[test]
fn a_figure_has_its_own_limits() {
    let above = |yaw: f64| {
        five(|m| {
            let mut top = gate("g3", 60.0, 15.0, yaw);
            top["center_height_m"] = 5.0.into();
            m["course"]["elements"][2] = top;
        })
    };
    let c = above(180.0);
    assert!(
        !errors(&c).contains(&(Check::Turn, "course/g3")),
        "{}",
        listed(&c)
    );
}

/// En sortie de demi-tour serré, le portique est en vue mais hors de l'image : dit, pas refusé.
#[test]
fn a_gate_out_of_the_picture_is_only_said() {
    let c = five(|m| {
        m["course"]["elements"][2] = gate("g3", 60.0, 21.5, 180.0);
        m["course"]["elements"][3] = gate("g4", 35.0, 21.5, 180.0);
        m["course"]["target_lap_s"] = 6.7.into();
    });
    let said = has(&c, Level::Warning, Check::OutOfView, "course/g3");
    assert!(said && c.report.passed(), "{}", listed(&c));
}

/// Profil expert : ouverture de 90 cm, au lieu de 1,50 m.
#[test]
fn the_expert_opening_is_ninety_centimetres() {
    let narrow = |width: f64| {
        let c = five(|m| {
            m["profile"] = "expert".into();
            m["course"]["elements"][0]["width_m"] = width.into();
        });
        has(&c, Level::Error, Check::Opening, "course/g1")
    };
    assert!(narrow(0.89) && !narrow(0.91));
}

/// Poussée utilisable et vitesse en palier de chaque fiche, calculées une fois et relues ici.
#[test]
fn the_strength_of_each_drone_keeps_a_reserve() {
    for (name, felt, speed) in [
        ("5inch-6s", 6.30, 37.6),
        ("reference-5inch-6s", 5.35, 39.8),
        ("whoop-65-1s", 2.68, 15.2),
    ] {
        let d = drone(name);
        assert!(
            (d.thrust_mps2 / 9.80665 - felt).abs() < 0.02,
            "{name} {}",
            d.thrust_mps2 / 9.80665
        );
        assert!(
            (d.top_speed_mps - speed).abs() < 0.1,
            "{name} {}",
            d.top_speed_mps
        );
    }
}

/// Virage qui déborde du bord : vol possible, mais l'auteur doit le savoir.
#[test]
fn leaving_the_map_is_said() {
    let c = five(|m| m["size_m"] = json!([65, 60]));
    assert!(
        has(&c, Level::Warning, Check::OutsideMap, "course"),
        "{}",
        listed(&c)
    );
    assert!(c.report.passed(), "{}", listed(&c));
}

/// Un câble ajouté par sa couche reste un câble : il s'annonce de loin.
#[test]
fn a_real_cable_is_still_a_cable() {
    let c = five(|m| cable(m, json!([[47, 17.5, 1.2], [50, 17.5, 1.2]])));
    assert!(
        has(&c, Level::Warning, Check::Cable, "piege/c0"),
        "{}",
        listed(&c)
    );
}

/// Portique de 12 m sur un relief : une bosse passe entre le milieu et les bords, et le bord haut
/// peut finir sous terre. Positions trouvées en balayant ce terrain.
#[test]
fn the_ground_is_followed_under_the_whole_gate() {
    let depth = |x: f64, y: f64| {
        let c = five(|m| {
            m["size_m"] = json!([140, 160]);
            m["layers"] = json!([{ "id": "sol", "gen": "terrain.noise",
                                   "params": { "amp_m": 14, "scale_m": 20 } }]);
            let mut wide = gate("g2", x, y, 0.0);
            wide["width_m"] = 12.0.into();
            wide["center_height_m"] = 1.5.into();
            wide["opening_height_m"] = 3.0.into();
            m["course"]["elements"][1] = wide;
        });
        let mut all = c.report.problems.iter();
        let found = all.find(|p| p.check == Check::Opening && p.object == "course/g2");
        found.map(|p| p.measured)
    };
    // Le milieu et les deux bords ne voient rien ici.
    let bump = depth(36.7, 60.0).expect("la bosse n'est pas vue");
    assert!(bump > 0.5 && bump < 1.5, "{bump}");
    // Bord haut sous terre : il ne reste rien, même si le sol repasse plus bas à côté.
    assert_eq!(depth(29.1, 90.0), Some(0.0));
}

fn unplanned(c: &Checked) -> Vec<(&str, f64)> {
    let all = c.report.problems.iter();
    let all = all.filter(|p| (p.level, p.check) == (Level::Error, Check::Unplanned));
    all.map(|p| (p.object.as_str(), p.measured)).collect()
}

/// Parcours de `maps/interieur/maison.json`, sans ses murs : le portique du couloir se passe à
/// l'aller puis au retour. Ôter un des deux passages ne change pas le tracé, qui y passe toujours.
#[test]
fn a_gate_crossed_without_its_pass_is_refused() {
    let points = [
        ("w6", 3.019, 2.675),
        ("w7", 5.278, 2.675),
        ("w8", 5.778, 4.3),
        ("w9", 6.278, 4.3),
        ("w10", 9.011, 4.3),
        ("w11", 9.511, 4.3),
        ("w12", 10.511, 5.935),
        ("w13", 10.011, 6.435),
        ("w14", 9.511, 5.935),
        ("w17", 4.709, 4.3),
        ("w18", 4.209, 4.3),
        ("w19", 4.209, 5.935),
        ("w20", 3.709, 6.435),
        ("w21", 3.209, 5.935),
        ("w22", 3.364, 4.3),
    ];
    let gates = [
        ("salon", 3.019, 3.665, -90),
        ("passage", 3.872, 2.675, 0),
        ("cuisine", 5.278, 3.665, 90),
        ("bain", 10.011, 4.935, 90),
        ("chambre", 3.709, 4.935, 90),
        ("couloir", 7.49, 4.3, 180),
    ];
    let points = points.map(|(id, x, y)| {
        json!({ "id": id, "kind": "waypoint", "xy_m": [x, y], "center_height_m": 1.5 })
    });
    let gates = gates.map(|(id, x, y, yaw)| {
        json!({ "id": id, "kind": "gate", "xy_m": [x, y], "center_height_m": 1.4,
            "width_m": 0.8, "opening_height_m": 1.2, "yaw_deg": yaw })
    });
    let passes = "salon w6 passage w7 cuisine w8 w9 -couloir w10 w11 bain w12 w13 w14 -bain w11 w10 \
                  couloir w17 w18 chambre w19 w20 w21 -chambre w22";
    let without = |removed: &str| {
        let mut map = oval();
        map["course"]["start"] = json!({ "xy_m": [3.019, 4.5], "yaw_deg": -90 });
        map["course"]["elements"] = gates.iter().chain(&points).cloned().collect();
        let kept = passes.split_whitespace().filter(|p| *p != removed);
        let kept = kept.map(|p| match p.strip_prefix('-') {
            Some(id) => json!({ "use": id, "direction": "backward" }),
            None => json!({ "use": p }),
        });
        map["course"]["passes"] = kept.collect();
        judged(&map, &drone("whoop-65-1s"))
    };
    let c = without("");
    assert_eq!(unplanned(&c), [], "{}", listed(&c));
    for (removed, said) in [
        ("-couloir", "en sens backward entre w9 et w10"),
        ("couloir", "en sens forward entre w10 et w17"),
    ] {
        let c = without(removed);
        assert_eq!(unplanned(&c), [("course/couloir", 1.0)], "{}", listed(&c));
        assert!(listed(&c).contains(said), "{}", listed(&c));
    }
}

/// Le tracé passe tout près du bord de l'ouverture, dehors puis dedans, sur le tour, sur l'arrivée
/// depuis le départ, et entre le dernier passage et le premier.
#[test]
fn only_the_opening_counts_everywhere_on_the_way() {
    let half = 1.524 / 2.0;
    let with = |x: f64, y: f64, yaw: f64| {
        let c = five(|m| {
            // Pour le dernier cas : retour de g4 à g1 par un point éloigné.
            let far = json!({ "id": "loin", "kind": "waypoint", "xy_m": [10, 27.5], "center_height_m": 1.2 });
            let all = m["course"]["elements"].as_array_mut().unwrap();
            all.extend([gate("plus", x, y, yaw), far]);
            if yaw == 90.0 {
                let passes = m["course"]["passes"].as_array_mut().unwrap();
                passes.push(json!({ "use": "loin" }));
            }
        });
        unplanned(&c)
            .iter()
            .map(|p| (p.0.to_owned(), p.1))
            .collect::<Vec<_>>()
    };
    let once = [("course/plus".to_owned(), 1.0)];
    for x in [47.0, 28.0] {
        assert_eq!(with(x, 15.0 - half - 0.01, 0.0), [], "{x}");
        assert_eq!(with(x, 15.0 - half + 0.01, 180.0), once, "{x}");
    }
    assert_eq!(with(10.0 + half + 0.1, 27.5, 90.0), []);
    assert_eq!(with(10.0 + half - 0.1, 27.5, 90.0), once);
}

/// Un passage prévu tombe pile dans le plan du portique, un cheveu avant ou après selon l'arrondi,
/// et le premier sert trois fois : arrivée, début et fin du tour. Rien de cela n'est une faute.
#[test]
fn a_planned_pass_is_never_a_fault() {
    let drone = drone("5inch-6s");
    for yaw in 0..90 {
        let mut map = oval();
        let turn = f64::from(yaw) * 4.0 + 0.3;
        let (sin, cos) = libm::sincos(turn.to_radians());
        // L'ovale entier, tourné autour du milieu de la carte.
        let turned = |at: &mut Value| {
            let (x, y) = (
                at[0].as_f64().unwrap() - 47.0,
                at[1].as_f64().unwrap() - 27.5,
            );
            *at = json!([50.0 + x * cos - y * sin, 30.0 + x * sin + y * cos]);
        };
        turned(&mut map["course"]["start"]["xy_m"]);
        map["course"]["start"]["yaw_deg"] = turn.into();
        for e in map["course"]["elements"].as_array_mut().unwrap() {
            turned(&mut e["xy_m"]);
            e["yaw_deg"] = ((e["yaw_deg"].as_f64().unwrap() + turn) % 360.0).into();
        }
        let c = judged(&map, &drone);
        assert_eq!(unplanned(&c), [], "{turn} {}", listed(&c));
    }
}

/// Hangar vide de 24 × 18 m autour du départ et du premier passage, avec ou sans dalle.
fn paved(slab: bool, height: f64) -> Checked {
    five(|m| {
        m["layers"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "hangar", "gen": "building.bando",
            "params": { "xy_m": [15, 6], "bays": [4, 3], "floors": 1, "floor_height_m": 6,
                "openings": 1, "holes": 1, "partitions": 0, "props": 0, "stairs": null,
                "ground_slab": slab } }));
        // Au milieu d'une travée, face aux ouvertures ; puis 12 m tout droit, à la hauteur donnée.
        m["course"]["start"]["xy_m"] = json!([18, 15]);
        for (rank, x) in [24, 36].into_iter().enumerate() {
            let id = format!("bas{rank}");
            let low =
                json!({ "id": id, "kind": "waypoint", "xy_m": [x, 15], "center_height_m": height });
            m["course"]["elements"].as_array_mut().unwrap().push(low);
            let passes = m["course"]["passes"].as_array_mut().unwrap();
            passes.insert(rank, json!({ "use": id }));
        }
        m["course"]["elements"][0]["xy_m"] = json!([48, 15]);
        m["course"]["finish"] = 2.into();
    })
}

/// La dalle du rez-de-chaussée est un sol : on y part, et on la survole d'aussi près que l'herbe.
#[test]
fn a_ground_slab_is_a_floor() {
    let about = |c: &Checked, what: &str| -> Vec<_> {
        let all = errors(c)
            .into_iter()
            .map(|(check, on)| (check, on.to_owned()));
        all.filter(|(_, on)| on == what || on == "start").collect()
    };
    for height in [0.8, 1.2] {
        let c = paved(true, height);
        assert_eq!(about(&c, "hangar/sol"), [], "{height} {}", listed(&c));
        assert_eq!(errors(&c), errors(&paved(false, height)), "{}", listed(&c));
    }
    // Trop bas : la règle est celle du sol, pas celle d'un obstacle.
    let c = paved(true, 0.4);
    let low = (Check::GroundClearance, "hangar/sol".to_owned());
    assert_eq!(about(&c, "hangar/sol"), [low], "{}", listed(&c));
}

/// Une pièce posée par une retouche ne devient pas un sol en prenant son nom.
#[test]
fn a_piece_named_like_the_slab_is_an_obstacle() {
    for name in ["hangar/sol", "hangar/sol/t0_0", "hangar/e0/sol"] {
        let c = five(|m| {
            m["layers"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "id": "hangar", "gen": "building.bando",
                "params": { "xy_m": [2, 45], "bays": [1, 1], "floors": 1 } }));
            // À 60 cm du drone : trop près d'un obstacle, assez loin d'un sol.
            m["overrides"] = json!([{ "id": "o", "op": "add", "target": name,
                "offset_m": [45, -29.15, 0], "size_m": [0.1, 0.1, 4.0] }]);
        });
        assert!(
            has(&c, Level::Error, Check::Clearance, name),
            "{name} {}",
            listed(&c)
        );
    }
}

/// La même ouverture de 30 cm, dans un mur ajouté : le petit drone y passe, pas le 5 pouces.
#[test]
fn a_small_hole_is_judged_by_the_drone() {
    let mut map = oval();
    map["profile"] = "expert".into();
    map["course"]["v_max_mps"] = 6.into();
    map["course"]["target_lap_s"] = 30.into();
    let hole = json!({ "width_m": 0.3, "height_m": 0.3, "bottom_m": 1.05 });
    block(&mut map, [35.0, 15.0, 0.0], [3.0, 0.1, 2.0], hole);
    let g = &mut map["course"]["elements"][0];
    (g["width_m"], g["opening_height_m"]) = (0.3.into(), 0.3.into());
    let small = judged(&map, &drone("whoop-65-1s"));
    assert_eq!(errors(&small), [], "{}", listed(&small));
    let five = judged(&map, &drone("5inch-6s"));
    let found = errors(&five);
    assert!(
        found.contains(&(Check::Opening, "course/g1")),
        "{}",
        listed(&five)
    );
}
