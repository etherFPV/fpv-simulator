//! Ce que sait et décide un adversaire de duel, sans vol : le décor est le bando.
use content_id::ContentId;
use drone_core::World;
use drone_pilot::aim::Eyes;
use drone_pilot::duelist::{Around, Duelist};
use drone_pilot::pilot::Order;
use drone_pilot::route::{ROOM_M, Routes, area, free};
use drone_pilot::sight::{Camera, Watch};
use drone_rules::DuelMode;
use drone_runtime::catalog::ContentCatalog;
use glam::{DQuat, DVec3, dvec3};
use std::path::Path;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const RULES: &str = include_str!("../../drone-headless/essais/duel-bando.toml");

fn bando() -> (World, DuelMode) {
    let base = format!("{ROOT}/extensions/etherfpv.base");
    let catalog = ContentCatalog::open(Path::new(&base)).unwrap();
    let id = ContentId::resolve("bando", "etherfpv.base").unwrap();
    let world = World::from_scene(&catalog.map(&id).unwrap().scene).unwrap();
    let mode = DuelMode::from_toml(RULES, "etherfpv.base").unwrap();
    (world, mode)
}

fn camera() -> Camera {
    Camera::new(DVec3::ZERO, 10.0, 2.09)
}

fn duelist(world: &World, mode: &DuelMode, level: &str, seed: u64) -> Duelist {
    let above = mode.starts[0].ground + DVec3::Z * 2.5;
    let routes = Routes::new(world, area(mode), above);
    let eyes = Eyes::named(level).unwrap();
    let stands = mode.stands.map(|s| s.center_m.into());
    Duelist::new(&eyes, 5.0, camera(), world.clone(), routes, stands, seed)
}

/// Un drone parfait, qui suit la consigne à la lettre.
struct Ghost {
    at: Around,
    pace: f64,
}

impl Ghost {
    fn new(position: DVec3) -> Self {
        let at = Around {
            time_s: 0.0,
            position,
            attitude: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            other: None,
            shot_from: None,
            laser: [0; 4],
            contact: false,
            crashed: false,
        };
        Self { at, pace: 5.0 }
    }

    fn step(&mut self, mind: &mut Duelist) -> Order {
        let order = mind.decide(&self.at);
        self.at.velocity = DVec3::ZERO;
        if let Order::Go { to, look, .. } = order {
            let gap = to - self.at.position;
            self.at.velocity = (gap / 0.01).clamp_length_max(self.pace);
            // Le sol arrête la descente.
            if self.at.contact && gap.z < 0.0 {
                self.at.velocity = DVec3::ZERO;
            }
            let ahead = (look - self.at.position).with_z(0.0);
            if ahead.length() > 0.1 {
                self.at.attitude = DQuat::from_rotation_z(ahead.y.atan2(ahead.x));
            }
        }
        self.at.position += self.at.velocity * 0.01;
        self.at.time_s += 0.01;
        order
    }
}

#[test]
fn a_route_goes_around_the_building_without_touching() {
    let (world, mode) = bando();
    let [from, to] = [0, 1].map(|k| mode.starts[k].ground + DVec3::Z * 2.5);
    assert!(
        world.ray(from, to).is_some(),
        "le hangar sépare les départs"
    );
    let routes = Routes::new(&world, area(&mode), from);
    let path = routes.path(&world, from, |p| p.distance(to) < 2.0);
    assert!(path.len() >= 2 && path.last().unwrap().distance(to) < 2.0);
    let mut here = from;
    for p in &path {
        assert!(free(&world, here, *p, ROOM_M), "{here} {p}");
        here = *p;
    }
    // D'à côté d'un point aussi, dès qu'un point voisin s'atteint sans rien frôler.
    for p in routes.points.iter().step_by(3) {
        for (x, y) in [(0.9, 0.7), (-0.9, 0.7), (0.9, -0.7), (-0.9, -0.7)] {
            let from = *p + dvec3(x, y, 0.5);
            let mut near = routes.points.iter().filter(|q| q.distance(from) < 3.0);
            if near.any(|q| free(&world, from, *q, ROOM_M)) {
                let path = routes.path(&world, from, |q| q.distance(to) < 2.0);
                assert!(free(&world, from, path[0], ROOM_M), "{from} {}", path[0]);
            }
        }
    }
    // Rien sous le sol, ni dans un mur.
    for p in &routes.points {
        let ground = world.ray(*p, *p - DVec3::Z * 30.0);
        assert!(ground.is_some(), "{p} sans sol dessous");
    }
}

