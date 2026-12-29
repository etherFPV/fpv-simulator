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
fn soft([x, y, z]: P3, radius: f64, cut: f64, role: Role) -> Mesh {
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

pub fn motor(radius: f64, height: f64) -> Mesh {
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

pub struct Prop {
    pub diameter: f64,
    pub height: f64,
    pub pitch: f64,
    pub blades: u32,
    /// Vue de dessus, tourne dans le sens direct.
    pub direct: bool,
}

pub fn prop(p: &Prop) -> Mesh {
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
        let thick = (1.9 - 1.1 * q) * MM * p.diameter / 0.127;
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
pub fn battery([x, y, z]: P3) -> Mesh {
    let inset = 0.6 * MM;
    let mut out = soft(
        [x, y - 2.0 * inset, z - 2.0 * inset],
        3.0 * MM,
        1.5 * MM,
        Wrap,
    );
    // La sangle atteint la hauteur et la largeur exactes.
    let ring = |[a, b]: P2| rounded([a, b], 3.0 * MM, 3);
    let (outer, inner) = (ring([y, z]), ring([y - 4.0 * inset, z - 4.0 * inset]));
    out.add(&forward(prism(&outer, &[inner], -8.0 * MM, 8.0 * MM, Chip)));
    out
}

pub fn camera([x, y, z]: P3) -> Mesh {
    let front = 0.22 * x;
    let r = 0.40 * y.min(z);
    let mut out = soft([front + x / 2.0, y, z], 2.0 * MM, 1.0 * MM, Chip).shift([
        (front - x / 2.0) / 2.0,
        0.0,
        0.0,
    ]);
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
pub fn payload([x, y, z]: P3) -> Mesh {
    let front = 0.36 * x;
    let mut out = soft([z, y, front + x / 2.0], 4.0 * MM, 1.5 * MM, Chip)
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
pub fn board([x, y, z]: P3, esc: bool) -> Mesh {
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

pub fn receiver([x, y, z]: P3) -> Mesh {
    let mut out = block([x, y, 0.3 * z], Board).shift([0.0, 0.0, -0.35 * z]);
    let mut chip = |w: f64, d: f64, px: f64, role| {
        out.add(&block([w * x, d * y, 0.8 * z], role).shift([px * x, 0.0, 0.1 * z]));
    };
    chip(0.42, 0.66, -0.12, Chip);
    chip(0.14, 0.36, 0.34, Metal);
    out
}

/// Bras : une boîte tournée autour de z. Seul ce volume compte dans le calcul.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub center: P3,
    pub yaw: f64,
    pub size: P3,
}

/// Mesures du châssis que la fiche ne donne pas encore : toutes « supposé ».
pub struct Frame {
    pub size: P3,
    pub arm_width: f64,
    pub arm_thick: f64,
    pub plate: f64,
    /// Vis du premier bras, avant gauche ; les autres par symétrie.
    pub root: P2,
}

impl Frame {
    pub fn arm(&self, motor: P2, top: f64, mount: f64) -> Arm {
        let root = [
            motor[0].signum() * self.root[0],
            motor[1].signum() * self.root[1],
        ];
        let d = [motor[0] - root[0], motor[1] - root[1]];
        let far = d[0].hypot(d[1]);
        // De l'arrière de la vis du corps au bout de la platine.
        let (from, to) = (-self.arm_width / 2.0, far + pad(mount));
        let mid = (from + to) / 2.0 / far;
        Arm {
            center: [
                root[0] + mid * d[0],
                root[1] + mid * d[1],
                top - self.arm_thick / 2.0,
            ],
            yaw: d[1].atan2(d[0]),
            size: [to - from, self.arm_width, self.arm_thick],
        }
    }
}

const POST: f64 = 3.0 * MM;

/// Rayon de la platine qui porte les vis du moteur, plus large que le bras.
pub fn pad(mount: f64) -> f64 {
    mount / 2.0 + 3.2 * MM
}

/// `mount` : diamètre du cercle des vis du moteur. Le bras a la largeur de sa boîte, sauf la platine.
pub fn arm(size: P3, mount: f64) -> Mesh {
    let [x, y, z] = size;
    let (pad, half) = (pad(mount), y / 2.0);
    let (foot, reach) = (half - x / 2.0, x / 2.0 - pad);
    let mut holes = vec![
        circle([foot, 0.0], POST, 12),
        circle([reach, 0.0], 3.0 * MM, 12),
    ];
    for k in 0..4 {
        let (s, c) = (TAU * (f64::from(k) + 0.5) / 4.0).sin_cos();
        holes.push(circle(
            [reach + mount / 2.0 * c, mount / 2.0 * s],
            1.6 * MM,
            8,
        ));
    }
    let neck = TAU / 2.0 - (half / pad).asin();
    let arc = |center: f64, r: f64, from: f64, to: f64, n: u32| {
        (0..=n).map(move |i| {
            let (s, c) = (from + (to - from) * f64::from(i) / f64::from(n)).sin_cos();
            [center + r * c, r * s]
        })
    };
    let mut outline: Vec<P2> = arc(reach, pad, -neck, neck, 24).collect();
    outline.extend(arc(foot, half, TAU / 4.0, 0.75 * TAU, 12));
    prism(&outline, &holes, -z / 2.0, z / 2.0, Carbon)
}

/// Contour d'une plaque : demi-longueur, demi-largeur, taille plus fine au milieu.
fn plate(a: f64, b: f64, slot: Option<P2>) -> Vec<P2> {
    let waist = 0.86 * b;
    let half = [
        [a - 7.0 * MM, b],
        [0.52 * a, b],
        [0.44 * a, waist],
        [-0.44 * a, waist],
        [-0.52 * a, b],
        [7.0 * MM - a, b],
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

pub struct Body {
    pub bottom: Mesh,
    pub top: Mesh,
    pub posts: Mesh,
}

/// Corps du châssis, dans la boîte de la fiche. `cam` : place, taille et demi-longueur occupée.
pub fn body(f: &Frame, cam: (P3, P3, f64), stack_at: (P2, f64), receiver: (P3, P3)) -> Body {
    let [a, b, h] = f.size.map(|s| s / 2.0);
    let (at, size, reach) = cam;
    let wide = size[1] / 2.0 + 1.5 * MM;
    let slot = [at[0] - reach - 1.0 * MM, wide];
    let mut feet: Vec<P2> = vec![];
    for sy in [1.0, -1.0] {
        feet.extend([[f.root[0], sy * f.root[1]], [-f.root[0], sy * f.root[1]]]);
        feet.extend([[a - 7.0 * MM, sy * 0.80 * b], [0.7 * -a, sy * 0.84 * b]]);
    }
    let ([sx, sy], top_z) = stack_at;
    let vent = |x: f64, w: f64, d: f64| -> Vec<P2> {
        let hole = rounded([w, d], 0.45 * w.min(d), 3);
        hole.into_iter().map(|p| [p[0] + x, p[1]]).collect()
    };
    let under = [
        vent(-0.76 * a, 14.0 * MM, 20.0 * MM),
        vent(0.72 * a, 26.0 * MM, 14.0 * MM),
        vent(0.0, 18.0 * MM, 18.0 * MM),
    ];
    let over = [
        vent(-0.80 * a, 12.0 * MM, 20.0 * MM),
        vent(-0.42 * a, 22.0 * MM, 12.0 * MM),
        vent(0.0, 26.0 * MM, 14.0 * MM),
        vent(0.40 * a, 18.0 * MM, 14.0 * MM),
    ];
    let bottom = prism(&plate(a, b, None), &under, -h, f.plate - h, Carbon);
    let top = prism(&plate(a, b, Some(slot)), &over, h - f.plate, h, Carbon);
    let mut posts = Mesh::default();
    let (low, high) = (f.plate - h, h - f.plate);
    for foot in &feet {
        posts.add(&prism(&circle(*foot, POST, 12), &[], low, high, Metal));
    }
    for [x, y] in [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]] {
        posts.add(&prism(
            &circle([x * sx, y * sy], 1.3 * MM, 8),
            &[],
            low,
            top_z,
            Metal,
        ));
    }
    // Joues de la caméra.
    let (front, back) = (at[0] + 0.62 * reach, at[0] - 0.8 * reach);
    let cheek = [
        [back, low],
        [front, low],
        [front, 0.4 * high],
        [front - 8.0 * MM, high],
        [back, high],
    ];
    for side in [1.0, -1.0] {
        let from = side * (size[1] / 2.0 + 0.4 * MM) + if side < 0.0 { 0.0 } else { 2.0 * MM };
        let plate = prism(&cheek, &[], -from, 2.0 * MM - from, Chip);
        posts.add(&plate.map(|[x, y, z]| [x, -z, y]));
    }
    // Tablette du récepteur, entre les deux entretoises arrière.
    let ([rx, _, rz], [rl, _, rh]) = receiver;
    let shelf = block([rl + 2.0 * MM, 1.68 * b, 1.5 * MM], Chip);
    posts.add(&shelf.shift([rx, 0.0, rz - rh / 2.0 - 0.75 * MM]));
    Body { bottom, top, posts }
}

/// Entretoise entre deux hauteurs ; dessinée seulement, sans masse dans la fiche.
pub fn spacer(radius: f64, low: f64, high: f64, role: Role) -> Mesh {
    prism(&circle([0.0; 2], radius, 12), &[], low, high, role)
}
