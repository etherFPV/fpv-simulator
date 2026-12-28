//! Forêt : le couloir reste libre, et déplacer un portique ne ressème que ses alentours.
use glam::{DVec2, DVec3};
use map_core::curve::{Dot, ends, first, nodes, trace};
use map_core::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const WOOD: u32 = 16;

fn gate(id: &str, x: f64, y: f64, yaw: f64) -> Value {
    json!({ "id": id, "kind": "gate", "xy_m": [x, y], "center_height_m": 2.0,
        "width_m": 2.5, "opening_height_m": 2.0, "yaw_deg": yaw })
}

/// Boucle de quatre portiques sur 99,3 × 69,5 m, sol en pente douce.
fn wood(seed: u64, params: Value) -> Value {
    json!({ "schema_version": 1, "id": "bois", "name": "Bois", "seed": seed, "engine": ENGINE,
        "size_m": [99.3, 69.5], "profile": "standard",
        "layers": [{ "id": "sol", "gen": "terrain.noise", "params": { "amp_m": 1 } },
            { "id": "bois", "gen": "vegetation.forest", "params": params }],
        "course": { "laps": 3, "target_lap_s": 15, "v_max_mps": 12,
            "start": { "xy_m": [20, 15], "yaw_deg": 0 },
            "elements": [gate("g1", 35.0, 15.0, 0.0), gate("g2", 70.0, 18.0, 20.0),
                gate("g3", 65.0, 50.0, 180.0), gate("g4", 30.0, 45.0, 180.0)],
            "passes": [{ "use": "g1" }, { "use": "g2" }, { "use": "g3" }, { "use": "g4" }],
            "finish": 0 } })
}

fn made(d: &Value) -> Build {
    build(
        &Document::from_json(&d.to_string()).unwrap(),
        Quality::Final,
    )
    .unwrap()
}

/// Tour et arrivée, d'un pas plus fin que celui du générateur.
fn line(d: &Value, b: &Build) -> Vec<Vec<Dot>> {
    let d = Document::from_json(&d.to_string()).unwrap();
    let nodes = nodes(&d.course.passes, &b.course.gates, &b.waypoints, 1.18);
    let ends = ends(&nodes);
    let mut lap = vec![first(&ends[0])];
    for i in 0..ends.len() {
        trace(&ends[i], &ends[(i + 1) % ends.len()], 0.1, &mut lap);
    }
    vec![lap]
}

struct Trunk {
    at: DVec3,
    /// Le plus grand, à la base.
    radius: f64,
    low: f64,
    high: f64,
}

fn trunks(b: &Build, only: impl Fn(&str) -> bool) -> BTreeMap<String, Trunk> {
    let list = b.scene.instances.iter();
    let list = list.map(|i| (&b.objects[&i.object_id], i));
    list.filter(|(k, _)| k.starts_with("bois/") && only(k))
        .map(|(key, i)| {
            let mesh = &b.scene.meshes[i.mesh as usize];
            assert!(mesh.triangle_materials.iter().all(|m| *m == WOOD), "{key}");
            let of = |f: &dyn Fn(&[f32; 3]) -> f64| mesh.vertices.iter().map(f).collect::<Vec<_>>();
            let most = |v: Vec<f64>| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
            let trunk = Trunk {
                at: DVec3::from_array(i.position),
                radius: most(of(&|v| libm::hypot(v[0].into(), v[1].into()))),
                low: -most(of(&|v| -f64::from(v[2]))),
                high: most(of(&|v| f64::from(v[2]))),
            };
            (key.clone(), trunk)
        })
        .collect()
}

fn standing(key: &str) -> bool {
    !key.contains("/couche/")
}

fn segment(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let t = (p - a).dot(b - a) / (b - a).length_squared();
    p.distance(a + (b - a) * t.clamp(0.0, 1.0))
}

