//! Arène du duel : juste pour les deux joueurs, sans long couloir, sur la carte construite.
use glam::{DQuat, DVec2, DVec3};
use map_core::*;
use std::f64::consts::PI;

const MIDDLE: DVec2 = DVec2::new(32.0, 22.0);
/// Dedans, du centre aux murs.
const HALF: DVec2 = DVec2::new(30.0, 20.0);
const STARTS: [DVec2; 2] = [DVec2::new(7.0, 22.0), DVec2::new(57.0, 22.0)];
const PITS: [DVec2; 2] = [DVec2::new(22.0, 6.0), DVec2::new(42.0, 38.0)];

/// Mur vu de haut, dans le repère du centre de l'arène.
struct Wall {
    key: String,
    at: DVec2,
    along: DVec2,
    half: DVec2,
    low: f64,
    high: f64,
    /// Rebond et frottement.
    touch: [f64; 2],
    net: bool,
}

impl Wall {
    fn local(&self, p: DVec2) -> DVec2 {
        let p = p - self.at;
        DVec2::new(p.dot(self.along), p.dot(self.along.perp()))
    }

    fn distance(&self, p: DVec2) -> f64 {
        (self.local(p).abs() - self.half).max(DVec2::ZERO).length()
    }

    fn corners(&self) -> [DVec2; 4] {
        [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| {
            self.at + self.along * x * self.half.x + self.along.perp() * y * self.half.y
        })
    }

    /// Part de la droite à moins de `room` du mur, coins arrondis.
    fn shadow(&self, from: DVec2, way: DVec2, room: f64) -> Option<[f64; 2]> {
        let (p, d) = (
            self.local(from),
            DVec2::new(way.dot(self.along), way.dot(self.along.perp())),
        );
        let slab = |half: DVec2| {
            let mut t = [f64::NEG_INFINITY, f64::INFINITY];
            for (p, d, half) in [(p.x, d.x, half.x), (p.y, d.y, half.y)] {
                if d.abs() < 1e-9 {
                    if p.abs() > half {
                        return None;
                    }
                } else {
                    let (a, b) = ((-half - p) / d, (half - p) / d);
                    t = [t[0].max(a.min(b)), t[1].min(a.max(b))];
                }
            }
            (t[0] < t[1]).then_some(t)
        };
        let round = |c: DVec2| {
            let to = c - p;
            let (near, off) = (to.dot(d), to.perp_dot(d));
            (off.abs() < room).then(|| {
                let h = (room * room - off * off).sqrt();
                [near - h, near + h]
            })
        };
        let h = self.half;
        [
            slab(h + DVec2::new(room, 0.0)),
            slab(h + DVec2::new(0.0, room)),
            round(h),
            round(-h),
            round(DVec2::new(h.x, -h.y)),
            round(DVec2::new(-h.x, h.y)),
        ]
        .into_iter()
        .flatten()
        .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }
}

fn arena() -> Vec<Wall> {
    let text = include_str!("../../../../maps/duel/arene.json");
    let b = build(&Document::from_json(text).unwrap(), Quality::Final).unwrap();
    let walls = b.scene.instances.iter().filter_map(|i| {
        let key = b.objects[&i.object_id].strip_prefix("arene/")?.to_owned();
        let mesh = &b.scene.meshes[i.mesh as usize];
        let rank = mesh.triangle_materials[0];
        let m = &b.scene.materials[rank as usize];
        let points = &mesh.vertices;
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in points {
            let p = DVec3::from_array(p.map(f64::from));
            (low, high) = (low.min(p), high.max(p));
        }
        let [w, x, y, z] = i.rotation_wxyz;
        let turn = DQuat::from_xyzw(x, y, z, w);
        let center = DVec3::from_array(i.position) + turn * ((low + high) / 2.0);
        Some(Wall {
            key,
            at: center.truncate() - MIDDLE,
            along: (turn * DVec3::X).truncate().normalize(),
            half: ((high - low) / 2.0).truncate(),
            low: i.position[2] + low.z,
            high: i.position[2] + high.z,
            touch: [m.restitution, m.friction],
            net: rank == NET,
        })
    });
    walls.collect()
}

/// Murs des obstacles, sans l'enceinte ni le filet.
fn obstacles() -> Vec<Wall> {
    let mut all = arena();
    all.retain(|w| !w.key.starts_with("mur-") && w.key != "filet");
    all
}

/// Obstacle d'un mur : les deux bras d'une croix n'en font qu'un.
fn name(w: &Wall) -> &str {
    w.key.trim_end_matches("-travers")
}

fn gap(a: &Wall, b: &Wall) -> f64 {
    // Deux rectangles qui ne se croisent pas : le plus court part d'un coin.
    let from = |a: &Wall, b: &Wall| {
        a.corners()
            .into_iter()
            .map(|c| b.distance(c))
            .fold(f64::INFINITY, f64::min)
    };
    from(a, b).min(from(b, a))
}

