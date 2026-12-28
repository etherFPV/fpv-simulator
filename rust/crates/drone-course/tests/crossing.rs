use drone_course::{Gate, GateKind, PlaneCrossing, Side};

/// Portique de 2 m de large et 1 m de haut, franchi vers l'est en x = 0,
/// centré à 5 m de haut.
fn gate() -> Gate {
    Gate {
        id: "g".into(),
        kind: GateKind::Gate,
        center_m: [0.0, 0.0, 5.0],
        azimuth_deg: 0.0,
        tilt_deg: 0.0,
        width_m: 2.0,
        height_m: 1.0,
        side: None,
    }
}

/// Sens du franchissement en avançant de x = -1 à x = 1 à la position (y, z).
fn passes_at(g: &Gate, y: f64, z: f64) -> bool {
    g.crossed([-1.0, y, z], [1.0, y, z]).is_some()
}

#[test]
fn both_directions_with_time() {
    let c = gate().crossed([-1.0, 0.0, 5.0], [3.0, 0.0, 5.0]).unwrap();
    assert!(c.forward);
    assert!((c.t - 0.25).abs() < 1e-12);
    let c = gate().crossed([3.0, 0.0, 5.0], [-1.0, 0.0, 5.0]).unwrap();
    assert!(!c.forward);
    assert!((c.t - 0.75).abs() < 1e-12);
}

#[test]
fn limits_of_the_opening() {
    let g = gate();
    assert!(passes_at(&g, 0.99, 5.49) && passes_at(&g, -0.99, 4.51));
    assert!(!passes_at(&g, 1.01, 5.0) && !passes_at(&g, -1.01, 5.0));
    assert!(!passes_at(&g, 0.0, 5.51) && !passes_at(&g, 0.0, 4.49));
    // En biais : seul compte le point où le plan est coupé (ici y = 1,5).
    assert!(g.crossed([-1.0, 0.0, 5.0], [1.0, 3.0, 5.0]).is_none());
}

#[test]
fn no_crossing_beside_or_along_the_plane() {
    let g = gate();
    assert!(g.crossed([-2.0, 0.0, 5.0], [-1e-9, 0.0, 5.0]).is_none());
    assert!(g.crossed([0.0, -3.0, 5.0], [0.0, 3.0, 5.0]).is_none());
    assert!(g.crossed([1e-9, -3.0, 5.0], [1e-9, 3.0, 5.0]).is_none());
    assert!(g.crossed([f64::NAN, 0.0, 5.0], [1.0, 0.0, 5.0]).is_none());
}

/// Une position posée exactement sur le plan appartient au côté « après ».
#[test]
fn step_ending_on_the_plane_counts_once() {
    let g = gate();
    let at = |x: f64| [x, 0.0, 5.0];
    let count = |path: &[f64]| -> Vec<bool> {
        path.windows(2)
            .filter_map(|w| g.crossed(at(w[0]), at(w[1])))
            .map(|c| c.forward)
            .collect()
    };
    assert_eq!(count(&[-1.0, 0.0, 1.0]), [true]);
    assert_eq!(count(&[-1.0, 0.0, 0.0, 1.0]), [true]);
    assert_eq!(count(&[1.0, 0.0, -1.0]), [false]);
    assert!(count(&[1.0, 0.0, 1.0]).is_empty());
}

/// 80 m/s à 1 ms par pas, orientations quelconques : toujours un seul passage,
/// et le même que sur un long segment.
#[test]
fn fast_flight_in_small_steps_counts_once() {
    for i in 0..500 {
        let mut g = gate();
        g.azimuth_deg = f64::from(i) * 0.7 - 180.0;
        g.tilt_deg = f64::from(i % 91) - 45.0;
        let (sa, ca) = g.azimuth_deg.to_radians().sin_cos();
        let (st, ct) = g.tilt_deg.to_radians().sin_cos();
        let at = |n: i32| {
            let d = f64::from(n) * 0.08 - 0.8 + f64::from(i) * 1e-4;
            [d * ca * ct, d * sa * ct, 5.0 + d * st]
        };
        let steps = (0..20).filter_map(|n| g.crossed(at(n), at(n + 1)));
        assert_eq!(steps.map(|c| c.forward).collect::<Vec<_>>(), [true]);
        assert!(g.crossed(at(0), at(20)).is_some_and(|c| c.forward));
    }
}

