//! L'essai sans Unreal : `cadence <secondes> <betaflight> <reglages> <dossier>`.
use etape0::*;
use std::ffi::CString;
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [secs, elf, config, work] = &a[..] else {
        eprintln!("Usage : cadence <secondes> <betaflight> <reglages> <dossier>");
        std::process::exit(2);
    };
    let secs = secs.parse().expect("secondes");
    let c = |s: &String| CString::new(s.as_str()).expect("chemin");
    let (elf, config, work) = (c(elf), c(config), c(work));
    let mut s = E0Stats::default();
    // SAFETY: chaînes et structure valides pendant les appels.
    unsafe {
        assert_eq!(e0_start(elf.as_ptr(), config.as_ptr(), work.as_ptr()), 0);
        let mut started = None;
        loop {
            e0_stats(&mut s);
            if s.state == 2 {
                started.get_or_insert_with(Instant::now);
            }
            if s.state == 3 || started.is_some_and(|t| t.elapsed() >= Duration::from_secs(secs)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut b = [0u8; 512];
        let n = e0_last_error(b.as_mut_ptr().cast(), b.len()).min(b.len() - 1);
        if n > 0 {
            println!("erreur={}", String::from_utf8_lossy(&b[..n]));
        }
    }
    e0_stop();
    println!(
        "state={}\npriority={}\nsteps={}\nreplies={}",
        s.state, s.priority, s.steps, s.replies
    );
    println!(
        "ratio={:.4}\nlate_steps={}",
        s.replies as f64 / s.steps.max(1) as f64,
        s.late_steps
    );
    println!(
        "wake_p50_us={:.1}\nwake_p99_us={:.1}",
        s.wake_p50_us, s.wake_p99_us
    );
    println!(
        "wake_max_us={:.1}\nmax_gap_ms={:.2}",
        s.wake_max_us, s.max_gap_ms
    );
}