fn nearest(line: &[Vec<Dot>], p: DVec2) -> f64 {
    let dots = line.iter().flatten();
    dots.map(|d| d.position_m.truncate().distance(p))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn the_corridor_the_start_and_the_gates_stay_clear() {
    let mut close = f64::INFINITY;
    for seed in 0..12 {
        // Couloir plus étroit que les portiques, et départ de biais : la vue du premier portique
        // n'est pas l'arrivée. Forêt dense : chaque règle a des arbres à écarter.
        let mut d = wood(seed, json!({ "corridor_m": 2, "density_per_ha": 1000 }));
        d["course"]["start"]["xy_m"] = json!([22, 27]);
        let b = made(&d);
        let line = line(&d, &b);
        let start = DVec3::from_array(b.course.start.position_m).truncate();
        let sight = DVec3::from_array(b.course.gates[0].center_m).truncate();
        for (key, t) in trunks(&b, standing) {
            let p = t.at.truncate();
            let [x, y] = p.to_array();
            let inside = (0.0..=99.3).contains(&x) && (0.0..=69.5).contains(&y);
            assert!(inside, "{seed} : {key} hors de la carte");
            // Un pas de 0,1 m : le vrai tracé passe à moins de 1 mm de ses points.
            let free = nearest(&line, p) - t.radius;
            assert!(free > 1.0 - 2e-3, "{seed} : {key} à {free:.3} m du tracé");
            close = close.min(free);
            assert!(p.distance(start) - t.radius > 2.0 - 2e-3, "{seed} : {key}");
            assert!(
                segment(start, sight, p) - t.radius > 1.0 - 2e-3,
                "{seed} : {key}"
            );
            for g in &b.course.gates {
                let (s, c) = libm::sincos(g.azimuth_deg.to_radians());
                let side = DVec2::new(-s, c) * 1.25;
                let center = DVec3::from_array(g.center_m).truncate();
                let free = segment(center - side, center + side, p) - t.radius;
                assert!(free > 0.3 - 2e-3, "{seed} : {key} touche {}", g.id);
            }
        }
    }
    // Le couloir n'est pas plus large que demandé.
    assert!(close < 1.1, "{close}");
}

#[test]
fn trees_are_as_many_as_asked_and_denser_along_the_corridor() {
    let (mut edge, mut far, mut edge_m2, mut far_m2) = (0.0, 0.0, 0.0, 0.0);
    for seed in 0..12 {
        let d = wood(seed, json!({ "fallen_trunks": 0 }));
        let b = made(&d);
        let line = line(&d, &b);
        for t in trunks(&b, standing).values() {
            let from = nearest(&line, t.at.truncate()) - 1.1;
            // Loin des deux bandes, dont le bord dépend du rayon de chaque tronc.
            if (0.5..2.5).contains(&from) {
                edge += 1.0;
            } else if from > 4.0 {
                far += 1.0;
            }
        }
        for k in 0..7000 {
            let p = DVec2::new(f64::from(k % 100) + 0.5, f64::from(k / 100) + 0.5);
            let from = nearest(&line, p) - 1.1;
            if (0.5..2.5).contains(&from) {
                edge_m2 += 1.0;
            } else if from > 4.0 {
                far_m2 += 1.0;
            }
        }
    }
    let [edge, far] = [edge / edge_m2, far / far_m2].map(|per_m2| 10_000.0 * per_m2);
    assert!(
        (375.0..425.0).contains(&far),
        "{far:.0} arbres par hectare au loin"
    );
    assert!(
        (720.0..880.0).contains(&edge),
        "{edge:.0} arbres par hectare au bord"
    );
}

#[test]
fn moving_a_gate_only_replants_around_it() {
    for seed in 0..6 {
        let params = json!({ "fallen_trunks": 0 });
        let (old, mut new) = (wood(seed, params.clone()), wood(seed, params));
        new["course"]["elements"][2]["xy_m"] = json!([67, 53]);
        let (a, b) = (made(&old), made(&new));
        let (was, is) = (line(&old, &a), line(&new, &b));
        // Le couloir n'a bougé que là où l'ancien tracé et le nouveau s'écartent.
        let moved: Vec<_> = [(&was, &is), (&is, &was)]
            .into_iter()
            .flat_map(|(x, y)| {
                x[0].iter()
                    .map(|d| d.position_m.truncate())
                    .filter(|p| nearest(y, *p) > 1e-2)
            })
            .collect();
        let (a, b) = (trunks(&a, standing), trunks(&b, standing));
        let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
        let (mut same, mut changed) = (0, 0);
        for key in keys {
            if a.get(key).map(|t| t.at) == b.get(key).map(|t| t.at) {
                same += 1;
                continue;
            }
            changed += 1;
            let p = a.get(key).or(b.get(key)).unwrap().at.truncate();
            let far = moved
                .iter()
                .map(|m| m.distance(p))
                .fold(f64::INFINITY, f64::min);
            // Demi-couloir, plus gros tronc, bande serrée, un voisin.
            assert!(far < 1.1 + 0.35 + 3.0 + 2.0, "{seed} : {key} à {far:.1} m");
        }
        assert!(changed > 0 && same > 100, "{same} {changed}");
    }
}

#[test]
fn fallen_trunks_lie_across_and_can_be_flown_over() {
    for seed in 0..12 {
        let d = wood(seed, json!({ "fallen_trunks": 3 }));
        let b = made(&d);
        let line = line(&d, &b);
        let fallen: Vec<_> = b.scene.instances.iter().collect();
        let fallen: Vec<_> = fallen
            .into_iter()
            .filter(|i| b.objects[&i.object_id].starts_with("bois/couche/"))
            .collect();
        assert_eq!(fallen.len(), 3, "{seed}");
        for i in fallen {
            let [w, _, _, z] = i.rotation_wxyz;
            let axis = DVec3::new(w * w - z * z, 2.0 * w * z, 0.0);
            let at = DVec3::from_array(i.position);
            let radius = 0.6 * 0.35;
            let (mut lowest, mut across) = (f64::INFINITY, f64::INFINITY);
            for p in line.iter().flatten() {
                let gap = p.position_m - at;
                let along = gap.dot(axis);
                let over = (gap - axis * along.clamp(-2.6, 2.6)).length() - radius;
                if over < lowest {
                    lowest = over;
                }
                if gap.truncate().length() < 0.2 {
                    across = across.min(p.direction.dot(axis).abs());
                }
            }
            assert!(lowest > 0.98, "{seed} : survolé à {lowest:.2} m");
            assert!(across < 0.05, "{seed} : pas en travers, {across:.2}");
            // Aucun arbre debout planté dedans.
            for (key, t) in trunks(&b, standing) {
                let gap = (t.at - at).truncate();
                let along = gap.dot(axis.truncate()).clamp(-2.6, 2.6);
                let free = (gap - axis.truncate() * along).length() - t.radius - radius;
                assert!(free > -2e-3, "{seed} : {key} dans un tronc couché");
            }
        }
    }
    let mut low = wood(1, json!({ "fallen_trunks": 1 }));
    for e in low["course"]["elements"].as_array_mut().unwrap() {
        e["center_height_m"] = json!(1.2);
    }
    let e = build(
        &Document::from_json(&low.to_string()).unwrap(),
        Quality::Final,
    )
    .unwrap_err();
    assert_eq!(e.path, "layers[1].params.fallen_trunks");
    // La cause, et la bonne : le tracé est trop bas partout.
    assert!(
        e.message.contains("0 places") && e.message.contains("trop bas : 4"),
        "{e:?}"
    );
}

/// Altitude du terrain, lue sur ses triangles.
fn soil(b: &Build) -> impl Fn(DVec2) -> f64 {
    let mut all = vec![];
    for i in &b.scene.instances {
        let key = &b.objects[&i.object_id];
        if key == "sol" || key.starts_with("sol/") {
            let at = DVec3::from_array(i.position);
            let mesh = &b.scene.meshes[i.mesh as usize];
            let point = |v: u32| at + DVec3::from_array(mesh.vertices[v as usize].map(f64::from));
            all.extend(mesh.triangles.iter().map(|t| t.map(point)));
        }
    }
    move |p| {
        let heights = all.iter().filter_map(|[a, b, c]| {
            let [u, v, w] = [*b - *a, *c - *a, p.extend(0.0) - *a];
            let flat = u.truncate().perp_dot(v.truncate());
            let s = w.truncate().perp_dot(v.truncate()) / flat;
            let t = u.truncate().perp_dot(w.truncate()) / flat;
            let in_it = flat != 0.0 && s >= -1e-9 && t >= -1e-9 && s + t <= 1.0 + 1e-9;
            in_it.then_some(a.z + s * u.z + t * v.z)
        });
        heights.fold(f64::NEG_INFINITY, f64::max)
    }
}

/// Les deux bouts d'un tronc couché, le plus gros d'abord.
struct Log {
    key: String,
    ends: [DVec3; 2],
    radii: [f64; 2],
}

fn logs(b: &Build) -> Vec<Log> {
    let list = b.scene.instances.iter();
    let list = list.map(|i| (b.objects[&i.object_id].clone(), i));
    list.filter(|(k, _)| k.starts_with("bois/couche/"))
        .map(|(key, i)| {
            let [w, _, _, z] = i.rotation_wxyz;
            let axis = DVec3::new(w * w - z * z, 2.0 * w * z, 0.0);
            let vertices = &b.scene.meshes[i.mesh as usize].vertices;
            let of = |sign: f64| {
                let far = |v: &&[f32; 3]| f64::from(v[0]) * sign > 0.0;
                let reach = vertices.iter().map(|v| f64::from(v[0]) * sign);
                let round = vertices.iter().filter(far).map(|v| f64::from(v[1]).abs());
                let most = |a: f64, b: f64| a.max(b);
                (sign * reach.fold(0.0, most), round.fold(0.0, most))
            };
            let mut both = [of(-1.0), of(1.0)];
            both.sort_by(|a, b| b.1.total_cmp(&a.1));
            let at = DVec3::from_array(i.position);
            Log {
                key,
                ends: both.map(|(along, _)| at + axis * along),
                radii: both.map(|(_, radius)| radius),
            }
        })
        .collect()
}

/// Un tronc couché n'approche ni portique, ni bâtiment, ni bord, et ne flotte pas.
#[test]
fn fallen_trunks_keep_clear_and_never_float() {
    let mut seen = 0;
    for seed in 0..90 {
        // Relief fort, portiques en biais au milieu des lignes, cabane contre le couloir, bord
        // proche : chaque règle a des places à refuser. Un tronc fin peut croiser un portique par
        // le milieu, bouts au large.
        let thin = seed % 3 == 0;
        let (radius, relief) = if thin { (0.15, 0.4) } else { (0.8, 4.0) };
        let mut d = wood(
            seed,
            json!({ "fallen_trunks": 1, "trunk_radius_m": radius, "density_per_ha": 5 }),
        );
        d["layers"][0]["params"] = json!({ "amp_m": relief, "scale_m": 40 });
        d["layers"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "cabane", "gen": "building.interior",
            "params": { "xy_m": [44, 12 + seed % 4], "size_m": [12, 8] } }));
        for (k, g) in d["course"]["elements"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            g["center_height_m"] = json!(3.0);
            g["yaw_deg"] =
                json!(g["yaw_deg"].as_f64().unwrap() + 15.0 * f64::from(seed as u32 % 5));
            if k == 0 {
                g["xy_m"] = json!([35, 3.0 + f64::from(seed as u32 % 7)]);
            }
        }
        // Un portique décoratif, le long du tracé et là où un tronc tombe.
        let mut beside = gate("decor", 42.0 + f64::from(seed as u32 % 13), 48.5, 90.0);
        beside["width_m"] = json!(if thin { 8.0 } else { 2.5 });
        d["course"]["elements"].as_array_mut().unwrap().push(beside);
        let document = Document::from_json(&d.to_string()).unwrap();
        let Ok(b) = build(&document, Quality::Final) else {
            continue;
        };
        let soil = soil(&b);
        for log in logs(&b) {
            seen += 1;
            let what = format!("{seed} : {}", log.key);
            let (ends, big) = (log.ends.map(DVec3::truncate), log.radii[0]);
            let mut heights = [f64::INFINITY, f64::NEG_INFINITY];
            for k in 0..=100 {
                let share = f64::from(k) / 100.0;
                let p = ends[0].lerp(ends[1], share);
                let inside = p.x >= 0.0 && p.x <= 99.3 && p.y >= 0.0 && p.y <= 69.5;
                assert!(inside, "{what} hors de la carte");
                // Prisme à 12 faces : son dessous est au plus à un rayon de l'axe.
                let radius = log.radii[0] + share * (log.radii[1] - log.radii[0]);
                let under = log.ends[0].z - radius * libm::cos(std::f64::consts::PI / 12.0);
                let ground = soil(p);
                let gap = under - ground;
                assert!(gap < 0.02, "{what} flotte de {gap:.2} m");
                assert!(gap > -2.0 * radius, "{what} enterré");
                heights = [heights[0].min(ground), heights[1].max(ground)];
                for g in &b.course.gates {
                    let (s, c) = libm::sincos(g.azimuth_deg.to_radians());
                    let side = DVec2::new(-s, c) * (g.width_m / 2.0);
                    let center = DVec3::from_array(g.center_m).truncate();
                    let free = segment(center - side, center + side, p) - big;
                    assert!(free > 0.3 - 0.05, "{what} touche {}", g.id);
                }
                let y = 12.0 + f64::from(seed as u32 % 4);
                // Les deux flancs du tronc : son bout peut regarder la cabane.
                let across = (ends[1] - ends[0]).normalize().perp() * big;
                let hut = |q: DVec2| {
                    let out = [(44.0 - q.x).max(q.x - 56.0), (y - q.y).max(q.y - y - 8.0)];
                    libm::hypot(out[0].max(0.0), out[1].max(0.0))
                };
                let free = hut(p + across).min(hut(p - across));
                assert!(free > 0.3 - 0.05, "{what} touche la cabane");
            }
            // Le relief sous lui reste sous un demi-rayon.
            let relief = heights[1] - heights[0];
            assert!(
                relief < 0.5 * big + 0.02,
                "{what} : {relief:.2} m de relief"
            );
        }
    }
    assert!(seen > 60, "{seen}");
}

