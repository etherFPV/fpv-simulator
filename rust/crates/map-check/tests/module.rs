//! Écart entre l'aspect et la collision d'un module : un mur de 4 × 3 × 0,2 m, fenêtre de 1,5 m.
use glam::{DVec3, dvec3};
use map_check::{Gap, GapRefused, WhyRefused, module_gap};
use parry3d_f64::query::PointQuery;
use parry3d_f64::shape::Triangle;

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

fn gap(visual: &[[DVec3; 3]], proxy: &[[DVec3; 3]]) -> Gap {
    module_gap(visual, proxy).unwrap()
}

fn near(measured: f64, expected: f64) {
    let error = (measured - expected).abs();
    assert!(error <= 1.1e-3, "{measured} m au lieu de {expected}");
}

#[test]
fn a_small_relief_is_accepted() {
    let gap = gap(&wall(-0.02, 0.2), &wall(0.0, 0.2));
    near(gap.visual_to_proxy_m, 0.02);
    near(gap.proxy_to_visual_m, 0.02);
    assert!(gap.accepted());
}

#[test]
fn a_shifted_proxy_is_refused() {
    let gap = gap(&wall(0.0, 0.2), &wall(0.08, 0.28));
    near(gap.visual_to_proxy_m, 0.08);
    near(gap.proxy_to_visual_m, 0.08);
    assert!(!gap.accepted());
}

/// Un mur invisible dans la fenêtre : le milieu est à 0,75 m de ses bords, loin de tout sommet.
#[test]
fn a_filled_window_is_refused() {
    let gap = gap(&wall(0.0, 0.2), &solid(0.0, 0.2));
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
    let gap = gap(&visual, &wall(0.0, 0.2));
    // Du milieu de la barre au bord de la fenêtre, à un demi-centimètre près.
    assert!((gap.visual_to_proxy_m - 0.75).abs() < 0.006, "{gap:?}");
    assert!(gap.proxy_to_visual_m < 0.01, "{gap:?}");
    assert!(!gap.accepted());
}

/// La règle est 5 cm, pas 5,1 : à 5,05 cm, refusé ; nettement dessous, accepté.
#[test]
fn the_limit_is_five_centimeters() {
    for (relief, accepted) in [(0.0505, false), (0.048, true)] {
        let gap = gap(&wall(-relief, 0.2), &wall(0.0, 0.2));
        assert_eq!(gap.accepted(), accepted, "{gap:?}");
    }
}

/// Un triangle plat contre un creux en pointe : le plus loin est au milieu d'une face, rarement sur un
/// point mesuré. L'écart rendu n'est jamais sous le vrai.
#[test]
fn the_gap_is_never_understated() {
    for depth in [0.0123, 0.0303, 0.0497, 0.0503] {
        for (x, z) in [(0.313, 0.271), (0.77, 0.119), (0.5, 0.499)] {
            let flat = vec![[DVec3::ZERO, DVec3::X * 2.0, DVec3::Z * 2.0]];
            let tip = dvec3(x, depth, z);
            let [a, b, c] = flat[0];
            let pit = vec![[a, b, tip], [b, c, tip], [c, a, tip]];
            let gap = gap(&flat, &pit);
            // De la pointe à la face, tout droit ; l'autre sens est lu sur une grille fine.
            let far = (0..=400).flat_map(|i| (0..=400 - i).map(move |j| (i, j)));
            let far = far.map(|(i, j)| dvec3(f64::from(i), 0.0, f64::from(j)) / 200.0);
            let far = far.map(|p| {
                let to = |t: &[DVec3; 3]| Triangle::from(*t).distance_to_local_point(p, true);
                pit.iter().map(to).fold(f64::INFINITY, f64::min)
            });
            let far = far.fold(0.0, f64::max);
            assert!(gap.proxy_to_visual_m >= depth - 1e-12, "{depth} {gap:?}");
            assert!(gap.visual_to_proxy_m >= far - 1e-12, "{far} {gap:?}");
            assert!(gap.visual_to_proxy_m < far + 0.01, "{far} {gap:?}");
        }
    }
}

#[test]
fn a_refusal_says_why_and_where() {
    let good = wall(0.0, 0.2);
    let with = |t: [DVec3; 3]| [good.clone(), vec![t]].concat();
    let at = dvec3(1.0, 2.0, 3.0);
    let (b, c) = (at + DVec3::X, at + DVec3::Y);
    let cases = [
        (vec![], WhyRefused::Empty, None),
        (
            vec![[at, b, c]; 200_001],
            WhyRefused::TooManyTriangles,
            None,
        ),
        (
            with([at, b, at.midpoint(b)]),
            WhyRefused::FlatTriangle,
            Some(at),
        ),
        (with([at, at, b]), WhyRefused::FlatTriangle, Some(at)),
        (with([at, b, c * f64::NAN]), WhyRefused::NotFinite, Some(at)),
        (
            with([c * f64::INFINITY, at, b]),
            WhyRefused::NotFinite,
            Some(at),
        ),
    ];
    for (bad, why, at) in cases {
        let refused = |in_proxy| Err(GapRefused { why, in_proxy, at });
        assert_eq!(module_gap(&bad, &good), refused(false));
        assert_eq!(module_gap(&good, &bad), refused(true));
    }
}

/// Deux sols à 3 cm l'un de l'autre, découpés autrement : la distance change de triangle partout, et
/// la mesurer au millimètre demanderait trop de points.
#[test]
fn a_check_too_long_is_refused() {
    let floor = |cells: u32, y: f64| -> Mesh {
        let mut mesh = vec![];
        let edge = |k: u32| 40.0 * f64::from(k) / f64::from(cells);
        for (i, j) in (0..cells * cells).map(|k| (k / cells, k % cells)) {
            plate(&mut mesh, [edge(i), edge(i + 1)], [edge(j), edge(j + 1)], y);
        }
        mesh
    };
    let refused = module_gap(&floor(40, 0.03), &floor(37, 0.0)).unwrap_err();
    assert_eq!(refused.why, WhyRefused::TooComplex);
}
