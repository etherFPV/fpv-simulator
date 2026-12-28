//! Un drone de duel seul, avec le vrai Betaflight, devant un arbitre qui voit aussi une fausse cible.
use content_id::ContentId;
use drone_bf_link::SitlPaths;
use drone_core::World;
use drone_pilot::seat::{Seat, SeatSetup, Shape};
use drone_rules::{Cone, Duel, DuelDrone, DuelEvent, DuelEvents, DuelMode};
use drone_runtime::catalog::ContentCatalog;
use drone_runtime::{HISTORY, Level};
use glam::DVec3;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const RULES: &str = include_str!("../../drone-headless/essais/duel-bando.toml");

struct Alone {
    seat: Seat,
    duel: Duel,
    mode: Arc<DuelMode>,
    camera: DVec3,
    last_step: u64,
    /// La fausse cible tire quand elle le veut, d'où elle veut.
    shoots: bool,
    news: Vec<(f64, DuelEvent)>,
}

impl Alone {
    fn new(name: &str, seed: u64) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("seul")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let base = format!("{ROOT}/extensions/etherfpv.base");
        let catalog = ContentCatalog::open(Path::new(&base)).unwrap();
        let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
        let drone = ContentId::resolve("5inch-6s", "etherfpv.base").unwrap();
        let drone = catalog.drone(&drone).unwrap();
        let package = catalog.map(&mode.map).unwrap();
        let camera = drone.params.camera.pos_m.into();
        let seat = Seat::launch(SeatSetup {
            params: drone.params,
            betaflight: SitlPaths {
                elf: format!("{ROOT}/external/betaflight/obj/main/betaflight_SITL.elf").into(),
                settings: drone.settings,
                workdir: dir,
            },
            world: World::from_scene(&package.scene).unwrap(),
            world_id: package.map_hash,
            mode: mode.clone(),
            damage: Level::Realistic,
            level: "moyen".into(),
            seed: 1,
            start: 0,
        })
        .unwrap();
        Self {
            seat,
            duel: Duel::new(mode.clone(), Cone::Normal, seed),
            mode,
            camera,
            last_step: 0,
            shoots: false,
            news: vec![],
        }
    }

    /// Un instant, comme le ferait le jeu.
    fn step(&mut self) -> Shape {
        sleep(Duration::from_millis(2));
        let shape = self.seat.tick(None, None).unwrap();
        let s = *self.seat.session.snapshot();
        let last = self.last_step;
        for p in s.poses.iter().filter(|p| p.step > last) {
            self.last_step = p.step;
            let me = shape.drone(&self.mode, self.camera, p.position, p.attitude);
            // Lui aussi part de sa place, puis reste au-dessus du drone.
            let from = if self.duel.view().seats[1].protected {
                self.mode.starts[1].ground
            } else {
                p.position + DVec3::Z * 10.0
            };
            let other = shooter(from, if self.shoots { -DVec3::Z } else { DVec3::Z });
            let mut out = DuelEvents::new();
            self.duel.step(&[me, other], 0, |_, _| true, &mut out);
            if self.duel.view().seats[0].fallen {
                self.duel.ask(0);
            }
            for e in out {
                self.news.push((s.time_s, e));
                match e {
                    DuelEvent::Hit { seat: 0, rotor } => {
                        let (rotor, hits) = rotor.unwrap();
                        self.seat.laser(rotor, hits);
                    }
                    DuelEvent::Repaired { seat: 0, .. } => {
                        (0..4).for_each(|r| self.seat.laser(r, 0))
                    }
                    DuelEvent::Respawn { seat: 0, start } => self.seat.respawn(start).unwrap(),
                    _ => {}
                }
            }
        }
        shape
    }

    fn until(&mut self, limit_s: f64, what: &str, ok: impl Fn(&mut Self, &Shape) -> bool) {
        let limit = self.time_s() + limit_s;
        loop {
            let shape = self.step();
            if ok(self, &shape) {
                return;
            }
            assert!(
                self.time_s() < limit,
                "{what} : {} {:?}",
                self.seat.doing(),
                self.news
            );
        }
    }

    fn time_s(&mut self) -> f64 {
        self.seat.session.snapshot().time_s
    }

    fn height(&mut self) -> f64 {
        self.seat.session.snapshot().poses[HISTORY - 1].position.z
    }
}