/// Un portique le long d'un tronc couché : à 20 cm de son écorce, le tronc part ; à 40 cm, il reste.
#[test]
fn a_fallen_trunk_keeps_thirty_centimetres_from_a_gate() {
    let (mut gone, mut kept) = (0, 0);
    for seed in 0..8 {
        let d = wood(seed, json!({ "fallen_trunks": 1 }));
        let first = logs(&made(&d)).remove(0);
        let [a, b] = first.ends.map(DVec3::truncate);
        let (middle, along) = ((a + b) / 2.0, (b - a).normalize());
        let with = |free: f64| {
            let at = middle + along.perp() * (first.radii[0] + free);
            let yaw = libm::atan2(along.y, along.x).to_degrees() - 90.0;
            let mut d = d.clone();
            let beside = gate("decor", at.x, at.y, yaw);
            d["course"]["elements"].as_array_mut().unwrap().push(beside);
            let document = Document::from_json(&d.to_string()).unwrap();
            let made = build(&document, Quality::Final);
            made.is_ok_and(|b| logs(&b).iter().any(|l| l.key == first.key))
        };
        gone += u32::from(!with(0.2));
        kept += u32::from(with(0.4));
    }
    assert_eq!([gone, kept], [8, 8]);
}

/// Le refus compte chaque cause à part, et la hauteur qu'il annonce suffit.
#[test]
fn the_refusal_tells_what_to_change() {
    let asked = |height: f64, ground: Value, radius: f64| {
        let mut d = wood(1, json!({ "fallen_trunks": 4, "trunk_radius_m": radius }));
        d["layers"][0] = ground;
        for e in d["course"]["elements"].as_array_mut().unwrap() {
            e["center_height_m"] = json!(height);
        }
        build(
            &Document::from_json(&d.to_string()).unwrap(),
            Quality::Final,
        )
        .map_err(|e| e.message)
    };
    let number = |message: &str, before: &str| -> f64 {
        let rest = message.split(before).nth(1).unwrap().trim_start();
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
        rest[..end.unwrap_or(rest.len())].parse().unwrap()
    };
    let flat = json!({ "id": "sol", "gen": "terrain.flat" });
    for radius in [0.35, 0.8] {
        let low = asked(1.1, flat.clone(), radius).unwrap_err();
        assert_eq!(number(&low, "trop bas :"), 4.0, "{low}");
        assert_eq!(number(&low, "en pente :"), 0.0, "{low}");
        let enough = number(&low, "il faut");
        assert!(
            asked(enough, flat.clone(), radius).is_ok(),
            "{enough} m : {low}"
        );
        assert!(
            asked(enough - 0.5, flat.clone(), radius).is_err(),
            "{enough} m"
        );
    }
    let hills =
        json!({ "id": "sol", "gen": "terrain.noise", "params": { "amp_m": 4, "scale_m": 40 } });
    let steep = asked(8.0, hills, 0.1).unwrap_err();
    assert_eq!(number(&steep, "trop bas :"), 0.0, "{steep}");
    assert!(number(&steep, "en pente :") >= 1.0, "{steep}");
}

