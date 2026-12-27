//! Calculer le vent n'alloue rien : ce binaire de test compte les allocations.
use glam::DVec3;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use weather::*;

thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });
struct Counting;

// SAFETY: délègue tout à `System` ; le compteur est une simple cellule du thread.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        COUNT.with(|c| c.set(c.get() + 1));
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: mêmes garanties que l'appelant.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn wind_allocates_nothing() {
    let scenario = Scenario {
        id: "venteux".into(),
        seed: 1,
        turbulence_height_m: 3.0,
        sun: Sun {
            elevation_deg: 35.0,
            azimuth_deg: 150.0,
        },
        wind_mps: 6.0,
        wind_from_deg: 240.0,
        gust_mps: 9.0,
        gust_interval_s: 20.0,
        gust_length_m: 40.0,
        turbulence: 1.0,
        roughness_m: 0.03,
        air: None,
        visibility_m: 20_000.0,
        cloud_cover: 0.2,
    };
    let w = Weather::new(Setup {
        scenario,
        seed: 1,
        shelter: 0.0,
        ground_z_m: 0.0,
    })
    .unwrap();
    let before = COUNT.with(Cell::get);
    let sum: DVec3 = (0..10_000)
        .map(|step| w.wind(step, step as f64 * 0.02 * DVec3::ONE))
        .sum();
    let after = COUNT.with(Cell::get);
    assert!(sum.x > 0.0);
    assert_eq!(after, before);
}
