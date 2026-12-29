//! Volumes fermés : prismes, empilements de contours et formes tournées.
use std::f64::consts::TAU;

pub(crate) type P2 = [f64; 2];
pub(crate) type P3 = [f64; 3];

/// Matière à colorer ; la couleur vient du thème.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Carbon,
    Metal,
    Copper,
    Plastic,
    Board,
    Chip,
    Wrap,
    Lens,
}

/// Triangles dans le sens direct, vus du dehors, en repère FLU.
#[derive(Clone, Default)]
pub(crate) struct Mesh {
    pub points: Vec<P3>,
    pub triangles: Vec<([u32; 3], Role)>,
}

impl Mesh {
    pub fn add(&mut self, other: &Self) -> &mut Self {
        let first = self.points.len() as u32;
        self.points.extend(&other.points);
        let moved = |(t, role): &([u32; 3], Role)| (t.map(|v| v + first), *role);
        self.triangles.extend(other.triangles.iter().map(moved));
        self
    }

    /// Déplacement sans réflexion.
    pub fn map(mut self, f: impl Fn(P3) -> P3) -> Self {
        for p in &mut self.points {
            *p = f(*p);
        }
        self
    }

    /// Image dans un miroir, gauche et droite échangées.
    pub fn mirror(self) -> Self {
        let mut out = self.map(|[x, y, z]| [x, -y, z]);
        for (t, _) in &mut out.triangles {
            t.swap(1, 2);
        }
        out
    }

    pub fn shift(self, by: P3) -> Self {
        self.map(|p| std::array::from_fn(|k| p[k] + by[k]))
    }

    pub fn bounds(&self) -> (P3, P3) {
        let pick = |f: fn(f64, f64) -> f64, start| {
            let all = self.points.iter();
            all.fold([start; 3], |a, p| std::array::from_fn(|k| f(a[k], p[k])))
        };
        (pick(f64::min, f64::MAX), pick(f64::max, f64::MIN))
    }
}

pub(crate) fn circle(center: P2, radius: f64, n: usize) -> Vec<P2> {
    let at = |i: usize| (TAU * i as f64 / n as f64).sin_cos();
    (0..n)
        .map(at)
        .map(|(s, c)| [center[0] + radius * c, center[1] + radius * s])
        .collect()
}

/// Rectangle aux coins ronds, centré, de côtés exacts.
pub(crate) fn rounded(size: P2, radius: f64, steps: usize) -> Vec<P2> {
    let half = size.map(|s| s / 2.0 - radius);
    let signs = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
    let mut out = vec![];
    for (q, sign) in signs.into_iter().enumerate() {
        for i in 0..=steps {
            let (s, c) = (TAU / 4.0 * (q as f64 + i as f64 / steps as f64)).sin_cos();
            out.push([
                sign[0] * half[0] + radius * c,
                sign[1] * half[1] + radius * s,
            ]);
        }
    }
    // Un bout en demi-cercle donne deux fois le même point.
    let same = |a: &mut P2, b: &mut P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
    out.dedup_by(same);
    if same(&mut out[0].clone(), &mut out[out.len() - 1].clone()) {
        out.pop();
    }
    out
}

pub(crate) fn block([x, y, z]: P3, role: Role) -> Mesh {
    let (x, y) = (x / 2.0, y / 2.0);
    prism(
        &[[x, y], [-x, y], [-x, -y], [x, -y]],
        &[],
        -z / 2.0,
        z / 2.0,
        role,
    )
}

/// Aucun point commun, aucun côté croisé.
fn apart(one: &[P2], two: &[P2]) -> bool {
    let sides =
        |r: &[P2]| -> Vec<[P2; 2]> { (0..r.len()).map(|i| [r[i], r[(i + 1) % r.len()]]).collect() };
    let turn = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let meet = |[a, b]: [P2; 2], [c, d]: [P2; 2]| {
        // Deux côtés alignés mais éloignés ne se touchent pas.
        let close =
            (0..2).all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]));
        close && turn(a, b, c) * turn(a, b, d) <= 0.0 && turn(c, d, a) * turn(c, d, b) <= 0.0
    };
    let two = sides(two);
    !(sides(one).iter()).any(|s| two.iter().any(|t| meet(*s, *t)))
}

/// Ce point est entouré par un nombre impair de contours.
fn inside<'a>(rings: impl IntoIterator<Item = &'a Vec<P2>>, [x, y]: P2) -> bool {
    let crossed = |r: &Vec<P2>| {
        let sides = (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]));
        let over = |(a, b): &(P2, P2)| {
            (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        };
        sides.filter(over).count()
    };
    rings.into_iter().map(crossed).sum::<usize>() % 2 == 1
}