/// De gros troncs ne se touchent pas, et une densité qu'ils ne permettent pas est refusée.
#[test]
fn big_trunks_never_touch() {
    let params = json!({ "trunk_radius_m": 0.8, "density_per_ha": 460, "fallen_trunks": 0 });
    for seed in 0..4 {
        let b = made(&wood(seed, params.clone()));
        let all: Vec<_> = trunks(&b, standing).into_iter().collect();
        for (i, (key, a)) in all.iter().enumerate() {
            for (other, b) in &all[i + 1..] {
                let free = a.at.truncate().distance(b.at.truncate()) - a.radius - b.radius;
                assert!(free > 0.1, "{seed} : {key} et {other} à {free:.2} m");
            }
        }
    }
    let mut dense = params;
    dense["density_per_ha"] = json!(470);
    let e = Document::from_json(&wood(1, dense).to_string()).unwrap_err();
    assert_eq!(e.path, "layers[1].params.density_per_ha");
    assert!(e.message.contains("plus de 462"), "{e:?}");
}

#[test]
fn a_tree_stands_ahead_of_a_turn() {
    let mut seen = 0;
    for seed in 0..12 {
        let d = wood(seed, json!({ "fallen_trunks": 0, "density_per_ha": 1 }));
        let b = made(&d);
        let turns = trunks(&b, |k| k.starts_with("bois/virage/"));
        for (key, t) in &turns {
            let rank: usize = key.rsplit('/').next().unwrap().parse().unwrap();
            let g = &b.course.gates[rank];
            let (s, c) = libm::sincos(g.azimuth_deg.to_radians());
            let gap = t.at.truncate() - DVec3::from_array(g.center_m).truncate();
            assert!(gap.dot(DVec2::new(c, s)) > 0.0, "{key} derrière");
            assert!(gap.perp_dot(DVec2::new(c, s)).abs() < 1e-2, "{key} de côté");
            seen += 1;
        }
    }
    assert!(seen >= 24, "{seen}");
}

