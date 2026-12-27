//! Écart entre l'aspect et la collision d'un module : un mur de 4 × 3 × 0,2 m, fenêtre de 1,5 m.
use glam::{DVec3, dvec3};
use map_check::{Gap, module_gap};

type Mesh = Vec<[DVec3; 3]>;

/// Fenêtre : x de 1,25 à 2,75 m, z de 0,75 à 2,25 m.
const X: [f64; 4] = [0.0, 1.25, 2.75, 4.0];
const Z: [f64; 4] = [0.0, 0.75, 2.25, 3.0];

fn quad(mesh: &mut Mesh, [a, b, c, d]: [DVec3; 4]) {
    mesh.extend([[a, b, c], [a, c, d]]);
}

/// Les quatre côtés entre `front` et `back`, autour d'un rectangle.
fn around(mesh: &mut Mesh, [x0, x1]: [f64; 2], [z0, z1]: [f64; 2], [front, back]: [f64; 2]) {
    let corners = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
    for k in 0..4 {
        let ((x, z), (u, w)) = (corners[k], corners[(k + 1) % 4]);
        let at = [dvec3(x, front, z), dvec3(u, front, w)];
        quad(mesh, [at[0], at[1], at[1].with_y(back), at[0].with_y(back)]);
    }
}

fn plate(mesh: &mut Mesh, [x0, x1]: [f64; 2], [z0, z1]: [f64; 2], y: f64) {
    let at = |x, z| dvec3(x, y, z);
    quad(mesh, [at(x0, z0), at(x1, z0), at(x1, z1), at(x0, z1)]);
}

fn solid(front: f64, back: f64) -> Mesh {
    let mut mesh = vec![];
    around(&mut mesh, [0.0, 4.0], [0.0, 3.0], [front, back]);
    plate(&mut mesh, [0.0, 4.0], [0.0, 3.0], front);
    plate(&mut mesh, [0.0, 4.0], [0.0, 3.0], back);
    mesh
}

fn wall(front: f64, back: f64) -> Mesh {
    let mut mesh = vec![];
    around(&mut mesh, [0.0, 4.0], [0.0, 3.0], [front, back]);
    around(&mut mesh, [X[1], X[2]], [Z[1], Z[2]], [front, back]);
    for y in [front, back] {
        for (i, j) in (0..9).map(|k| (k / 3, k % 3)).filter(|c| *c != (1, 1)) {
            plate(&mut mesh, [X[i], X[i + 1]], [Z[j], Z[j + 1]], y);
        }
    }
    mesh
}

fn near(measured: f64, expected: f64) {
    let error = (measured - expected).abs();
    assert!(error <= 1.1e-3, "{measured} m au lieu de {expected}");
}

#[test]
fn a_small_relief_is_accepted() {
    let gap = module_gap(&wall(-0.02, 0.2), &wall(0.0, 0.2));
    near(gap.visual_to_proxy_m, 0.02);
    near(gap.proxy_to_visual_m, 0.02);
    assert!(gap.accepted());
}

#[test]
fn a_shifted_proxy_is_refused() {
    let gap = module_gap(&wall(0.0, 0.2), &wall(0.08, 0.28));
    near(gap.visual_to_proxy_m, 0.08);
    near(gap.proxy_to_visual_m, 0.08);
    assert!(!gap.accepted());
}

/// Un mur invisible dans la fenêtre : le milieu est à 0,75 m de ses bords, loin de tout sommet.
#[test]
fn a_filled_window_is_refused() {
    let gap = module_gap(&wall(0.0, 0.2), &solid(0.0, 0.2));
    near(gap.proxy_to_visual_m, 0.75);
    let middle = dvec3(2.0, gap.worst_at.y, 1.5);
    assert!(gap.worst_at.distance(middle) < 0.01, "{gap:?}");
    assert!(!gap.accepted());
}

/// Une barre d'un centimètre, du bas au haut de la fenêtre : ses huit sommets touchent le proxy.
#[test]
fn a_bar_without_collision_is_refused() {
    let mut visual = wall(0.0, 0.2);
    let (x, y) = ([1.995, 2.005], [0.095, 0.105]);
    for at in y {
        plate(&mut visual, x, [Z[1], Z[2]], at);
    }
    around(&mut visual, x, [Z[1], Z[2]], y);
    let gap = module_gap(&visual, &wall(0.0, 0.2));
    // Du milieu de la barre au bord de la fenêtre, à un demi-centimètre près.
    assert!((gap.visual_to_proxy_m - 0.75).abs() < 0.006, "{gap:?}");
    assert!(gap.proxy_to_visual_m < 0.01, "{gap:?}");
    assert!(!gap.accepted());
}

#[test]
fn unusable_meshes_are_refused() {
    let good = wall(0.0, 0.2);
    let with = |t: [DVec3; 3]| [good.clone(), vec![t]].concat();
    let [a, b] = [DVec3::ZERO, DVec3::X];
    for bad in [
        vec![],
        with([a, b, b * 0.5]),
        with([a, a, b]),
        with([a, b, dvec3(0.0, f64::NAN, 0.0)]),
        with([a, b, dvec3(0.0, f64::INFINITY, 0.0)]),
    ] {
        for gap in [module_gap(&bad, &good), module_gap(&good, &bad)] {
            assert!(!gap.accepted() && gap.worst_at.is_finite(), "{gap:?}");
            assert_eq!(gap.visual_to_proxy_m, f64::INFINITY);
        }
    }
    let same: Gap = module_gap(&good, &good);
    assert!(same.accepted());
}
