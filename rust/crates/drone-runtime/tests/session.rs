//! Session complète avec le vrai Betaflight : `scripts/verifier.sh complet`.
use drone_bf_link::SitlPaths;
use drone_core::{Environment, World};
use drone_params::DroneParams;
use drone_runtime::*;
use glam::DVec3;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

const ARM_LINE: &str = "aux 0 0 0 1700 2100 0 0";

fn sticks(arm_channel: usize, arm: u16, throttle: u16) -> [u16; 16] {
    let mut c = [1000; 16];
    c[..4].copy_from_slice(&[1500, 1500, throttle, 1500]);
    c[5] = 2000;
    c[arm_channel] = arm;
    c
}

struct Flight {
    session: Session,
    rc: Arc<Mutex<Option<[u16; 16]>>>,
    workdir: PathBuf,
    seen: Vec<EventKind>,
}

impl Flight {
    /// `arm_line` remplace la plage d'armement des réglages livrés.
    fn start(name: &str, arm_line: &str) -> Self {
        Self::start_in_wind(name, arm_line, DVec3::ZERO)
    }

    fn start_in_wind(name: &str, arm_line: &str, wind: DVec3) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let workdir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&workdir);
        std::fs::create_dir_all(&workdir).unwrap();
        let settings = std::fs::read_to_string(
            root.join("extensions/etherfpv.base/data/drones/5inch-6s/betaflight.txt"),
        );
        let settings = settings.unwrap();
        assert!(settings.contains(ARM_LINE));
        let drone = std::fs::read_to_string(
            root.join("extensions/etherfpv.base/data/drones/5inch-6s/physics.toml"),
        )
        .unwrap();
        let rc = Arc::new(Mutex::new(Some(sticks(4, 1000, 1000))));
        let source = rc.clone();
        let session = Session::start(
            SessionConfig {
                sim: SimConfig {
                    params: DroneParams::from_toml(&drone).unwrap(),
                    world: World::flat(0.0),
                    env: Environment::default(),
                    wind,
                    start: Pose {
                        ground: DVec3::ZERO,
                        yaw: 0.3,
                    },
                    seed: 1,
                    damage: Level::Off,
                },
                world_id: [0; 32],
                gates: Vec::new(),
                betaflight: SitlPaths {
                    elf: root.join("external/betaflight/obj/main/betaflight_SITL.elf"),
                    settings: settings.replace(ARM_LINE, arm_line),
                    workdir: workdir.join("sitl"),
                },
            },
            Box::new(move |_: &RcView| *source.lock().unwrap()),
        );
        Self {
            session: session.unwrap(),
            rc,
            workdir,
            seen: Vec::new(),
        }
    }

    fn set(&self, channels: Option<[u16; 16]>) {
        *self.rc.lock().unwrap() = channels;
    }

    fn wait(&mut self, seconds: f64, done: impl Fn(&Snapshot, &[EventKind]) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            let new = self.session.poll_events();
            self.seen.extend(new.into_iter().map(|e| e.kind));
            if done(self.session.snapshot(), &self.seen) {
                return true;
            }
            sleep(Duration::from_millis(2));
        }
        false
    }

    fn take_off(&mut self) {
        assert!(
            self.wait(20.0, |s, _| s.fc.seq > 0 && s.fc.blocks.is_empty()),
            "{:?}",
            self.seen
        );
        self.set(Some(sticks(4, 2000, 1000)));
        assert!(self.wait(3.0, |s, _| s.fc.armed));
        self.set(Some(sticks(4, 2000, 1450)));
        assert!(self.wait(3.0, |s, _| s.poses[7].position.z > 0.5));
    }

    fn signal(&self, signal: &str) {
        let pid = std::fs::read_to_string(self.workdir.join("sitl/betaflight.pid")).unwrap();
        let pid = pid.split(' ').next().unwrap();
        assert!(
            Command::new("kill")
                .args([signal, pid])
                .status()
                .unwrap()
                .success()
        );
    }
}