#[test]
fn trunks_are_rooted_and_as_tall_as_asked() {
    let d = wood(3, json!({ "clear_trunk_m": 5, "trunk_radius_m": 0.5 }));
    let b = made(&d);
    let all = trunks(&b, standing);
    let radii: std::collections::BTreeSet<_> = all
        .values()
        .map(|t| (t.radius * 100.0).round() as i64)
        .collect();
    assert_eq!(radii.into_iter().collect::<Vec<_>>(), [30, 35, 40, 45, 50]);
    for (key, t) in &all {
        assert!((t.high - 5.0).abs() < 1e-6 && t.low <= -0.5, "{key}");
    }
    let heights: Vec<_> = all.values().map(|t| t.at.z).collect();
    assert!(
        heights.iter().any(|z| (z - heights[0]).abs() > 0.1),
        "sol plat"
    );
    // Quelques maillages partagés, pas un par arbre.
    assert!(b.scene.meshes.len() < 40, "{}", b.scene.meshes.len());
}

#[test]
fn trees_keep_out_of_buildings_and_free_flight_has_no_corridor() {
    let mut d = wood(2, json!({ "density_per_ha": 1000 }));
    d["course"] = json!({ "laps": 0, "target_lap_s": 15, "v_max_mps": 12,
        "start": { "xy_m": [5, 5], "yaw_deg": 0 }, "elements": [], "passes": [], "finish": 0 });
    let hut = json!({ "id": "cabane", "gen": "building.interior",
        "params": { "xy_m": [40, 30], "size_m": [12, 8] } });
    d["layers"].as_array_mut().unwrap().push(hut);
    let all = trunks(&made(&d), |_| true);
    assert!(all.len() > 300 && all.keys().all(|k| standing(k)));
    for (key, t) in all {
        let [x, y, _] = t.at.to_array();
        let out = [(40.0 - x).max(x - 52.0), (30.0 - y).max(y - 38.0)];
        let gap = libm::hypot(out[0].max(0.0), out[1].max(0.0));
        assert!(
            gap - t.radius > 0.3 - 2e-3,
            "{key} à {gap:.2} m de la cabane"
        );
    }
}

