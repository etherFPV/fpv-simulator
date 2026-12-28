//! Viser : la caméra impose l'attitude, la hauteur fait le reste. Ici le drone est parfait ; le vrai
//! Betaflight est essayé par `drone-headless viser`.
use drone_core::State;
use drone_params::DroneParams;
use drone_pilot::aim::{Eyes, Gaze};
use drone_pilot::hands::Hands;
use drone_pilot::rates::Rates;
use drone_pilot::sight::{Camera, Seen, Watch};
use glam::{DQuat, DVec3, dvec3};

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../extensions/etherfpv.base/data/drones/5inch-6s"
);
const G: f64 = 9.80665;
/// Table des gaz de l'essai : la poussée par kilo est quarante fois le manche.
const PER_THROTTLE: f64 = 40.0;

struct Bench {
    rates: Rates,
    gaze: Gaze,
    state: State,
    time_s: f64,
}

impl Bench {
    fn new(eyes: Eyes, seed: u64) -> Self {
        let text = std::fs::read_to_string(format!("{ROOT}/physics.toml")).unwrap();
        let params = DroneParams::from_toml(&text).unwrap();
        let settings = std::fs::read_to_string(format!("{ROOT}/betaflight.txt")).unwrap();
        let rates = Rates::read(&settings).unwrap();
        let hands = Hands::new(vec![[0.0, 0.0], [PER_THROTTLE, 1.0]], rates.clone());
        let mut state = State::new(&params, DVec3::Z * 3.0, DQuat::from_rotation_z(1.0));
        state.specific_force = DVec3::Z * G;
        Self {
            rates,
            gaze: Gaze::new(hands, Camera::new(DVec3::ZERO, 10.0, 2.0), eyes, seed),
            state,
            time_s: 0.0,
        }
    }

    /// Un pas : la rotation et la poussée demandées sont obtenues aussitôt.
    fn step(&mut self, seen: &Seen) -> ([f64; 3], f64) {
        let done = self.gaze.steer(&self.state, self.time_s, seen, 10.0, 1.0);
        self.apply(done);
        done
    }

    fn apply(&mut self, (sticks, throttle): ([f64; 3], f64)) {
        let rate = |axis: usize| self.rates.requested(axis, sticks[axis]).to_radians();
        let turn = dvec3(rate(0), rate(1), -rate(2)) * 1e-3;
        let s = &mut self.state;
        s.attitude = (s.attitude * DQuat::from_scaled_axis(turn)).normalize();
        s.specific_force = DVec3::Z * throttle * PER_THROTTLE;
        s.velocity += (s.attitude * s.specific_force - DVec3::Z * G) * 1e-3;
        s.position += s.velocity * 1e-3;
        self.time_s += 1e-3;
    }

    /// Angle entre l'axe de la caméra et la cible, en degrés.
    fn off(&self, target: DVec3) -> f64 {
        let up = 10f64.to_radians();
        let axis = self.state.attitude * dvec3(up.cos(), 0.0, up.sin());
        axis.angle_between(target - self.state.position)
            .to_degrees()
    }
}

const PERFECT: Eyes = Eyes {
    delay_s: 0.0,
    error_deg: 0.0,
    follow: 1000.0,
    turn_dps: 1e6,
    lead: 1.0,
};

/// Sous la cible de l'angle de la caméra, il vise sans avancer.
#[test]
fn it_aims_and_stays() {
    let mut b = Bench::new(PERFECT, 1);
    let target = dvec3(6.0, 12.0, 6.0);
    let seen = Seen {
        position: target,
        ..Seen::default()
    };
    for k in 0..20_000 {
        b.step(&seen);
        // Tourner vers elle prend moins d'une seconde ; ensuite, il ne la lâche plus.
        assert!(k < 1_000 || b.off(target) < 1.0, "{k} : {}", b.off(target));
    }
    let gap = target - b.state.position;
    assert!((gap.with_z(0.0).length() - 10.0).abs() < 0.3, "{gap}");
    assert!(
        (gap.z - 10.0 * 10f64.to_radians().tan()).abs() < 0.2,
        "{gap}"
    );
    assert!(b.state.velocity.length() < 0.1, "{}", b.state.velocity);
}

#[test]
fn it_follows_a_moving_target() {
    let mut b = Bench::new(PERFECT, 1);
    for k in 0..15_000 {
        let velocity = DVec3::Y * 3.0;
        let target = dvec3(10.0, -15.0, 5.0) + velocity * b.time_s;
        b.step(&Seen {
            at_s: b.time_s,
            position: target,
            velocity,
        });
        assert!(k < 1_500 || b.off(target) < 0.7, "{k} : {}", b.off(target));
    }
}

