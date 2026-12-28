//! Prépare une poursuite : tracé de la carte, distance de ses portiques et places de reprise.
use drone_core::World;
use drone_course::Course;
use drone_rules::{BadChase, ChaseLevel, ChaseSetup, Dot, Route, Spot};
use glam::{DVec3, dvec3};
use map_format::{Trace, TracePoint};
use std::fmt;

/// Une place de reprise tous les tant de mètres, cherchée autour.
const EVERY_M: f64 = 30.0;
const SEARCH_M: [f64; 11] = [0., 2., -2., 4., -4., 6., -6., 8., -8., 10., -10.];
const ASIDE_M: [f64; 7] = [0., 1., -1., 2., -2., 3., -3.];
/// Du tracé au sol de la place, au plus.
const REACH_M: f64 = 5.0;
/// Libre autour de la place, et jusqu'au tracé.
const FREE_M: f64 = 1.0;
/// Plus grande différence de hauteur du sol sur cette distance [Supposé].
const FLAT_M: f64 = 0.15;
/// Au-dessus du sol, la sphère libre ne le touche pas.
const LIFT_M: f64 = FREE_M + FLAT_M + 0.05;
/// Le sol se lit dans autant de directions.
const RING: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChaseRefused {
    /// Le tracé vient d'une autre version du parcours.
    OtherCourse,
    Unusable(BadChase),
}