#[test]
fn the_camera_only_shows_what_is_ahead_and_open() {
    let wall = World::flat(0.0);
    let c = camera();
    let here = DVec3::Z * 5.0;
    let sees = |to: DVec3| c.sees(&wall, here, DQuat::IDENTITY, here + to);
    assert!(sees(dvec3(10.0, 0.0, 1.0)) && sees(dvec3(10.0, 15.0, 1.0)));
    assert!(!sees(dvec3(-10.0, 0.0, 0.0)) && !sees(dvec3(10.0, 20.0, 1.0)));
    // Demi-hauteur de 44°, autour d'un axe levé de 10°.
    assert!(sees(dvec3(10.0, 0.0, 13.0)) && !sees(dvec3(10.0, 0.0, 15.0)));
    assert!(sees(dvec3(6.0, 0.0, -3.8)) && !sees(dvec3(5.0, 0.0, -4.5)));
    let (world, mode) = bando();
    let [a, b] = [0, 1].map(|k| mode.starts[k].ground + DVec3::Z * 2.5);
    assert!(!c.sees(&world, a, DQuat::IDENTITY, b), "derrière le hangar");
}

/// Rien de plus récent que sa réaction, et une vitesse tirée des seules places vues.
#[test]
fn what_he_knows_is_old() {
    let mut w = Watch::new(0.5);
    let place = |t: f64| DVec3::Y * if t < 1.0 { 0.0 } else { 4.0 * (t - 1.0) };
    for k in 0..=1_200 {
        w.look(1e-3 * f64::from(k), Some(place(1e-3 * f64::from(k))));
    }
    // La cible est partie il y a 0,2 s : il ne le sait pas encore.
    let seen = w.known(1.2).unwrap();
    assert!((seen.at_s - 0.7).abs() < 1e-6 && seen.position == DVec3::ZERO);
    assert_eq!(seen.velocity, DVec3::ZERO);
    for k in 1_201..=2_000 {
        w.look(1e-3 * f64::from(k), Some(place(1e-3 * f64::from(k))));
    }
    let seen = w.known(2.0).unwrap();
    assert!((seen.velocity.y - 4.0).abs() < 1e-6, "{seen:?}");
    // Perdue de vue : la dernière place reste, sans vitesse inventée après une coupure.
    w.look(3.0, None);
    assert!((w.known(3.0).unwrap().at_s - 2.0).abs() < 1e-6);
    w.look(3.1, Some(DVec3::X));
    assert_eq!(w.known(3.6).unwrap().velocity, DVec3::ZERO);
}

/// Il trouve l'autre et le vise ; caché, il va à la dernière place vue, pas à la vraie.
#[test]
fn a_hidden_target_is_sought_where_it_was_seen() {
    let (world, mode) = bando();
    let mut mind = duelist(&world, &mode, "moyen", 1);
    let mut me = Ghost::new(mode.starts[0].ground + DVec3::Z * 2.5);
    let shown = dvec3(43.0, 74.0, 14.0);
    me.at.other = Some(shown);
    let look_there = (shown - me.at.position).with_z(0.0);
    me.at.attitude = DQuat::from_rotation_z(look_there.y.atan2(look_there.x));
    let mut aimed = false;
    for _ in 0..2_000 {
        if let Order::Aim { seen, .. } = me.step(&mut mind) {
            assert!(seen.position.distance(shown) < 1e-9);
            aimed = true;
            break;
        }
    }
    assert!(aimed, "jamais visé : {}", mind.doing());
    // La vraie place passe derrière le hangar.
    me.at.other = Some(mode.starts[1].ground + DVec3::Z * 2.5);
    for _ in 0..300 {
        match me.step(&mut mind) {
            Order::Aim { seen, .. } => assert!(seen.position.distance(shown) < 1e-9),
            Order::Go { look, .. } => assert!(look.distance(shown) < 1e-9, "{look}"),
            order => panic!("{order:?}"),
        }
    }
}