/// Son regard ne rattrape pas une cible d'un coup, et chaque niveau a sa limite.
#[test]
fn turning_to_the_target_takes_time() {
    // La cible est derrière lui, à 170° de son nez.
    let target = DQuat::from_rotation_z(1.0 + 170f64.to_radians()) * dvec3(10.0, 0.0, 0.0);
    let seen = Seen {
        position: target + DVec3::Z * 5.0,
        ..Seen::default()
    };
    let took = ["debutant", "moyen", "bon"].map(|name| {
        let eyes = Eyes::named(name).unwrap();
        let mut b = Bench::new(eyes, 1);
        while b.off(seen.position) > 10.0 {
            b.step(&seen);
            assert!(b.time_s < 10.0, "{name}");
        }
        // 160° à sa vitesse la plus grande, moins ce que le drone gagne en se déplaçant.
        assert!(b.time_s > 135.0 / eyes.turn_dps, "{name} : {}", b.time_s);
        b.time_s
    });
    assert!(took.is_sorted_by(|a, b| a > b), "{took:?}");
}

/// Il traîne derrière une cible qui traverse : ni son retard, ni son regard ne sont effacés.
#[test]
fn a_crossing_target_leaves_him_behind() {
    let follow = |eyes: Eyes| {
        let eyes = Eyes {
            error_deg: 0.0,
            ..eyes
        };
        let (mut b, mut watch) = (Bench::new(eyes, 1), Watch::new(eyes.delay_s));
        let place = |t: f64| dvec3(10.0, -15.0 + 3.0 * t, 5.0);
        for _ in 0..5_000 {
            watch.look(b.time_s, Some(place(b.time_s)));
            let seen = watch.known(b.time_s).unwrap_or(Seen {
                position: place(0.0),
                ..Seen::default()
            });
            b.step(&seen);
        }
        b.off(place(b.time_s))
    };
    let levels = ["debutant", "moyen", "bon"].map(|name| Eyes::named(name).unwrap());
    let behind = levels.map(follow);
    // Tout anticiper effacerait presque son retard.
    let sure = follow(Eyes {
        lead: 1.0,
        ..levels[1]
    });
    assert!(sure < 0.6 * behind[1], "{sure} {behind:?}");
    println!("{behind:.1?}");
    assert!(behind.is_sorted_by(|a, b| a > b), "{behind:?}");
    assert!(behind[0] > 6.0 && behind[2] > 0.5, "{behind:?}");
}

#[test]
fn it_goes_and_stops_without_passing() {
    let mut b = Bench::new(PERFECT, 1);
    let to = dvec3(20.0, 5.0, 6.0);
    let look = dvec3(0.0, -50.0, 3.0);
    let (mut fastest, mut beyond) = (0.0f64, 0.0f64);
    let way = (to - b.state.position).normalize();
    for _ in 0..15_000 {
        let done = b.gaze.go(&b.state, to, 5.0, look);
        b.apply(done);
        fastest = fastest.max(b.state.velocity.length());
        beyond = beyond.max((b.state.position - to).dot(way));
        if b.time_s > 1.5 {
            let nose = (b.state.attitude * DVec3::X).with_z(0.0);
            let toward = (look - b.state.position).with_z(0.0);
            let off = nose.angle_between(toward);
            assert!(off < 0.3, "{} s : nez à {off} rad", b.time_s);
        }
    }
    assert!((4.0..5.5).contains(&fastest), "{fastest}");
    assert!(beyond < 0.1, "{beyond}");
    assert!(b.state.position.distance(to) < 0.1, "{}", b.state.position);
    let nose = b.state.attitude * DVec3::X;
    let toward = (look - to).with_z(0.0);
    assert!(nose.angle_between(toward) < 0.05, "{nose}");
}

#[test]
fn the_seed_makes_the_error() {
    let eyes = Eyes::named("moyen").unwrap();
    let target = dvec3(10.0, 0.0, 5.0);
    let seen = Seen {
        position: target,
        ..Seen::default()
    };
    let fly = |seed: u64| {
        let (mut b, mut worst) = (Bench::new(eyes, seed), 0.0f64);
        let sticks: Vec<_> = (0..20_000)
            .map(|k| {
                let done = b.step(&seen);
                worst = if k < 2_000 {
                    0.0
                } else {
                    worst.max(b.off(target))
                };
                done
            })
            .collect();
        (sticks, worst)
    };
    let (sticks, worst) = fly(1);
    assert!((1.0..3.5).contains(&worst), "{worst}");
    assert!(sticks == fly(1).0 && sticks != fly(2).0);
}
