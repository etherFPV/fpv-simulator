//! Maisons à couloir et leur course : le générateur, puis le contrôle du petit drone.
use drone_params::DroneParams;
use map_check::{Drone, check};
use map_core::{Document, ENGINE, Quality, build, list_objects};
use map_format::Level;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SIZE: [f64; 2] = [12.0, 8.6];
/// Hauteur de vol, au-dessus des tables et des chaises.
const FLIGHT_M: f64 = 1.5;

fn house(seed: u64, course: &Value) -> Value {
    json!({ "schema_version": 1, "id": "maison", "name": "Maison", "seed": seed, "engine": ENGINE,
        "size_m": SIZE, "profile": "standard",
        "layers": [{ "id": "sol", "gen": "terrain.flat" },
            { "id": "maison", "gen": "building.interior", "params": { "size_m": SIZE,
                "ceiling_m": 2.6, "corridor_m": 1.2, "windows": "glass", "furniture": 0.7,
                "rooms": [["living", "kitchen", "bedroom", "bedroom", "bath"]] } }],
        "course": course })
}

/// Demi-tour dans une pièce : rayon, profondeur, sens, décalage du côté libre.
type Turn = (f64, f64, f64, f64);

struct Course {
    elements: Vec<Value>,
    passes: Vec<Value>,
    /// Milieu du couloir.
    hall: f64,
    /// Portique du couloir.
    middle: f64,
}

impl Course {
    fn gate(&mut self, id: &str, at: [f64; 2], yaw: f64) {
        self.elements
            .push(json!({ "id": id, "kind": "gate", "xy_m": at,
            "center_height_m": 1.4, "width_m": 0.8, "opening_height_m": 1.2, "yaw_deg": yaw,
            "bar_m": 0.02 }));
    }

    fn pass(&mut self, id: &str, forward: bool) {
        let direction = if forward { "forward" } else { "backward" };
        self.passes
            .push(json!({ "use": id, "direction": direction }));
    }

    fn way(&mut self, x: f64, y: f64) {
        let id = format!("w{}", self.elements.len());
        self.elements
            .push(json!({ "id": id, "kind": "waypoint", "xy_m": [x, y],
            "center_height_m": FLIGHT_M }));
        self.pass(&id, true);
    }

    /// D'une porte à l'autre, bien droit au milieu du couloir, à travers son portique.
    fn along(&mut self, a: f64, b: f64) {
        let (s, n) = ((b - a).signum(), (b - a).abs());
        let mut points = match n {
            n if n >= 2.4 => vec![a + s * 0.5, a + s, b - s, b - s * 0.5],
            n if n >= 1.5 => vec![a + s * 0.5, f64::midpoint(a, b), b - s * 0.5],
            n if n > 0.5 => vec![f64::midpoint(a, b)],
            _ => vec![],
        };
        let gate = self.middle;
        if a.min(b) < gate && gate < a.max(b) {
            points.retain(|x| (x - gate).abs() > 0.45);
            points.push(gate);
            points.sort_by(|p, q| (s * p).total_cmp(&(s * q)));
        }
        for x in points {
            if x == gate {
                self.pass("couloir", s > 0.0);
            } else {
                self.way(x, self.hall);
            }
        }
    }

    /// Entre par une porte de la rangée nord et ressort par la même.
    fn visit(&mut self, id: &str, door: [f64; 2], room: [f64; 2], turn: Turn) {
        let (r, depth, side, shift) = turn;
        let x = (door[0] + shift)
            .max(room[0] + r + 0.3)
            .min(room[1] - r - 0.3);
        self.pass(id, true);
        self.way(x + side * r, door[1] + depth);
        self.way(x, door[1] + depth + r);
        self.way(x - side * r, door[1] + depth);
        self.pass(id, false);
    }
}