/// Les mêmes octets sur toutes les machines. Un changement voulu demande un nouveau numéro de
/// générateur dès qu'une forêt est publiée ; aucune ne l'est au 28/12/2026.
#[test]
fn a_forest_never_changes() {
    let bytes = |seed| made(&wood(seed, json!({}))).scene.to_bytes();
    let hash = |b: &[u8]| blake3::hash(b).to_hex()[..16].to_string();
    assert_eq!(bytes(5), bytes(5));
    assert_ne!(bytes(5), bytes(6));
    assert_eq!(hash(&bytes(5)), "eeba4a6cdd497ceb");
}

#[test]
fn a_bad_forest_is_refused_and_says_where() {
    for (params, path) in [
        (json!({ "corridor_m": 1.1 }), "corridor_m"),
        (json!({ "density_per_ha": 1001 }), "density_per_ha"),
        (json!({ "trunk_radius_m": 0.05 }), "trunk_radius_m"),
        (json!({ "clear_trunk_m": 1 }), "clear_trunk_m"),
        (json!({ "fallen_trunks": 21 }), "fallen_trunks"),
    ] {
        let e = Document::from_json(&wood(1, params).to_string()).unwrap_err();
        assert_eq!(e.path, format!("layers[1].params.{path}"));
    }
    // Sans effet pour l'instant, donc refusé.
    assert!(Document::from_json(&wood(1, json!({ "undergrowth": 0.3 })).to_string()).is_err());
    let mut twice = wood(1, json!({}));
    twice["course"]["passes"][1]["use"] = "g1".into();
    let e = build(
        &Document::from_json(&twice.to_string()).unwrap(),
        Quality::Final,
    )
    .unwrap_err();
    assert_eq!(e.path, "course.passes[1]");
}

fn tops(b: &Build) -> BTreeMap<String, (dscol::Instance, u32)> {
    let list = b.scene.instances.iter();
    let list = list.filter_map(|i| {
        let trunk = b.objects[&i.object_id].strip_suffix("/cime")?;
        let kind = b.scene.meshes[i.mesh as usize].triangle_materials[0];
        Some((trunk.to_owned(), (i.clone(), kind)))
    });
    list.collect()
}