fn shooter(at: DVec3, axis: DVec3) -> DuelDrone {
    DuelDrone {
        position: at,
        camera: at,
        axis,
        speed_mps: 1.0,
        armed: true,
        contact: false,
        crashed: false,
        empty_battery: false,
        ready: true,
    }
}

/// Une graine où quatre touches brident deux hélices deux fois.
fn seed_of_two_pairs() -> u64 {
    let mode = Arc::new(DuelMode::from_toml(RULES, "etherfpv.base").unwrap());
    let pairs = |seed: &u64| {
        let mut duel = Duel::new(mode.clone(), Cone::Normal, *seed);
        let at = mode.starts[0].ground;
        for k in 0..12_000 {
            // Les deux passent par leur départ, puis restent en l'air.
            let grounds = [at, mode.starts[1].ground];
            let me = shooter(if k < 2_500 { at } else { at + DVec3::Z }, DVec3::Z);
            let far = if k < 2_500 {
                grounds[1]
            } else {
                at + DVec3::Z * 11.0
            };
            let other = shooter(far, -DVec3::Z);
            duel.step(&[me, other], 0, |_, _| true, &mut DuelEvents::new());
            let mut laser = duel.view().seats[0].laser;
            if laser.iter().sum::<u8>() == 4 {
                laser.sort_unstable();
                return laser == [0, 0, 2, 2];
            }
        }
        false
    };
    (1..200).find(pairs).expect("aucune graine")
}

/// Vraiment posé, moteurs au ralenti, pendant cinq secondes : l'arbitre répare, et il repart.
#[test]
#[ignore = "Betaflight"]
fn he_lands_on_a_stand_is_repaired_and_flies_again() {
    let mut a = Alone::new("stand", seed_of_two_pairs());
    a.until(40.0, "jamais en jeu", |a, _| {
        a.duel.view().seats.iter().all(|s| !s.protected)
    });
    a.shoots = true;
    a.until(20.0, "pas touché", |a, _| {
        a.duel.view().seats[1].score == 4
    });
    a.shoots = false;
    a.until(60.0, "pas réparé", |a, _| {
        let repaired = |(_, e): &(f64, DuelEvent)| matches!(e, DuelEvent::Repaired { .. });
        a.news.iter().any(repaired)
    });
    let ground = a.height();
    a.until(5.0, "ne repart pas", |a, _| a.height() > ground + 1.0);
    assert_eq!(a.seat.session.snapshot().laser, [0; 4]);
    assert!(
        a.seat.shocks.iter().all(|v| *v < 1.0),
        "{:?}",
        a.seat.shocks
    );
    assert_eq!(a.duel.view().seats[0].respawns, 0);
}

/// Sans pales, il touche le décor, armé, sans choc et sans pouvoir partir : trois secondes, puis il se dit
/// tombé et repart avec un drone neuf.
#[test]
#[ignore = "Betaflight"]
fn a_drone_that_cannot_leave_the_ground_asks_for_a_new_one() {
    let mut a = Alone::new("coince", 1);
    a.until(20.0, "jamais prêt", |_, s| s.ready);
    for rotor in 0..4 {
        for blade in 0..3 {
            a.seat.session.wear_blade(rotor, blade, 1.0);
        }
    }
    a.until(40.0, "jamais reparti", |a, _| {
        let again = |(_, e): &(f64, DuelEvent)| matches!(e, DuelEvent::Respawn { seat: 0, .. });
        a.news.iter().any(again)
    });
    let ground = a.mode.starts[1].ground.z;
    a.until(20.0, "ne vole pas", |a, _| a.height() > ground + 2.0);
}
