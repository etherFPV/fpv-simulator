//! Une course entière à trois adversaires, avec le vrai Betaflight, sans Unreal.
use drone_pilot::message::now_ns;
use drone_pilot::versus::{Move, News, Phase, Versus};
use drone_rules::Standing;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

const S: u64 = 1_000_000_000;
/// Passages d'un tour d'`anneau-10`.
const PASSES: u32 = 10;

fn inside(dir: &Path) -> Vec<String> {
    let all = fs::read_dir("/proc").unwrap().flatten();
    let there = |p: &fs::DirEntry| {
        let cwd = fs::read_link(p.path().join("cwd"));
        cwd.is_ok_and(|cwd| cwd.starts_with(dir))
    };
    all.filter(there)
        .map(|p| p.file_name().into_string().unwrap())
        .collect()
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Adversaire « bon » à la place `k`, pour un tour.
fn rival(dir: &Path, k: usize) -> Command {
    rival_on("anneau-10", dir, k)
}

fn rival_on(map: &str, dir: &Path, k: usize) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_drone-pilot"));
    c.args([map, "--niveau", "bon", "--tours", "1", "--place"])
        .args([k.to_string(), "--graine".into(), k.to_string()])
        .arg("--dossier")
        .arg(dir.join(k.to_string()))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    c
}

/// Hauteur au-dessus de laquelle un adversaire a déjà décollé.
const GROUND_M: f64 = 0.15;

/// Faux départ vu après le signal, pause plus longue que la patience d'un adversaire au décollage,
/// Betaflight figé : personne ne gagne d'avance, et seul l'adversaire figé est perdu.
#[test]
#[ignore = "Betaflight"]
fn a_false_start_a_long_pause_and_a_frozen_betaflight_are_fair() {
    let dir = folder("equite");
    let rivals = [1, 2].map(|k| rival(&dir, k)).into();
    let mut v = Versus::launch(rivals, PASSES, 1, 1).unwrap();
    let mut news = vec![];
    let mut follow = |v: &mut Versus, limit_s: u64, what: &str, done: &dyn Fn(&Versus) -> bool| {
        let limit = now_ns() + limit_s * S;
        while !done(v) {
            assert!(now_ns() < limit, "{what} : {news:?}");
            news.extend(v.update(true, &[], now_ns()));
            sleep(Duration::from_millis(5));
        }
        std::mem::take(&mut news)
    };
    let running = |v: &Versus| v.phase() == Phase::Running;
    let height = |v: &Versus, k| v.pose(k, now_ns()).unwrap().0.position.z;

    let start = follow(&mut v, 20, "premier signal", &running);
    assert_eq!(start, [News::Signal]);
    // Le sol quitté 30 ms avant le signal, vu bien après : les adversaires sont en l'air.
    let signal = now_ns() - v.time_ns(now_ns());
    follow(&mut v, 5, "envol", &|v| {
        [1, 2].iter().all(|k| height(v, *k) > 2.0 * GROUND_M)
    });
    let early = [(signal - 30_000_000, Move::Takeoff)];
    assert_eq!(v.update(true, &early, now_ns()), [News::FalseStart]);

    let start = follow(&mut v, 20, "second signal", &running);
    assert_eq!(start, [News::Signal]);
    for k in [1, 2] {
        assert!(height(&v, k) < GROUND_M, "l'adversaire {k} vole déjà");
        assert_eq!(inside(&dir.join(k.to_string())).len(), 1, "un Betaflight");
    }

    v.set_paused(true, now_ns());
    let resume = now_ns() + 35 * S;
    let lost = follow(&mut v, 40, "pause", &|_| now_ns() > resume);
    assert_eq!(lost, [], "perdu pendant la pause");
    v.set_paused(false, now_ns());

    let frozen = &inside(&dir.join("2"))[0];
    let stop = Command::new("kill").args(["-STOP", frozen]).status();
    assert!(stop.unwrap().success());
    let lost = follow(&mut v, 5, "Betaflight figé", &|v| {
        v.contest().standing(2) == Standing::Out
    });
    let why = "Betaflight ne répond plus".into();
    assert!(lost.contains(&News::Out(2, why)), "{lost:?}");

    let last = follow(&mut v, 40, "arrivée", &|v| {
        v.contest().standing(1) != Standing::Racing
    });
    let Standing::Finished(ns) = v.contest().standing(1) else {
        panic!("{last:?}");
    };
    println!("temps depuis le second signal : {:.2} s", ns as f64 * 1e-9);
    v.close();
    assert!(inside(&dir).is_empty(), "un Betaflight reste");
}

