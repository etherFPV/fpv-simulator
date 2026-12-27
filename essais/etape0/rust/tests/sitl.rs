//! Essais avec le vrai Betaflight : `scripts/verifier.sh complet` (un réseau isolé par test).
use etape0::*;
use std::ffi::{CStr, CString};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn start(name: &str) -> i32 {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let work = here.join("travail/tests").join(name);
    std::fs::create_dir_all(&work).unwrap();
    let c = |p: PathBuf| CString::new(p.to_str().unwrap()).unwrap();
    let elf = c(here.join("../../external/betaflight/obj/main/betaflight_SITL.elf"));
    let config = c(here.join("config/etape0.txt"));
    let work = c(work);
    unsafe { e0_start(elf.as_ptr(), config.as_ptr(), work.as_ptr()) }
}
fn stats() -> E0Stats {
    let mut s = E0Stats::default();
    assert_eq!(unsafe { e0_stats(&mut s) }, 0);
    s
}
fn error() -> String {
    let mut b = [0; 512];
    unsafe {
        e0_last_error(b.as_mut_ptr(), b.len());
        CStr::from_ptr(b.as_ptr()).to_str().unwrap().into()
    }
}
fn wait_state(state: u32, limit: Duration) -> E0Stats {
    let t = Instant::now();
    loop {
        let s = stats();
        if s.state == state {
            return s;
        }
        assert!(t.elapsed() < limit, "état {} : {}", s.state, error());
        std::thread::sleep(Duration::from_millis(10));
    }
}
const BOOT: Duration = Duration::from_secs(25);
fn children() -> Vec<i32> {
    let me = std::process::id();
    let tasks = std::fs::read_dir(format!("/proc/{me}/task")).unwrap();
    tasks
        .flatten()
        .filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok())
        .flat_map(|s| {
            s.split_whitespace()
                .map(|p| p.parse().unwrap())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
#[ignore = "vrai Betaflight"]
fn one_khz_ten_seconds() {
    assert_eq!(start("cadence"), 0);
    wait_state(2, BOOT);
    std::thread::sleep(Duration::from_secs(10));
    let s = stats();
    assert_eq!(e0_stop(), 0);
    println!("{s:?}");
    assert_eq!(s.state, 2);
    assert!((9_500..=10_500).contains(&s.steps), "{s:?}");
    assert!(s.replies as f64 / s.steps as f64 >= 0.99, "{s:?}");
}

#[test]
#[ignore = "vrai Betaflight"]
fn port_busy_is_explained() {
    let _taken = UdpSocket::bind("0.0.0.0:9003").unwrap();
    assert_eq!(start("port"), 0);
    wait_state(3, Duration::from_secs(2));
    assert!(error().contains("9003"), "{}", error());
    assert!(children().is_empty());
    assert_eq!(e0_stop(), 0);
}

#[test]
#[ignore = "vrai Betaflight"]
fn killed_betaflight() {
    assert_eq!(start("tue"), 0);
    wait_state(2, BOOT);
    let c = children();
    assert_eq!(c.len(), 1);
    unsafe { libc::kill(c[0], libc::SIGKILL) };
    wait_state(3, Duration::from_secs(1));
    assert_eq!(e0_stop(), 0);
    assert!(children().is_empty());
}

#[test]
#[ignore = "vrai Betaflight"]
fn restart_twenty_times() {
    for _ in 0..20 {
        assert_eq!(start("cycles"), 0);
        wait_state(2, BOOT);
        assert_eq!(e0_stop(), 0);
        assert!(children().is_empty());
    }
}

#[test]
#[ignore = "vrai Betaflight"]
fn runs_without_priority() {
    let zero = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    unsafe {
        assert_eq!(libc::setrlimit(libc::RLIMIT_RTPRIO, &zero), 0);
        assert_eq!(libc::setrlimit(libc::RLIMIT_NICE, &zero), 0);
    }
    assert_eq!(start("priorite"), 0);
    let s = wait_state(2, BOOT);
    assert_eq!(s.priority, 0);
    assert_eq!(e0_stop(), 0);
}

#[test]
fn bad_arguments_are_refused() {
    let p = std::ptr::null();
    assert_eq!(unsafe { e0_start(p, p, p) }, -1);
    assert_eq!(unsafe { e0_stats(std::ptr::null_mut()) }, -1);
    assert_eq!(e0_stop(), 0);
}