/// Contour direct sans croisement, percé de trous directs, monté de `low` à `high`. Un trou qui ne
/// tient pas en entier dans la matière est laissé plein : une fiche étrange donne un dessin simple.
pub(crate) fn prism(outline: &[P2], holes: &[Vec<P2>], low: f64, high: f64, role: Role) -> Mesh {
    let mut mesh = Mesh::default();
    let mut rings = vec![outline.to_vec()];
    for hole in holes {
        if inside(&rings, hole[0]) && rings.iter().all(|r| apart(r, hole)) {
            rings.push(hole.iter().rev().copied().collect());
        }
    }
    let mut starts = vec![];
    for ring in &rings {
        starts.push(mesh.points.len() as u32);
        mesh.points.extend(ring.iter().map(|p| [p[0], p[1], low]));
        mesh.points.extend(ring.iter().map(|p| [p[0], p[1], high]));
    }
    for (ring, start) in rings.iter().zip(&starts) {
        wall(
            &mut mesh,
            *start,
            start + ring.len() as u32,
            ring.len(),
            role,
        );
    }
    // Rang d'un point parmi tous les contours, vers son sommet du bas.
    let low_of: Vec<_> = rings
        .iter()
        .zip(&starts)
        .flat_map(|(r, s)| (0..r.len() as u32).map(move |i| (s + i, r.len() as u32)))
        .collect();
    for [a, b, c] in triangulate(&rings) {
        let [a, b, c] = [a, b, c].map(|i| low_of[i]);
        mesh.triangles.push(([a.0, c.0, b.0], role));
        mesh.triangles
            .push(([a.0 + a.1, b.0 + b.1, c.0 + c.1], role));
    }
    mesh
}

/// Contours convexes de même nombre de points, empilés vers le haut.
pub(crate) fn stack(layers: &[(f64, Vec<P2>)], role: Role) -> Mesh {
    let mut mesh = Mesh::default();
    let n = layers[0].1.len();
    for (z, ring) in layers {
        mesh.points.extend(ring.iter().map(|p| [p[0], p[1], *z]));
    }
    skin(&mut mesh, n, role);
    mesh
}

/// Parois et bouts d'une suite d'anneaux de `n` points.
pub(crate) fn skin(mesh: &mut Mesh, n: usize, role: Role) {
    let count = n as u32;
    let last = mesh.points.len() as u32 - count;
    for low in (0..last).step_by(n) {
        wall(mesh, low, low + count, n, role);
    }
    for i in 1..count - 1 {
        mesh.triangles.push(([0, i + 1, i], role));
        mesh.triangles.push(([last, last + i, last + i + 1], role));
    }
}

fn wall(mesh: &mut Mesh, low: u32, high: u32, n: usize, role: Role) {
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        mesh.triangles.push(([low + i, low + j, high + j], role));
        mesh.triangles.push(([low + i, high + j, high + i], role));
    }
}

/// Profil `(rayon, z)` de bas en haut, tourné autour de z.
pub(crate) fn lathe(profile: &[P2], n: usize, role: Role) -> Mesh {
    let layers: Vec<_> = profile
        .iter()
        .map(|[r, z]| (*z, circle([0.0; 2], *r, n)))
        .collect();
    stack(&layers, role)
}

/// Contour et trous, sans point commun. Rangs dans leur suite, sens direct.
fn triangulate(rings: &[Vec<P2>]) -> Vec<[usize; 3]> {
    use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
    let mut net = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    // `spade` range les sommets dans l'ordre où ils arrivent.
    for (rank, p) in rings.iter().flatten().enumerate() {
        let vertex = net.insert(Point2::new(p[0], p[1])).expect("point fini");
        assert_eq!(vertex.index(), rank, "point en double");
    }
    let mut start = 0;
    for ring in rings {
        for i in 0..ring.len() {
            let [a, b] = [i, (i + 1) % ring.len()].map(|k| start + k);
            let [a, b] = [a, b].map(spade::handles::FixedVertexHandle::from_index);
            net.add_constraint(a, b);
        }
        start += ring.len();
    }
    net.inner_faces()
        .filter(|f| {
            let c = f.center();
            inside(rings, [c.x, c.y])
        })
        .map(|f| f.vertices().map(|v| v.index()))
        .collect()
}
