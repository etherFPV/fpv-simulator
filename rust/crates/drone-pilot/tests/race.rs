//! Une course entière à trois adversaires, avec le vrai Betaflight, sans Unreal.
use drone_pilot::message::now_ns;
use drone_pilot::versus::{News, Phase, Versus};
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

/// Départ commun depuis trois places, une pause, un adversaire tué : les deux autres finissent, à
/// l'heure de tous, et rien ne reste.
#[test]
#[ignore = "Betaflight"]
fn three_rivals_race_and_one_is_killed() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let repo = repo.canonicalize().unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("course");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir: PathBuf = dir.canonicalize().unwrap();
    let rival = |k: usize| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_drone-pilot"));
        c.args(["anneau-10", "--niveau", "bon", "--tours", "1", "--place"])
            .args([k.to_string(), "--graine".into(), k.to_string()])
            .arg("--dossier")
            .arg(dir.join(k.to_string()))
            .current_dir(&repo);
        c
    };
    let mut v = Versus::launch([1, 2, 3].map(rival).into(), PASSES, 1, 1).unwrap();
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