#[test]
fn azimuth_and_tilt_conventions() {
    // Vers le nord : la largeur est selon x.
    let mut g = gate();
    g.azimuth_deg = 90.0;
    let north = |x: f64| g.crossed([x, -1.0, 5.0], [x, 1.0, 5.0]);
    assert!(north(0.9).unwrap().forward);
    assert!(north(1.1).is_none());

    // Plongeon : on descend, la hauteur (1 m) est couchée selon x.
    let mut g = gate();
    g.tilt_deg = -90.0;
    let dive = |x: f64, y: f64| g.crossed([x, y, 6.0], [x, y, 4.0]);
    assert!(dive(0.4, 0.9).unwrap().forward);
    assert!(dive(0.6, 0.0).is_none());

    // Incliné de 45° vers le haut : un vol vertical montant le franchit.
    g.tilt_deg = 45.0;
    let climb = g.crossed([0.0, 0.0, 4.0], [0.0, 0.0, 6.0]);
    assert!(climb.unwrap().forward);
}

#[test]
fn flag_has_an_imposed_side() {
    let mut g = gate();
    g.kind = GateKind::Flag;
    g.side = Some(Side::Left); // vers l'est, la gauche est le nord (+y)
    assert!(passes_at(&g, 0.1, 5.0) && passes_at(&g, 50.0, 40.0));
    assert!(!passes_at(&g, -0.1, 5.0));
    // Le côté est lié au drapeau, pas au sens de vol.
    let back = g.crossed([1.0, 0.1, 5.0], [-1.0, 0.1, 5.0]);
    assert!(!back.unwrap().forward);

    g.side = Some(Side::Right);
    assert!(passes_at(&g, -0.1, 5.0) && !passes_at(&g, 0.1, 5.0));
}

#[test]
fn hurdle_is_flown_over() {
    let mut g = gate();
    g.kind = GateKind::Hurdle; // bord haut à 5,5 m
    assert!(passes_at(&g, 0.0, 5.6) && passes_at(&g, 0.9, 30.0));
    assert!(!passes_at(&g, 0.0, 5.4) && !passes_at(&g, 1.1, 5.6));
}

/// Portique de 2 m : le plan est coupé à 1,5 m à gauche et 0,2 m en haut, donc à côté.
#[test]
fn plane_crossing_tells_where() {
    let mut g = gate();
    let near = |c: PlaneCrossing, forward: bool| {
        assert_eq!((c.forward, c.inside), (forward, false));
        assert!((c.t - 0.5).abs() < 1e-12);
        assert!((c.left_m - 1.5).abs() < 1e-12 && (c.up_m - 0.2).abs() < 1e-12);
    };
    let (before, after) = ([-1.0, 1.5, 5.2], [1.0, 1.5, 5.2]);
    assert!(g.crossed(before, after).is_none());
    near(g.plane_crossed(before, after).unwrap(), true);
    near(g.plane_crossed(after, before).unwrap(), false);
    // Plongeon vers l'est : le haut de l'ouverture est à l'est, la gauche au nord.
    g.tilt_deg = -90.0;
    near(
        g.plane_crossed([0.2, 1.5, 6.0], [0.2, 1.5, 4.0]).unwrap(),
        true,
    );
    assert!(g.plane_crossed(before, after).is_none());
}

#[test]
fn distance_to_the_edge_of_the_opening() {
    let mut g = gate(); // 2 m × 1 m
    let at = |g: &Gate, left, up| g.edge_distance(left, up).unwrap();
    assert!((at(&g, 0.0, 0.0) - 0.5).abs() < 1e-12);
    assert!((at(&g, -0.9, 0.1) - 0.1).abs() < 1e-12);
    assert!((at(&g, 0.0, 0.7) + 0.2).abs() < 1e-12);
    // Au-delà d'un coin : la distance au coin.
    assert!((at(&g, 1.3, -0.9) + 0.5).abs() < 1e-12);
    g.kind = GateKind::Hurdle;
    assert_eq!(g.edge_distance(0.0, 0.0), None);
}