impl fmt::Display for ChaseRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherCourse => f.write_str("Le tracé ne suit pas le parcours de cette carte"),
            Self::Unusable(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ChaseRefused {}

/// À faire avant le vol : lit le décor autour de tout le tracé.
pub fn prepare(
    level: ChaseLevel,
    trace: &Trace,
    course: &Course,
    world: &World,
) -> Result<ChaseSetup, ChaseRefused> {
    let counted: Vec<_> = trace.passes.iter().filter(|p| p.counted).collect();
    let names = counted.iter().map(|p| &p.element);
    if !names.eq(course.passes.iter().map(|p| &p.gate)) {
        return Err(ChaseRefused::OtherCourse);
    }
    // Une petite carte est prévue moins vite qu'une grande : le même niveau s'y adapte.
    let planned = trace.points.iter().map(|p| p.speed_mps);
    let level = ChaseLevel {
        speed_mps: level
            .speed_mps
            .min(level.map_share * planned.fold(0.0, f64::max)),
        ..level
    };
    let dots = |l: &[TracePoint]| l.iter().map(dot).collect::<Vec<_>>();
    let (approach, lap) = (dots(&trace.approach), dots(&trace.points));
    let unusable = ChaseRefused::Unusable(BadChase);
    let route = Route::new(&approach, &lap).ok_or(unusable)?;
    let mut along = vec![route.approach_m()];
    for w in lap.windows(2) {
        along.push(along[along.len() - 1] + w[0].at.distance(w[1].at));
    }
    let gates = counted.iter().map(|p| along.get(p.point).copied());
    let gates = gates.collect::<Option<Vec<_>>>().ok_or(unusable)?;
    let start = Spot {
        ground: DVec3::from_array(course.start.position_m),
        yaw: course.start.azimuth_deg.to_radians(),
        along_m: 0.0,
    };
    let spots = spots(&route, start, world);
    ChaseSetup::new(level, &approach, &lap, gates, spots).map_err(ChaseRefused::Unusable)
}

fn dot(p: &TracePoint) -> Dot {
    Dot {
        at: p.position_m.into(),
        direction: p.direction.into(),
        curvature: p.curvature.into(),
    }
}

/// Le départ, puis les places trouvées. Un endroit sans sol convenable n'en a pas.
fn spots(route: &Route, start: Spot, world: &World) -> Vec<Spot> {
    let end = route.approach_m() + route.lap_m();
    let mut all = vec![start];
    let count = (end / EVERY_M).ceil() as u32;
    for wanted in (1..count).map(|k| EVERY_M * f64::from(k)) {
        let last = all[all.len() - 1].along_m;
        let near = SEARCH_M.iter().map(|shift| wanted + shift);
        let near = near.filter(|m| *m > last + 0.5 * EVERY_M && *m < end);
        let mut tried = near.flat_map(|m| ASIDE_M.map(|aside| (m, aside)));
        all.extend(tried.find_map(|(m, aside)| spot(route, world, m, aside)));
    }
    all
}

fn spot(route: &Route, world: &World, along_m: f64, aside_m: f64) -> Option<Spot> {
    let line = route.dot(along_m);
    let ahead = dvec3(line.direction.x, line.direction.y, 0.0).try_normalize()?;
    let above = line.at + DVec3::Z.cross(ahead) * aside_m;
    // Du tracé jusqu'au-dessus de la place, rien ne gêne le décollage.
    let clear = |from: DVec3, to: DVec3| {
        let steps = (from.distance(to) / (0.5 * FREE_M)).ceil().max(1.0) as u32;
        (0..=steps).all(|k| {
            let at = from.lerp(to, f64::from(k) / f64::from(steps));
            world.is_clear(at, FREE_M)
        })
    };
    let floor = |at: DVec3| Some(at.z - world.ray(at, at - DVec3::Z * REACH_M)?);
    let ground = floor(above)?;
    let place = above.with_z(ground);
    let flat = (0..RING).all(|k| {
        let turn =
            glam::DQuat::from_rotation_z(std::f64::consts::TAU * f64::from(k) / f64::from(RING));
        let edge = floor(above + turn * DVec3::X * FREE_M);
        edge.is_some_and(|z| (z - ground).abs() <= FLAT_M)
    });
    let low = place + DVec3::Z * LIFT_M;
    // Un tracé au ras du sol n'a pas besoin de descente.
    let high = above.with_z(above.z.max(low.z));
    let near = place.distance(line.at) <= REACH_M;
    let free = near && flat && clear(low, high) && clear(high, line.at.with_z(high.z));
    free.then_some(Spot {
        ground: place,
        yaw: libm::atan2(ahead.y, ahead.x),
        along_m,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use drone_course::{Direction, Gate, GateKind, Pass, Start};
    use dscol::{Capsule, Instance, Material, Mesh, Scene};
    use map_format::{TRACE_FORMAT, TracePass};

    const RADIUS: f64 = 10.0;

    /// Approche de 20 m vers l'est, puis un cercle de 10 m de rayon, à 2 m du sol. Un portique au
    /// début du tour, un autre en face.
    pub fn round() -> (Trace, Course) {
        let point = |at: DVec3, toward: DVec3, bend: DVec3, along_m| TracePoint {
            position_m: at.into(),
            direction: toward.into(),
            curvature: bend.into(),
            along_m,
            speed_mps: 10.0,
            time_s: along_m / 10.0,
        };
        let approach = (0..=200).map(|k| {
            let x = 0.1 * f64::from(k);
            point(dvec3(x, 0.0, 2.0), DVec3::X, DVec3::ZERO, x)
        });
        let lap = (0..=600).map(|k| {
            let angle = std::f64::consts::TAU * f64::from(k % 600) / 600.0;
            let toward = glam::DQuat::from_rotation_z(angle) * DVec3::X;
            let inward = DVec3::Z.cross(toward);
            let at = dvec3(20.0, RADIUS, 2.0) - RADIUS * inward;
            let along_m = std::f64::consts::TAU * RADIUS * f64::from(k) / 600.0;
            point(at, toward, inward / RADIUS, along_m)
        });
        let pass = |point, element: &str, counted| TracePass {
            point,
            element: element.into(),
            counted,
        };
        let trace = Trace {
            format: TRACE_FORMAT,
            rules: "essai".into(),
            content_id: "essai".into(),
            version: "1.0.0".into(),
            map_hash: String::new(),
            drone_id: "essai".into(),
            params_blake3: String::new(),
            approach: approach.collect(),
            points: lap.collect(),
            passes: vec![
                pass(0, "a", true),
                pass(100, "large", false),
                pass(300, "b", true),
            ],
        };
        let gate = |id: &str, y, azimuth_deg| Gate {
            id: id.into(),
            kind: GateKind::Gate,
            center_m: [20.0, y, 2.0],
            azimuth_deg,
            tilt_deg: 0.0,
            width_m: 2.0,
            height_m: 2.0,
            side: None,
        };
        let pass = |gate: &str| Pass {
            gate: gate.into(),
            direction: Direction::Forward,
        };
        let course = Course {
            schema: 1,
            start: Start {
                position_m: [0.0; 3],
                azimuth_deg: 0.0,
            },
            gates: vec![gate("a", 0.0, 0.0), gate("b", 2.0 * RADIUS, 180.0)],
            passes: vec![pass("a"), pass("b")],
            finish: 0,
            default_laps: 1,
        };
        (trace, course)
    }

    pub fn setup(world: &World) -> ChaseSetup {
        let (trace, course) = round();
        let level = ChaseLevel::named("normal").unwrap();
        prepare(level, &trace, &course, world).unwrap()
    }

    fn places(world: &World) -> Vec<f64> {
        setup(world).spots().iter().map(|s| s.along_m).collect()
    }

    /// Sol carré, à cette altitude, de 100 m de côté, dont l'est commence à `east`.
    fn ground(east: f64, z: f32) -> Scene {
        let corner = |x, y| [x, y, z];
        Scene {
            materials: vec![Material {
                id: 1,
                restitution: 0.3,
                friction: 0.5,
            }],
            meshes: vec![Mesh {
                vertices: vec![
                    corner(-100.0, -50.0),
                    corner(0.0, -50.0),
                    corner(0.0, 50.0),
                    corner(-100.0, 50.0),
                ],
                triangles: vec![[0, 1, 2], [0, 2, 3]],
                triangle_materials: vec![0; 2],
            }],
            instances: vec![Instance {
                mesh: 0,
                object_id: 1,
                position: [east, 0.0, 0.0],
                rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: 1.0,
            }],
            ..Scene::default()
        }
    }

    #[test]
    fn a_place_to_restart_every_thirty_metres() {
        // Sol plat sans fin : les distances voulues, et le départ.
        assert_eq!(places(&World::flat(0.0)), [0.0, 30.0, 60.0]);
        for s in setup(&World::flat(0.0)).spots() {
            assert_eq!(s.ground.z, 0.0);
        }
        // Sol à plus de 5 m sous le tracé : le départ seul.
        assert_eq!(places(&World::flat(-3.5)), [0.0]);
        // Sol à l'ouest de 14 m seulement : rien vers 30 m, où le tour passe à plus de 20 m à l'est.
        let scene = |east| World::from_scene(&ground(east, 0.0)).unwrap();
        assert_eq!(places(&scene(100.0)), [0.0, 30.0, 60.0]);
        let few = setup(&scene(14.0));
        let [_, only] = few.spots() else {
            panic!("{:?}", few.spots())
        };
        // Un mètre de sol tout autour.
        assert!(
            (only.along_m - 60.0).abs() <= 10.0 && only.ground.x <= 13.0,
            "{only:?}"
        );
    }

    #[test]
    fn a_place_to_restart_is_free() {
        // Entre le centre et le bord de la place : le sol lu au bord n'en dit rien.
        let there = setup(&World::flat(0.0)).spots()[1].ground + dvec3(0.5, 0.1, 0.0);
        // Un piquet bas, puis une branche au-dessus.
        for [low, high] in [[0.0, 0.7], [2.5, 6.0]] {
            let mut scene = ground(100.0, 0.0);
            let ends = [low, high].map(|z| (there + DVec3::Z * z).to_array());
            scene.capsules.push(Capsule {
                ends,
                radius: 0.1,
                material: 0,
                object_id: 2,
            });
            let moved = setup(&World::from_scene(&scene).unwrap()).spots()[1];
            assert!(moved.ground.distance(there) >= 0.9, "{low} : {moved:?}");
            assert!((moved.along_m - 30.0).abs() <= 10.0);
        }
    }

    #[test]
    fn a_place_to_restart_is_level_and_near() {
        for (slope_deg, found) in [(5.0f64, true), (12.0, false)] {
            let turn = glam::DQuat::from_rotation_x(slope_deg.to_radians());
            let mut scene = ground(100.0, 0.0);
            scene.instances[0].rotation_wxyz = [turn.w, turn.x, turn.y, turn.z];
            let world = World::from_scene(&scene).unwrap();
            assert_eq!(places(&world).len() > 1, found, "{slope_deg}°");
        }
        // 4,5 m plus bas : 5,4 m du tracé, si la place est de côté.
        let chase = setup(&World::flat(0.0));
        let there = |aside| spot(chase.lead().route(), &World::flat(-2.5), 30.0, aside);
        assert!(there(0.0).is_some() && there(3.0).is_none());
    }

    /// Le tracé d'essai est prévu à 10 m/s.
    #[test]
    fn the_map_limits_the_lead() {
        let (trace, course) = round();
        for (name, speed) in [("facile", 8.0), ("normal", 10.0), ("expert", 11.0)] {
            let level = ChaseLevel::named(name).unwrap();
            let chase = prepare(level, &trace, &course, &World::flat(0.0)).unwrap();
            let got = chase.level().speed_mps;
            assert!((got - speed).abs() < 1e-9, "{name} : {got}");
        }
    }

    #[test]
    fn another_course_is_refused() {
        let level = ChaseLevel::named("normal").unwrap();
        let (trace, mut course) = round();
        course.passes.reverse();
        let made = prepare(level, &trace, &course, &World::flat(0.0));
        assert_eq!(made.err(), Some(ChaseRefused::OtherCourse));
    }
}