/// Touché, il se met à couvert du tireur, mais pas avant sa réaction.
#[test]
fn a_shot_sends_him_behind_cover() {
    let (world, mode) = bando();
    let mut mind = duelist(&world, &mode, "debutant", 1);
    let mut me = Ghost::new(mode.starts[0].ground + DVec3::Z * 2.5);
    let shooter = dvec3(43.0, 56.0, 13.0);
    assert!(world.ray(shooter, me.at.position).is_none());
    me.step(&mut mind);
    me.at.shot_from = Some(shooter);
    let mut fled_s = None;
    let hit_s = me.at.time_s;
    for _ in 0..340 {
        me.step(&mut mind);
        if mind.doing().starts_with("Flee") {
            fled_s.get_or_insert(me.at.time_s - hit_s);
        }
    }
    let fled_s = fled_s.expect("reste sur place");
    assert!((0.5..0.7).contains(&fled_s), "{fled_s}");
    assert!(world.ray(shooter, me.at.position).is_some());
}

/// Deux hélices bien bridées : il va au stand, s'y pose et y reste ; réparé, il repart. Un stand qui ne
/// répare pas est quitté pour l'autre.
#[test]
fn worn_propellers_send_him_to_a_stand() {
    let (world, mode) = bando();
    let mut mind = duelist(&world, &mode, "moyen", 1);
    let mut me = Ghost::new(mode.starts[0].ground + DVec3::Z * 2.5);
    me.at.laser = [2, 1, 1, 0];
    let mut landed = vec![];
    for k in 0..12_000 {
        if k == 1_000 {
            assert!(landed.is_empty(), "une seule hélice à 0,65");
            me.at.laser = [2, 0, 3, 0];
        }
        me.at.contact = !world.is_clear(me.at.position, 0.15);
        if me.step(&mut mind) == Order::Armed {
            let at = me.at.position;
            let on = |s: &drone_rules::Stand| at.distance(s.center_m.into()) < s.radius_m;
            let stand = mode.stands.iter().position(on).expect("posé ailleurs");
            if landed.last() != Some(&stand) {
                landed.push(stand);
            }
            if landed.len() == 2 {
                break;
            }
        }
    }
    assert_eq!(landed.len(), 2, "{landed:?} {}", mind.doing());
    me.at.laser = [0; 4];
    // Une décision tous les dixièmes de seconde, puis il monte.
    for k in 0..300 {
        me.at.contact = !world.is_clear(me.at.position, 0.15);
        assert!(me.step(&mut mind) != Order::Armed || k < 15);
    }
    assert!(me.at.position.z > mode.stands[landed[1]].center_m[2] + 1.0);
}

/// Cent secondes de ronde et de poursuite : jamais plus près du décor que prévu.
#[test]
fn he_keeps_clear_of_the_walls() {
    let (world, mode) = bando();
    for seed in 1..=3 {
        let mut mind = duelist(&world, &mode, "bon", seed);
        let mut me = Ghost::new(mode.starts[0].ground + DVec3::Z * 2.5);
        let mut gone = 0.0;
        for k in 0..10_000 {
            // L'autre tourne autour du hangar.
            let (s, c) = (0.002 * f64::from(k)).sin_cos();
            me.at.other = Some(dvec3(68.0 + 28.0 * c, 46.0 + 20.0 * s, 13.5));
            let before = me.at.position;
            me.step(&mut mind);
            gone += before.distance(me.at.position);
            let clear = world.is_clear(me.at.position, ROOM_M - 0.05);
            assert!(clear, "{seed} {k} : {} {}", me.at.position, mind.doing());
        }
        assert!(gone > 50.0, "il n'a parcouru que {gone} m");
    }
}