/// Huit passages au moins : salon, cuisine, deux pièces du nord, et le couloir entre elles.
fn course(at: &BTreeMap<String, [f64; 2]>, turn: Turn) -> Value {
    let door = |name: &str| at[&format!("maison/e0/{name}")];
    let (living, passage, kitchen) = (door("p0/cloison"), door("cloison0"), door("p1/cloison"));
    let (bedroom, bath) = (door("p3/cloison"), door("p4/cloison"));
    let split = door("cloison3")[0];
    // Le portique du couloir, au plus loin de toutes les portes.
    let doors = ["p0", "p1", "p2", "p3", "p4"].map(|p| door(&format!("{p}/cloison"))[0]);
    let away = |x: f64| doors.iter().map(|d| (d - x).abs()).fold(f64::MAX, f64::min);
    let spots = (1..40).map(|k| bedroom[0] + (bath[0] - bedroom[0]) * f64::from(k) / 40.0);
    let middle = spots.max_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap();
    let hall = SIZE[1] / 2.0;
    let mut c = Course {
        elements: vec![],
        passes: vec![],
        hall,
        middle,
    };
    c.gate("salon", living, -90.0);
    c.gate("passage", passage, 0.0);
    c.gate("cuisine", kitchen, 90.0);
    c.gate("bain", bath, 90.0);
    c.gate("chambre", bedroom, 90.0);
    c.gate("couloir", [middle, hall], 0.0);

    c.pass("salon", true);
    c.way(living[0].min(passage[0] - 0.8), passage[1]);
    c.pass("passage", true);
    c.way(kitchen[0].max(passage[0] + 0.8), passage[1]);
    c.pass("cuisine", true);
    c.along(kitchen[0], bath[0]);
    c.visit("bain", bath, [split, SIZE[0] - 0.25], turn);
    c.along(bath[0], bedroom[0]);
    c.visit("chambre", bedroom, [0.25, split], turn);
    c.along(bedroom[0], living[0]);
    json!({ "laps": 3, "target_lap_s": 20, "v_max_mps": 3,
        "start": { "xy_m": [living[0], hall + 0.2], "yaw_deg": -90 },
        "elements": c.elements, "passes": c.passes, "finish": 0 })
}

fn whoop() -> Drone {
    let root = env!("CARGO_MANIFEST_DIR");
    let path = "../../../extensions/etherfpv.base/data/drones/whoop-65-1s/physics.toml";
    let text = std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    Drone::new(&DroneParams::from_toml(&text).unwrap()).unwrap()
}

/// Fautes trouvées par le contrôle, vide si la carte est jouable.
fn faults(map: &Value, drone: &Drone) -> Vec<String> {
    let d = Document::from_json(&map.to_string()).unwrap();
    let c = check(&d, &build(&d, Quality::Final).unwrap(), drone);
    let errors = c.report.problems.iter().filter(|p| p.level == Level::Error);
    errors
        .map(|p| format!("{} : {}", p.object, p.message))
        .collect()
}

/// Dans 20 maisons tirées au hasard, une course qui passe huit portes et portiques est jouable.
#[test]
fn twenty_houses_can_be_raced() {
    let drone = whoop();
    let turns = [0.0, 0.5, -0.5].into_iter().flat_map(|shift| {
        [0.5, 0.4].into_iter().flat_map(move |r| {
            [1.0, 1.3]
                .into_iter()
                .flat_map(move |depth| [-1.0, 1.0].map(move |side| (r, depth, side, shift)))
        })
    });
    let turns: Vec<Turn> = turns.collect();
    for seed in 0..20 {
        let empty = json!({ "laps": 1, "target_lap_s": 9.5, "v_max_mps": 3,
            "start": { "xy_m": [1, 4], "yaw_deg": 0 }, "elements": [], "passes": [], "finish": 0 });
        let d = Document::from_json(&house(seed, &empty).to_string()).unwrap();
        let listed = list_objects(&d).unwrap();
        let at = listed
            .into_iter()
            .map(|o| (o.key, [o.position_m[0], o.position_m[1]]));
        let at: BTreeMap<_, _> = at.collect();
        let mut last = vec![];
        let raced = turns.iter().any(|turn| {
            let course = course(&at, *turn);
            let counted = course["passes"].as_array().unwrap().iter();
            let counted = counted.filter(|p| !p["use"].as_str().unwrap().starts_with('w'));
            assert!(counted.count() >= 8, "{seed}");
            last = faults(&house(seed, &course), &drone);
            last.is_empty()
        });
        assert!(raced, "{seed} : {last:?}");
    }
}

#[test]
fn the_published_house_can_be_raced() {
    let map = include_str!("../../../../maps/interieur/maison.json");
    let map = serde_json::from_str(map).unwrap();
    assert_eq!(faults(&map, &whoop()), Vec::<String>::new());
}
