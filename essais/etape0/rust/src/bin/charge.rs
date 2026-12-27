//! Charge artificielle : `charge <threads> <secondes>`.
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).flat_map(|v| v.parse()).collect();
    let [threads, secs] = a[..] else {
        eprintln!("Usage : charge <threads> <secondes>");
        std::process::exit(2);
    };
    let end = Instant::now() + Duration::from_secs(secs);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(move || {
                let mut x = 1.0f64;
                while Instant::now() < end {
                    for _ in 0..10_000 {
                        x = std::hint::black_box(x * 1.000_001 + 1e-9);
                    }
                }
            });
        }
    });
}
