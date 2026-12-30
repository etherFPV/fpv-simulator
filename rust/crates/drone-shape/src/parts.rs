//! Forme de chaque genre de pièce, centrée comme dans sa fiche : x avant, y gauche, z haut.
use crate::solid::{Mesh, P2, P3, Role, block, circle, lathe, prism, rounded, skin, stack};
use Role::{Board, Carbon, Chip, Copper, Lens, Metal, Plastic, Wrap};
use std::f64::consts::TAU;

const MM: f64 = 1e-3;

/// Tourné vers l'avant : z devient x.
fn forward(mesh: Mesh) -> Mesh {
    mesh.map(|[x, y, z]| [z, x, y])
}

/// Boîte aux bords adoucis, de côtés exacts.
fn soft([x, y, z]: P3, radius: f64, role: Role) -> Mesh {
    let radius = radius.min(0.2 * x.min(y));
    let cut = (1.5 * MM).min(0.5 * radius).min(0.2 * z);
    let small = || rounded([x - 2.0 * cut, y - 2.0 * cut], radius - cut, 3);
    let full = || rounded([x, y], radius, 3);
    let h = z / 2.0;
    stack(
        &[
            (-h, small()),
            (cut - h, full()),
            (h - cut, full()),
            (h, small()),
        ],
        role,
    )
}

pub(crate) fn motor(radius: f64, height: f64) -> Mesh {
    let (r, h) = (radius, height / 2.0);
    let wall = 0.10 * r;
    let mut out = Mesh::default();
    // Pied, bobinage, axe creux, puis cloche ouverte sur le dessus.
    out.add(&lathe(
        &[[0.80 * r, -h], [0.80 * r, -0.80 * h], [0.62 * r, -0.66 * h]],
        24,
        Metal,
    ));
    out.add(&lathe(
        &[[0.45 * r, -0.66 * h], [0.45 * r, 0.62 * h]],
        12,
        Metal,
    ));
    for i in 0..12 {
        let (s, c) = (TAU * f64::from(i) / 12.0).sin_cos();
        let tooth = block([0.36 * r, 0.24 * r, 1.05 * h], Copper).shift([0.64 * r, 0.0, 0.0]);
        out.add(&tooth.map(|[x, y, z]| [c * x - s * y, s * x + c * y, z]));
    }
    let inner = circle([0.0; 2], r - wall, 32);
    out.add(&prism(
        &circle([0.0; 2], r, 32),
        &[inner],
        -0.50 * h,
        0.64 * h,
        Metal,
    ));
    let window = |i: u32| {
        let mid = TAU * f64::from(i) / 6.0;
        let edge = |q: f64, a: f64| [q * r * (mid + a).cos(), q * r * (mid + a).sin()];
        let outer = [-0.36, -0.12, 0.12, 0.36].map(|a| edge(0.80, a));
        let inner = [0.26, -0.26].map(|a| edge(0.42, a));
        [outer.as_slice(), &inner].concat()
    };
    let windows: Vec<_> = (0..6).map(window).collect();
    out.add(&prism(
        &circle([0.0; 2], r, 32),
        &windows,
        0.64 * h,
        0.82 * h,
        Metal,
    ));
    out.add(&lathe(&[[0.30 * r, 0.82 * h], [0.26 * r, h]], 16, Metal));
    out
}

pub(crate) struct Prop {
    pub(crate) diameter: f64,
    pub(crate) height: f64,
    pub(crate) pitch: f64,
    pub(crate) blades: u32,
    /// Vue de dessus, tourne dans le sens direct.
    pub(crate) direct: bool,
}

pub(crate) fn prop(p: &Prop) -> Mesh {
    let (tip, h) = (p.diameter / 2.0, p.height / 2.0);
    let hub = 0.10 * tip;
    let mut out = lathe(
        &[[hub, -h], [hub, 0.2 * h], [0.8 * hub, 0.4 * h]],
        20,
        Plastic,
    );
    out.add(&prism(
        &circle([0.0; 2], 0.62 * hub, 6),
        &[],
        0.4 * h,
        h,
        Metal,
    ));
    for i in 0..p.blades {
        let turn = TAU * f64::from(i) / f64::from(p.blades);
        out.add(&blade(p, 0.75 * hub, tip, turn));
    }
    if p.direct { out } else { out.mirror() }
}