#[test]
fn walls_and_net_close_the_arena() {
    let all = arena();
    let sides: Vec<_> = all.iter().filter(|w| w.key.starts_with("mur-")).collect();
    assert_eq!(sides.len(), 4);
    let net = all.iter().find(|w| w.key == "filet").unwrap();
    // Tout le tour, coins compris, du sol au filet.
    for k in 0..2000 {
        let turn = 2.0 * PI * f64::from(k) / 2000.0;
        let way = DVec2::from_angle(turn);
        let far = (HALF / way.abs()).min_element() + 0.01;
        let wall = sides.iter().find(|w| w.distance(way * far) < 0.01);
        let wall = wall.unwrap_or_else(|| panic!("trou vers {turn}"));
        assert!(wall.low < 0.0 && wall.high >= net.low, "{}", wall.key);
        assert_eq!(net.distance(way * far), 0.0);
    }
    assert!((net.low - 15.0).abs() < 0.01);
    // Seul le filet laisse passer le jour.
    assert!(all.iter().all(|w| w.net == (w.key == "filet")));
    // Les couloirs se mesurent vus de haut : cela ne vaut que si tout obstacle va du sol au filet.
    for w in all.iter().filter(|w| w.key != "filet") {
        assert!(w.low < 0.0 && w.high >= net.low, "{}", w.key);
    }
}

#[test]
fn half_a_turn_changes_nothing() {
    let all = obstacles();
    let names: std::collections::BTreeSet<_> = all.iter().map(name).collect();
    assert_eq!(names.len(), 12);
    for w in &all {
        let same = |o: &&Wall| {
            let (a, b) = (w.corners(), o.corners());
            a.iter()
                .all(|c| b.iter().any(|d| (*c + *d).length() < 0.01))
                && (w.high - o.high).abs() < 0.01
                // Une autre couleur, mais le même choc.
                && w.touch == o.touch
        };
        assert_eq!(all.iter().filter(same).count(), 1, "{}", w.key);
    }
    for pair in [STARTS, PITS] {
        assert_eq!(pair[0] + pair[1], 2.0 * MIDDLE);
    }
}

#[test]
fn a_drone_fits_everywhere() {
    let all = obstacles();
    for (k, a) in all.iter().enumerate() {
        for b in all[..k].iter().filter(|b| name(a) != name(b)) {
            let gap = gap(a, b);
            assert!(gap >= 3.0, "{} et {} : {gap:.2} m", a.key, b.key);
        }
        // Un contrefort touche le mur ; sinon il y a la place de passer.
        for (axis, side) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
            let rooms = a.corners().map(|c| HALF[axis] - side * c[axis]);
            let room = rooms.into_iter().fold(f64::INFINITY, f64::min);
            assert!(!(0.0..3.0).contains(&room), "{} : {room:.2} m", a.key);
        }
        for p in STARTS.iter().chain(&PITS) {
            let room = a.distance(*p - MIDDLE);
            assert!(room >= 3.0, "{} à {room:.2} m de {p}", a.key);
        }
    }
}

#[test]
fn no_corridor_is_longer_than_the_laser() {
    let all = obstacles();
    // Un départ ne voit pas l'autre, même par une fente.
    let [a, b] = STARTS.map(|s| s - MIDDLE);
    let sight = (b - a).normalize();
    assert!(all.iter().any(|w| w.shadow(a, sight, 0.0).is_some()));
    // Bande libre d'un mètre de large.
    const ROOM: f64 = 0.5;
    let (mut longest, mut place) = (0.0, String::new());
    for k in 0..360 {
        let way = DVec2::from_angle(PI * f64::from(k) / 360.0);
        for j in -360..=360 {
            let from = way.perp() * f64::from(j) * 0.1;
            let mut t = [f64::NEG_INFINITY, f64::INFINITY];
            for axis in 0..2 {
                let half = HALF[axis] - ROOM;
                if way[axis].abs() < 1e-9 {
                    if from[axis].abs() > half {
                        t = [0.0, 0.0];
                    }
                } else {
                    let (a, b) = (
                        (-half - from[axis]) / way[axis],
                        (half - from[axis]) / way[axis],
                    );
                    t = [t[0].max(a.min(b)), t[1].min(a.max(b))];
                }
            }
            if t[1] - t[0] <= longest {
                continue;
            }
            let mut hidden: Vec<_> = all
                .iter()
                .filter_map(|w| w.shadow(from, way, ROOM))
                .collect();
            hidden.push([t[1], t[1]]);
            hidden.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut free = t[0];
            for [start, end] in hidden {
                let run = start.min(t[1]) - free;
                if run > longest {
                    (longest, place) = (
                        run,
                        format!("{}°, {:.1} m du centre", k / 2, 0.1 * f64::from(j)),
                    );
                }
                free = free.max(end);
            }
        }
    }
    assert!(longest <= 30.0, "{longest:.1} m vers {place}");
}