/// Départ commun depuis trois places, une pause, un adversaire tué : les deux autres finissent, à
/// l'heure de tous, et rien ne reste.
#[test]
#[ignore = "Betaflight"]
fn three_rivals_race_and_one_is_killed() {
    let dir = folder("course");
    let mut v = Versus::launch([1, 2, 3].map(|k| rival(&dir, k)).into(), PASSES, 1, 1).unwrap();
    let (mut news, mut starts) = (vec![], [None; 4]);
    let (mut signal, mut paused, mut killed) = (0, false, false);
    let begun = now_ns();
    while !matches!(v.phase(), Phase::Over) {
        let now = now_ns();
        assert!(now < begun + 80 * S, "{news:?}");
        let new = v.update(true, &[], now);
        if new.contains(&News::Signal) {
            signal = now;
            println!("prêts en {:.1} s", (now - begun) as f64 * 1e-9);
            starts = [0, 1, 2, 3].map(|k| v.pose(k, now).map(|p| p.0.position));
        }
        news.extend(new);
        let time = v.time_ns(now);
        if signal > 0 && !killed && time > 3 * S {
            killed = true;
            let one = inside(&dir.join("3"));
            assert_eq!(one.len(), 1, "un Betaflight : {news:?}");
            assert!(
                Command::new("kill")
                    .args(["-9", &one[0]])
                    .status()
                    .unwrap()
                    .success()
            );
        }
        if !paused && time > 5 * S {
            paused = true;
            let before = [1, 2].map(|k| v.pose(k, now).unwrap().0.position);
            v.set_paused(true, now);
            sleep(Duration::from_millis(1500));
            let now = now_ns();
            news.extend(v.update(false, &[], now));
            let after = [1, 2].map(|k| v.pose(k, now).unwrap().0.position);
            for (a, b) in before.iter().zip(after) {
                assert!(a.distance(b) < 1.0, "a bougé pendant la pause : {a} {b}");
            }
            v.set_paused(false, now_ns());
        }
        let ended = [1, 2].map(|k| v.contest().standing(k));
        if ended.iter().all(|s| matches!(s, Standing::Finished(_))) {
            break;
        }
        sleep(Duration::from_millis(10));
    }
    println!("{news:?}");
    let ground = [0.0, 1.5, -1.5, 3.0];
    for k in 1..4 {
        let at = starts[k].unwrap();
        // Départ d'`anneau-10` : x 32, y 10, vers l'est.
        assert!(
            (at.y - 10.0 - ground[k]).abs() < 0.05 && (at.x - 32.0).abs() < 0.05,
            "{at}"
        );
    }
    assert!(news.iter().any(|n| matches!(n, News::Out(3, _))));
    assert!(
        !news
            .iter()
            .any(|n| matches!(n, News::Late(_) | News::Out(1 | 2, _)))
    );
    let race_s = |k| match v.contest().standing(k) {
        Standing::Finished(ns) => ns as f64 * 1e-9,
        s => panic!("place {k} : {s:?}"),
    };
    println!(
        "temps depuis le signal : {:.2} s et {:.2} s",
        race_s(1),
        race_s(2)
    );
    // La pause ne compte pas.
    let wall = (now_ns() - signal) as f64 * 1e-9;
    let last = race_s(1).max(race_s(2));
    assert!((wall - 1.5 - last).abs() < 0.2, "{wall} {last}");
    drop(v);
    let limit = now_ns() + 3 * S;
    while !inside(&dir).is_empty() {
        assert!(now_ns() < limit, "reste {:?}", inside(&dir));
        sleep(Duration::from_millis(20));
    }
}

/// Dans la maison, la première porte est à 0,8 m du départ : l'adversaire parti à 3 m sur le côté doit
/// la passer sans toucher son montant, quelle que soit la météo du menu.
fn house(sky: &str) {
    let dir = folder(&format!("maison-{sky}"));
    let rivals = [1, 2, 3].map(|k| {
        let mut c = rival_on("maison", &dir, k);
        c.args(["--drone", "whoop-65-1s", "--meteo", sky, "1", "0"]);
        c
    });
    let mut v = Versus::launch(rivals.into(), 9, 1, 1).unwrap();
    let (mut news, begun) = (vec![], now_ns());
    let racing = |v: &Versus, k| v.contest().standing(k) == Standing::Racing;
    while v.phase() != Phase::Running || [1, 2, 3].iter().any(|k| racing(&v, *k)) {
        assert!(now_ns() < begun + 60 * S, "{news:?}");
        news.extend(v.update(true, &[], now_ns()));
        sleep(Duration::from_millis(10));
    }
    assert!(!news.iter().any(|n| matches!(n, News::Out(..))), "{news:?}");
}

#[test]
#[ignore = "Betaflight"]
fn three_rivals_finish_a_lap_of_the_house() {
    house("calme");
}

#[test]
#[ignore = "Betaflight"]
fn three_rivals_finish_a_lap_of_the_house_under_gusts() {
    house("rafales");
}