/// Le calage suit le pas de la fiche ; près du moyeu, la corde se réduit pour tenir dans la hauteur.
fn blade(p: &Prop, root: f64, tip: f64, turn: f64) -> Mesh {
    /// Rayon et corde, en parts du rayon.
    const CHORDS: [[f64; 2]; 10] = [
        [0.0, 0.13],
        [0.10, 0.17],
        [0.22, 0.215],
        [0.36, 0.24],
        [0.52, 0.235],
        [0.68, 0.215],
        [0.82, 0.18],
        [0.92, 0.14],
        [0.98, 0.09],
        [1.0, 0.045],
    ];
    /// Le long de la corde, puis épaisseur et creux en parts de l'épaisseur.
    const SECTION: [[f64; 2]; 8] = [
        [0.50, 0.0],
        [0.36, 0.75],
        [0.05, 1.0],
        [-0.28, 0.55],
        [-0.50, -0.25],
        [-0.28, -0.10],
        [0.05, 0.05],
        [0.36, -0.25],
    ];
    let mut out = Mesh::default();
    for [q, chord] in CHORDS {
        let r = root + q * (tip - root);
        let thick = ((1.9 - 1.1 * q) * MM * p.diameter / 0.127).min(0.25 * p.height);
        let (sin, cos) = (p.pitch / (TAU * r)).atan().sin_cos();
        let chord = (chord * tip).min((0.96 * p.height - 1.3 * thick) / sin);
        for [along, up] in SECTION {
            let (s, n) = (along * chord, (up - 0.375) * thick);
            let (across, z) = (s * cos - n * sin, s * sin + n * cos);
            // Enroulé sur le cylindre de rayon r : aucun point ne dépasse le diamètre.
            let (sa, ca) = (turn + across / r).sin_cos();
            out.points.push([r * ca, r * sa, z]);
        }
    }
    skin(&mut out, SECTION.len(), Plastic);
    out
}

/// Fils et prise compris dans la boîte de la fiche.
pub(crate) fn battery([x, y, z]: P3) -> Mesh {
    let inset = (0.6 * MM).min(0.03 * y.min(z));
    let half = (8.0 * MM).min(0.2 * x);
    let mut out = soft([x, y - 2.0 * inset, z - 2.0 * inset], 3.0 * MM, Wrap);
    // La sangle atteint la hauteur et la largeur exactes.
    let ring = |[a, b]: P2| rounded([a, b], (3.0 * MM).min(0.2 * a.min(b)), 3);
    let (outer, inner) = (ring([y, z]), ring([y - 4.0 * inset, z - 4.0 * inset]));
    out.add(&forward(prism(&outer, &[inner], -half, half, Chip)));
    out
}

pub(crate) fn camera([x, y, z]: P3) -> Mesh {
    let front = 0.22 * x;
    let r = 0.40 * y.min(z);
    let mut out =
        soft([front + x / 2.0, y, z], 2.0 * MM, Chip).shift([(front - x / 2.0) / 2.0, 0.0, 0.0]);
    let ring = circle([0.0; 2], 0.78 * r, 24);
    out.add(&forward(prism(
        &circle([0.0; 2], r, 24),
        &[ring],
        front,
        x / 2.0,
        Metal,
    )));
    out.add(&forward(lathe(
        &[[0.78 * r, front], [0.78 * r, 0.40 * x], [0.4 * r, 0.47 * x]],
        24,
        Lens,
    )));
    out
}

/// Charge : une petite caméra d'action sans marque.
pub(crate) fn payload([x, y, z]: P3) -> Mesh {
    let front = 0.36 * x;
    let mut out = soft([z, y, front + x / 2.0], 4.0 * MM, Chip)
        .shift([0.0, 0.0, (front - x / 2.0) / 2.0])
        .map(|[a, b, c]| [c, b, -a]);
    // Objectif rond au milieu : aucun modèle du commerce n'est imité.
    let r = 0.30 * y.min(z);
    let ring = circle([0.0; 2], 0.8 * r, 24);
    out.add(&forward(prism(
        &circle([0.0; 2], r, 24),
        &[ring],
        front,
        x / 2.0,
        Metal,
    )));
    out.add(&forward(lathe(
        &[[0.8 * r, front], [0.8 * r, 0.42 * x], [0.4 * r, 0.47 * x]],
        24,
        Lens,
    )));
    out
}