fn phase(p: Phase) -> impl Fn(&Snapshot, &[EventKind]) -> bool {
    move |_, seen| seen.contains(&EventKind::Phase(p))
}

/// Le jeu ne saurait pas désarmer : la réapparition laisserait un drone armé.
#[test]
#[ignore = "vrai Betaflight"]
fn arming_elsewhere_than_aux1_high_never_flies() {
    let mut flights = Vec::new();
    for (name, line, channel, on) in [
        ("aux3", "aux 0 0 2 1700 2100 0 0", 6, 2000),
        ("aux1-bas", "aux 0 0 0 900 1300 0 0", 4, 1000),
    ] {
        let off = 3000 - on;
        let mut f = Flight::start(name, line);
        f.set(Some(sticks(channel, off, 1000)));
        let told = f.wait(20.0, |_, seen| {
            seen.iter()
                .any(|e| matches!(e, EventKind::Settings(p) if p[0].name == "voie d'armement"))
        });
        assert!(told, "{name} : {:?}", f.seen);
        f.wait(1.5, |_, _| false);
        f.set(Some(sticks(channel, on, 1000)));
        assert!(!f.wait(1.5, |s, _| s.fc.armed), "{name} : armé");
        flights.push(f.seen);
    }
}

#[test]
#[ignore = "vrai Betaflight"]
fn pause_freeze_and_respawn_are_reported() {
    let mut f = Flight::start("phases", ARM_LINE);
    f.take_off();
    f.seen.clear();
    f.session.set_paused(true);
    assert!(f.wait(0.2, phase(Phase::Paused)));
    f.wait(0.1, |_, _| false);
    let seq = f.session.snapshot().fc.seq;
    f.wait(1.0, |_, _| false);
    assert_eq!(
        f.session.snapshot().fc.seq,
        seq,
        "questions pendant la pause"
    );
    f.session.set_paused(false);
    assert!(f.wait(0.2, phase(Phase::Flying)));

    // Réapparition demandée pendant un gel : aussi rapide qu'une autre.
    f.signal("-STOP");
    assert!(f.wait(1.0, phase(Phase::Frozen)));
    f.session.reset();
    assert!(f.wait(0.2, phase(Phase::Respawning)));
    f.seen.clear();
    f.signal("-CONT");
    f.set(Some(sticks(4, 2000, 1450)));
    assert!(f.wait(1.0, phase(Phase::Flying)), "{:?}", f.seen);
    // Interrupteur resté levé : le drone ne repart pas.
    f.wait(0.5, |_, _| false);
    let s = *f.session.snapshot();
    assert!(!s.fc.armed && s.poses[7].position.z < 0.1);
}

#[test]
#[ignore = "vrai Betaflight"]
fn respawning_without_radio_disarms_at_once() {
    let mut f = Flight::start("sans-radio", ARM_LINE);
    f.take_off();
    f.set(None);
    f.session.reset();
    f.seen.clear();
    assert!(f.wait(3.0, phase(Phase::Flying)));
    assert!(f.wait(0.15, |s, _| !s.fc.armed));
}

/// Vent illisible : la cause est dite, sans accuser Betaflight, et le vol reprend ensuite.
#[test]
#[ignore = "vrai Betaflight"]
fn an_impossible_state_is_told_and_leaves_the_flight_usable() {
    let mut f = Flight::start_in_wind("impossible", ARM_LINE, DVec3::NAN);
    let told =
        |_: &Snapshot, seen: &[EventKind]| seen.contains(&EventKind::Unstable(Phase::Respawning));
    assert!(f.wait(20.0, told), "{:?}", f.seen);
    f.wait(2.0, |_, _| false);
    let count = |e: &&EventKind| matches!(e, EventKind::Unstable(_));
    assert!(f.seen.iter().filter(count).count() < 20, "{:?}", f.seen);
    assert!(!f.seen.contains(&EventKind::Phase(Phase::Frozen)));
    assert!(f.session.snapshot().poses[7].position.is_finite());
    f.session
        .set_environment(Environment::default(), DVec3::ZERO);
    f.take_off();
}