#[test]
fn a_solid_top_stands_on_every_standing_trunk() {
    let (bare, solid) = (json!({}), json!({ "solid_branches": "trunk" }));
    let none = made(&wood(5, json!({ "solid_branches": "none" })));
    assert_eq!(none.scene, made(&wood(5, bare.clone())).scene);
    assert!(tops(&none).is_empty());

    let b = made(&wood(5, solid));
    let wooden = trunks(&b, |k| !k.ends_with("/cime"));
    // Les troncs, debout ou couchés, ne changent ni de place ni de nom.
    let before = trunks(&none, |_| true);
    assert!(wooden.keys().eq(before.keys()));
    let tops = tops(&b);
    assert!(tops.keys().eq(wooden.keys().filter(|k| standing(k))));
    let mut kinds = [0; 6];
    for (key, (i, kind)) in &tops {
        let trunk = &wooden[key];
        assert_eq!(trunk.at, before[key].at);
        let foot = DVec3::from_array(i.position) - trunk.at;
        assert!((foot - DVec3::Z * trunk.high).length() < 2e-3, "{key}");
        assert!(TREES.contains(kind));
        kinds[(kind - TREES.start) as usize] += 1;
        // Le modèle prolonge le haut du tronc, qui fait les trois quarts de sa base.
        assert!((i.scale - 0.75 * trunk.radius / 0.33).abs() < 1e-3, "{key}");
    }
    // Six modèles, à peu près aussi nombreux, et six maillages en tout.
    let fair = tops.len() / 12..tops.len() / 3;
    assert!(kinds.iter().all(|n| fair.contains(n)), "{kinds:?}");
    let meshes: std::collections::BTreeSet<_> = tops.values().map(|(i, _)| i.mesh).collect();
    assert_eq!(meshes.len(), 6);
    // Fermés, faces vers dehors : le volume, signé, est celui d'un tronc de 10 à 15 m.
    for rank in meshes {
        let m = &b.scene.meshes[rank as usize];
        let corner = |v: u32| DVec3::from_array(m.vertices[v as usize].map(f64::from));
        let volume = |t: &[u32; 3]| corner(t[0]).dot(corner(t[1]).cross(corner(t[2]))) / 6.0;
        let whole: f64 = m.triangles.iter().map(volume).sum();
        assert!((0.8..4.0).contains(&whole), "{whole}");
    }
}

#[test]
fn moving_a_gate_keeps_distant_tops() {
    let mut d = wood(5, json!({ "solid_branches": "trunk" }));
    let before = tops(&made(&d));
    d["course"]["elements"][0]["xy_m"] = json!([36.0, 14.0]);
    let after = tops(&made(&d));
    let far = |i: &dscol::Instance| i.position[1] > 45.0;
    let mut same = 0;
    for (key, (i, kind)) in before.iter().filter(|(_, (i, _))| far(i)) {
        if let Some((now, k)) = after.get(key) {
            assert_eq!(
                (now.position, now.rotation_wxyz, now.scale, k),
                (i.position, i.rotation_wxyz, i.scale, kind)
            );
            same += 1;
        }
    }
    assert!(same > 50, "{same}");
}

#[test]
fn leaning_tops_stay_out_of_the_corridor() {
    let (mut close, mut low) = (f64::INFINITY, 0);
    for seed in 0..3 {
        // Troncs courts et portiques hauts : le vol passe entre les cimes.
        let mut d = wood(
            seed,
            json!({ "solid_branches": "trunk", "clear_trunk_m": 2, "corridor_m": 3,
                "density_per_ha": 1000, "trunk_radius_m": 0.2 }),
        );
        for gate in d["course"]["elements"].as_array_mut().unwrap() {
            gate["center_height_m"] = json!(4);
        }
        let b = made(&d);
        let line = line(&d, &b);
        for (key, (i, _)) in tops(&b) {
            let at = DVec3::from_array(i.position);
            let turn = glam::DQuat::from_xyzw(
                i.rotation_wxyz[1],
                i.rotation_wxyz[2],
                i.rotation_wxyz[3],
                i.rotation_wxyz[0],
            );
            let place = |v: &[f32; 3]| at + turn * DVec3::from_array(v.map(f64::from)) * i.scale;
            let all: Vec<_> = b.scene.meshes[i.mesh as usize]
                .vertices
                .iter()
                .map(place)
                .collect();
            // Arêtes le long du tronc : le sommet de même rang, un anneau plus haut.
            // Loin du tracé, rien à voir.
            let foot = line.iter().flatten().map(|d| d.position_m.truncate());
            if !foot.into_iter().any(|p| p.distance(at.truncate()) < 6.0) {
                continue;
            }
            for pair in all[..all.len() - 2].windows(9) {
                for k in 0..=20 {
                    let p = pair[0].lerp(pair[8], f64::from(k) / 20.0);
                    let dots = line.iter().flatten();
                    let dots = dots.filter(|d| (d.position_m.z - p.z).abs() < 0.5);
                    let near = dots.map(|d| d.position_m.truncate().distance(p.truncate()));
                    let near = near.fold(f64::INFINITY, f64::min);
                    // 2 cm : pas du tracé et du contrôle.
                    assert!(near >= 1.5 - 0.02, "{seed} {key} : {near}");
                    close = close.min(near);
                    low += u32::from(near < 3.0);
                }
            }
        }
    }
    // Assez de troncs au bord pour que la règle ait eu de quoi faire.
    assert!(close < 1.6 && low > 500, "{close} {low}");
}