/// Carte aux coins échancrés pour ses vis, puces dessus et dessous.
pub(crate) fn board([x, y, z]: P3, esc: bool) -> Mesh {
    let (a, b, bite) = (x / 2.0, y / 2.0, 0.12 * x.min(y));
    let corner = [[a, b - bite], [a - bite, b - bite], [a - bite, b]];
    let mut outline = vec![];
    for (q, [sx, sy]) in [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]]
        .into_iter()
        .enumerate()
    {
        let mut c = corner.map(|p| [sx * p[0], sy * p[1]]);
        if q % 2 == 1 {
            c.reverse();
        }
        outline.extend(c);
    }
    let half = z / 2.0;
    let mut out = prism(&outline, &[], -0.16 * z, 0.16 * z, Board);
    let mut chip = |[w, d]: P2, [px, py]: P2, up: bool, role| {
        let (low, high) = if up {
            (0.16 * z, half)
        } else {
            (-half, -0.16 * z)
        };
        let part = block([w * x, d * y, high - low], role);
        out.add(&part.shift([px * x, py * y, (low + high) / 2.0]));
    };
    if esc {
        for i in 0..4 {
            let px = -0.27 + 0.18 * f64::from(i);
            for py in [-0.33, 0.33] {
                chip([0.13, 0.16], [px, py], true, Chip);
                chip([0.13, 0.16], [px, py], false, Chip);
            }
        }
        chip([0.10, 0.34], [-0.42, 0.0], true, Metal);
    } else {
        chip([0.24, 0.24], [0.02, 0.04], true, Chip);
        chip([0.13, 0.13], [0.27, -0.16], true, Metal);
        chip([0.30, 0.18], [-0.05, -0.28], false, Chip);
        chip([0.16, 0.24], [-0.40, 0.0], true, Metal);
    }
    out
}

pub(crate) fn receiver([x, y, z]: P3) -> Mesh {
    let mut out = block([x, y, 0.3 * z], Board).shift([0.0, 0.0, -0.35 * z]);
    let mut chip = |w: f64, d: f64, px: f64, role| {
        out.add(&block([w * x, d * y, 0.8 * z], role).shift([px * x, 0.0, 0.1 * z]));
    };
    chip(0.42, 0.66, -0.12, Chip);
    chip(0.14, 0.36, 0.34, Metal);
    out
}

/// Bras, sur sa fiche : de sa vis sur le corps à l'axe du moteur, avec une platine ronde au bout.
pub(crate) struct Arm {
    pub(crate) length: f64,
    pub(crate) width: f64,
    pub(crate) thick: f64,
    pub(crate) plate: f64,
    /// Diamètre du cercle des vis du moteur.
    pub(crate) mount: Option<f64>,
}

/// Rayon d'une vis du corps, plus petit sur un bras fin.
fn screw(width: f64) -> f64 {
    (3.0 * MM).min(0.25 * width)
}

/// Vis du corps à l'origine, moteur le long de x. Le pied est arrondi autour de sa vis.
pub(crate) fn arm(a: &Arm) -> Mesh {
    let (half, far) = (a.width / 2.0, a.length);
    let mut holes = vec![
        circle([0.0; 2], screw(a.width), 12),
        circle([far, 0.0], (3.0 * MM).min(0.27 * a.plate), 12),
    ];
    for k in 0..4 {
        let Some(r) = a.mount.map(|m| m / 2.0) else {
            break;
        };
        let (s, c) = (TAU * (f64::from(k) + 0.5) / 4.0).sin_cos();
        holes.push(circle([far + r * c, r * s], (1.6 * MM).min(0.2 * r), 8));
    }
    let arc = |center: f64, r: f64, from: f64, to: f64, n: u32| {
        (0..=n).map(move |i| {
            let (s, c) = (from + (to - from) * f64::from(i) / f64::from(n)).sin_cos();
            [center + r * c, r * s]
        })
    };
    let mut outline: Vec<P2> = if half < a.plate {
        let neck = TAU / 2.0 - (half / a.plate).asin();
        arc(far, a.plate, -neck, neck, 24).collect()
    } else {
        vec![[far + a.plate, -half], [far + a.plate, half]]
    };
    outline.extend(arc(0.0, half, TAU / 4.0, 0.75 * TAU, 12));
    prism(&outline, &holes, -a.thick / 2.0, a.thick / 2.0, Carbon)
}

/// Contour d'une plaque : demi-longueur, demi-largeur, taille plus fine au milieu.
fn plate(a: f64, b: f64, slot: Option<P2>) -> Vec<P2> {
    let (waist, nose) = (0.86 * b, a - (7.0 * MM).min(0.2 * a));
    let half = [
        [nose, b],
        [0.52 * a, b],
        [0.44 * a, waist],
        [-0.44 * a, waist],
        [-0.52 * a, b],
        [-nose, b],
    ];
    let mut out = vec![[a, 0.76 * b]];
    out.extend(half);
    out.extend([[-a, 0.70 * b], [-a, -0.70 * b]]);
    out.extend(half.iter().rev().map(|p| [p[0], -p[1]]));
    out.push([a, -0.76 * b]);
    if let Some([depth, wide]) = slot {
        // Ouverture à l'avant pour la caméra.
        out.extend([[a, -wide], [depth, -wide], [depth, wide], [a, wide]]);
    }
    out
}

pub(crate) struct Body {
    pub(crate) bottom: Mesh,
    pub(crate) top: Mesh,
    pub(crate) posts: Mesh,
}

/// Ce que porte le corps, vu de son centre : milieu et demi-côtés.
pub(crate) struct Held {
    pub(crate) camera: (P3, P3),
    pub(crate) fc: (P3, P3),
    pub(crate) receiver: Option<(P3, P3)>,
    /// Vis des bras, à l'avant gauche, et largeur d'un bras.
    pub(crate) arms: Option<(P2, f64)>,
}

/// Corps du châssis, dans la boîte de sa fiche. Les mesures données ici ne sont que du dessin.
pub(crate) fn body(size: P3, held: &Held) -> Body {
    let [a, b, h] = size.map(|s| s / 2.0);
    let thick = (2.0 * MM).min(0.4 * h);
    let (low, high) = (thick - h, h - thick);
    let vent = |x: f64, w: f64, d: f64| -> Vec<P2> {
        let [w, d] = [w * a, d * b];
        let hole = rounded([w, d], 0.45 * w.min(d), 3);
        hole.into_iter().map(|p| [p[0] + x * a, p[1]]).collect()
    };
    let under = [
        vent(-0.76, 0.165, 0.889),
        vent(0.72, 0.306, 0.622),
        vent(0.0, 0.212, 0.80),
    ];
    let over = [
        vent(-0.80, 0.141, 0.889),
        vent(-0.42, 0.259, 0.533),
        vent(0.0, 0.306, 0.622),
        vent(0.40, 0.212, 0.622),
    ];
    let (at, cam) = held.camera;
    let slot = [at[0] - cam[0] - 1.0 * MM, cam[1] + 1.5 * MM];
    let open = (0.52..0.98).contains(&(slot[0] / a)) && slot[1] < 0.72 * b;
    let bottom = prism(&plate(a, b, None), &under, -h, low, Carbon);
    let top = prism(&plate(a, b, open.then_some(slot)), &over, high, h, Carbon);

    let mut posts = Mesh::default();
    // Une petite pièce qui sortirait du corps n'est pas dessinée.
    let mut add = |mesh: Mesh| {
        let (from, to) = mesh.bounds();
        if (0..3).all(|k| from[k] >= -size[k] / 2.0 && to[k] <= size[k] / 2.0) {
            posts.add(&mesh);
        }
    };
    let round = |[x, y]: P2, r, n, top| prism(&circle([x, y], r, n), &[], low, top, Metal);
    let thin = (3.0 * MM).min(0.14 * b);
    for side in [1.0, -1.0] {
        add(round(
            [a - (7.0 * MM).min(0.2 * a), side * 0.80 * b],
            thin,
            12,
            high,
        ));
        add(round([-0.7 * a, side * 0.84 * b], thin, 12, high));
        if let Some(([x, y], width)) = held.arms {
            add(round([x, side * y], screw(width), 12, high));
            add(round([-x, side * y], screw(width), 12, high));
        }
        // Vis de la pile, dans les coins échancrés des cartes.
        let (fc, half) = held.fc;
        let (bite, top) = (0.1334 * half[0].min(half[1]), fc[2] + half[2]);
        for end in [1.0, -1.0] {
            let at = [
                fc[0] + end * (half[0] - bite),
                fc[1] + side * (half[1] - bite),
            ];
            if top > low {
                add(round(at, 0.542 * bite, 8, top));
            }
        }
        // Joue de la caméra, debout contre elle.
        let (front, back) = (at[0] + 0.62 * cam[0], at[0] - 0.8 * cam[0]);
        let cheek = [
            [back, low],
            [front, low],
            [front, 0.4 * high],
            [front - 0.352 * (front - back), high],
            [back, high],
        ];
        let half = (1.0 * MM).min(0.1 * cam[1]);
        let near = at[1] + side * (cam[1] + 1.4 * half);
        let cheek = prism(&cheek, &[], -half, half, Chip);
        add(cheek.map(|[x, y, z]| [x, near - z, y]));
    }
    // Tablette sous le récepteur, entre les entretoises arrière.
    if let Some((at, half)) = held.receiver {
        let thick = (1.5 * MM).min(0.2 * h);
        let shelf = block([2.0 * (half[0] + 1.0 * MM), 1.68 * b, thick], Chip);
        add(shelf.shift([at[0], 0.0, at[2] - half[2] - thick / 2.0]));
    }
    Body { bottom, top, posts }
}

/// Entretoise entre deux hauteurs ; sans masse dans les fiches.
pub(crate) fn spacer(radius: f64, low: f64, high: f64, role: Role) -> Mesh {
    prism(&circle([0.0; 2], radius, 12), &[], low, high, role)
}