#[test]
fn a_retouched_tree_takes_its_top_along() {
    let mut d = wood(5, json!({ "solid_branches": "trunk" }));
    let before = made(&d);
    let mut keys = tops(&before).into_keys().filter(|k| !k.contains("virage"));
    let (gone, moved, wall) = (
        keys.next().unwrap(),
        keys.next().unwrap(),
        keys.next().unwrap(),
    );
    let document = Document::from_json(&d.to_string()).unwrap();
    let prints: BTreeMap<_, _> = map_core::list_objects(&document)
        .unwrap()
        .into_iter()
        .map(|o| (o.key, o.fingerprint))
        .collect();
    d["overrides"] = json!([
        { "id": "a", "op": "remove", "target": gone, "expect": prints[&gone] },
        { "id": "b", "op": "move", "target": moved, "expect": prints[&moved], "offset_m": [0.5, 0, 0.2] },
        { "id": "c", "op": "replace", "target": wall, "expect": prints[&wall], "size_m": [1, 1, 2] },
    ]);
    let after = made(&d);
    assert!(after.conflicts.is_empty(), "{:?}", after.conflicts);
    let (old, new) = (tops(&before), tops(&after));
    assert!(!new.contains_key(&gone) && !new.contains_key(&wall));
    assert_eq!(new.len(), old.len() - 2);
    let shift =
        DVec3::from_array(new[&moved].0.position) - DVec3::from_array(old[&moved].0.position);
    assert!(
        (shift - DVec3::new(0.5, 0.0, 0.2)).length() < 1e-9,
        "{shift}"
    );
}

#[test]
fn thin_trunks_have_no_solid_top() {
    let refused = |kind: &str, radius: f64| {
        let d = wood(
            5,
            json!({ "solid_branches": kind, "trunk_radius_m": radius }),
        );
        Document::from_json(&d.to_string())
            .and_then(|d| build(&d, Quality::Final))
            .err()
    };
    let e = refused("trunk", 0.19).unwrap();
    assert!(e.to_string().contains("trunk_radius_m"), "{e}");
    assert!(refused("trunk", 0.2).is_none() && refused("none", 0.19).is_none());
}

/// 10 000 passages d'un bord à l'autre d'une grande carte : refusés tout de suite, sans tracer.
#[test]
fn an_endless_lap_is_refused_before_it_is_drawn() {
    let gate = |id: &str, x: u32, yaw: u32| {
        json!({ "id": id, "kind": "gate", "xy_m": [x, 500], "center_height_m": 2.0,
            "width_m": 2.5, "opening_height_m": 2.0, "yaw_deg": yaw })
    };
    let turns = |n: usize| {
        let passes: Vec<_> = (0..n)
            .flat_map(|_| [json!({ "use": "a" }), json!({ "use": "b" })])
            .collect();
        let d = json!({ "schema_version": 1, "id": "long", "name": "Long", "seed": 1, "engine": ENGINE,
            "size_m": [1000, 1000], "profile": "standard",
            "layers": [{ "id": "sol", "gen": "terrain.flat" },
                { "id": "bois", "gen": "vegetation.forest", "params": { "density_per_ha": 10 } }],
            "course": { "laps": 1, "target_lap_s": 60, "v_max_mps": 20,
                "start": { "xy_m": [30, 500], "yaw_deg": 0 },
                "elements": [gate("a", 50, 0), gate("b", 950, 180)], "passes": passes, "finish": 0 } });
        let start = std::time::Instant::now();
        let made = build(
            &Document::from_json(&d.to_string()).unwrap(),
            Quality::Final,
        );
        (
            made.map(|_| ()).map_err(|e| (e.code, e.path)),
            start.elapsed(),
        )
    };
    let (long, spent) = turns(5_000);
    assert_eq!(long, Err((Code::LimitExceeded, "course.passes".into())));
    assert!(spent.as_secs() < 5, "{spent:?}");
}
