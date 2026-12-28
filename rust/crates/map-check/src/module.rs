//! Écart entre l'aspect d'un module et sa forme de collision, dans les deux sens.
use glam::DVec3;
use parry3d_f64::bounding_volume::Aabb;
use parry3d_f64::partitioning::{Bvh, BvhBuildStrategy};
use parry3d_f64::query::PointQuery;
use parry3d_f64::shape::Triangle;
use std::fmt;

/// Écart admis. Conception du générateur de cartes, section 9.
pub const ALLOWED_M: f64 = 0.05;
/// L'écart rendu dépasse le vrai de cela au plus, sauf sous `SMALL_M`.
const PRECISION_M: f64 = 1e-3;
/// Sous cet écart, cinq fois plus petit que la limite, la valeur exacte n'est pas cherchée.
const SMALL_M: f64 = 0.01;
/// Dans chaque maillage : limite de `drone-map module add`.
const MAX_TRIANGLES: usize = 200_000;
/// Points mesurés dans chaque sens : quatre par triangle du plus gros modèle, et autant pour
/// découper les faces.
const MAX_POINTS: usize = 8 * MAX_TRIANGLES;
/// Points encore mesurés une fois l'écart trop grand, pour le chiffrer : loin de l'autre maillage,
/// une mesure coûte bien plus cher.
const POINTS_ONCE_TOO_FAR: usize = 2_000;
/// Deux fois l'aire, en m², sous laquelle un triangle n'est qu'une ligne ou un point.
const FLAT_M2: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub visual_to_proxy_m: f64,
    pub proxy_to_visual_m: f64,
    /// Point mesuré le plus éloigné de l'autre maillage.
    pub worst_at: DVec3,
}

impl Gap {
    pub fn accepted(&self) -> bool {
        self.visual_to_proxy_m.max(self.proxy_to_visual_m) <= ALLOWED_M
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyRefused {
    Empty,
    TooManyTriangles,
    /// Réduit à une ligne ou à un point.
    FlatTriangle,
    /// Valeur infinie, absente ou démesurée.
    NotFinite,
    /// Départager les deux formes demanderait trop de mesures.
    TooComplex,
}

/// Aucun écart n'a pu être établi : le module n'entre pas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GapRefused {
    pub why: WhyRefused,
    /// Le défaut est dans le proxy, sinon dans le visuel.
    pub in_proxy: bool,
    /// `None` : tout le maillage est en cause, ou aucun sommet du triangle n'est utilisable.
    pub at: Option<DVec3>,
}

impl fmt::Display for GapRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} : ", if self.in_proxy { "proxy" } else { "visuel" })?;
        match self.why {
            WhyRefused::Empty => write!(f, "aucun triangle")?,
            WhyRefused::TooManyTriangles => write!(f, "plus de {MAX_TRIANGLES} triangles")?,
            WhyRefused::FlatTriangle => write!(f, "triangle réduit à une ligne ou à un point")?,
            WhyRefused::NotFinite => write!(f, "coordonnée infinie, absente ou démesurée")?,
            WhyRefused::TooComplex => write!(f, "forme trop compliquée à comparer")?,
        }
        match self.at {
            Some(at) => write!(f, ", en {at:.3}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for GapRefused {}

/// Triangles en mètres, ENU. Les deux sens : distance du point du visuel le plus éloigné du proxy, et
/// l'inverse.
///
/// L'écart rendu n'est jamais sous le vrai tant qu'il est accepté : il le dépasse de 1 mm au plus,
/// ou reste sous 1 cm. Un module un peu sous 5 cm peut donc être refusé, jamais l'inverse. Au-delà de
/// 5 cm, sur un gros modèle, le vrai écart peut être plus grand encore.
pub fn module_gap(visual: &[[DVec3; 3]], proxy: &[[DVec3; 3]]) -> Result<Gap, GapRefused> {
    for (mesh, in_proxy) in [(visual, false), (proxy, true)] {
        let refused = |(why, at)| GapRefused { why, in_proxy, at };
        usable(mesh).map_err(refused)?;
    }
    let search = |from, to, in_proxy| {
        let why = WhyRefused::TooComplex;
        farthest(from, to).map_err(|at| GapRefused {
            why,
            in_proxy,
            at: Some(at),
        })
    };
    let there = search(visual, proxy, false)?;
    let back = search(proxy, visual, true)?;
    Ok(Gap {
        visual_to_proxy_m: there.0,
        proxy_to_visual_m: back.0,
        worst_at: if there.0 >= back.0 { there.1 } else { back.1 },
    })
}

fn usable(mesh: &[[DVec3; 3]]) -> Result<(), (WhyRefused, Option<DVec3>)> {
    if mesh.is_empty() {
        return Err((WhyRefused::Empty, None));
    }
    if mesh.len() > MAX_TRIANGLES {
        return Err((WhyRefused::TooManyTriangles, None));
    }
    for corners in mesh {
        let [a, b, c] = *corners;
        let area = (b - a).cross(c - a).length();
        let at = corners.iter().copied().find(|p| p.is_finite());
        if !area.is_finite() {
            return Err((WhyRefused::NotFinite, at));
        }
        if area <= FLAT_M2 {
            return Err((WhyRefused::FlatTriangle, at));
        }
    }
    Ok(())
}

/// Majorant de la distance à `to` sur toutes les faces de `from`, et point mesuré le plus loin ; ou
/// lieu où le compte de points est épuisé.
///
/// Un pas fixe manquerait un défaut plus petit que lui. Ici, une face est coupée en deux tant qu'elle
/// peut cacher un écart plus grand que le pire connu : un défaut de toute largeur est trouvé.
fn farthest(from: &[[DVec3; 3]], to: &[[DVec3; 3]]) -> Result<(f64, DVec3), DVec3> {
    let mut worst = (0.0, from[0][0]);
    match search(from, &Surface::new(to), &mut worst) {
        Ok(ceiling) => Ok((worst.0.max(ceiling), worst.1)),
        Err(_) if worst.0 > ALLOWED_M => Ok(worst),
        Err(at) => Err(at),
    }
}

/// Met à jour le pire point mesuré ; rend le plus grand écart que les morceaux non coupés peuvent
/// encore cacher.
fn search(from: &[[DVec3; 3]], surface: &Surface, worst: &mut (f64, DVec3)) -> Result<f64, DVec3> {
    let mut left = MAX_POINTS;
    let mut measure = |at: DVec3, worst: &mut (f64, DVec3)| -> Result<_, DVec3> {
        left = left.checked_sub(1).ok_or(at)?;
        let (distance, nearest) = surface.nearest(at);
        if distance > worst.0 {
            *worst = (distance, at);
        }
        if worst.0 > ALLOWED_M {
            left = left.min(POINTS_ONCE_TOO_FAR);
        }
        Ok((distance, nearest))
    };
    for corner in from.iter().flatten() {
        measure(*corner, worst)?;
    }
    let mut ceiling: f64 = 0.0;
    let mut pieces = vec![];
    for face in from {
        pieces.push(*face);
        while let Some([a, b, c]) = pieces.pop() {
            let middle = (a + b + c) / 3.0;
            let (distance, nearest) = measure(middle, worst)?;
            // Deux majorants : on ne s'éloigne pas plus vite qu'on ne se déplace ; et la distance à un
            // seul triangle, forme convexe, est la plus grande à un coin.
            let corners = [a, b, c];
            let reach = corners.map(|p| p.distance(middle));
            let single = corners.map(|p| nearest.distance_to_local_point(p, true));
            let most = |d: [f64; 3]| d.into_iter().fold(0.0, f64::max);
            let bound = (distance + most(reach)).min(most(single));
            if bound <= (worst.0 + PRECISION_M).max(SMALL_M) {
                ceiling = ceiling.max(bound);
                continue;
            }
            // Le plus long côté en deux.
            let sides = [(a, b, c), (b, c, a), (c, a, b)];
            let long = |s: &(DVec3, DVec3, DVec3)| s.0.distance_squared(s.1);
            let (p, q, other) = sides
                .into_iter()
                .max_by(|x, y| long(x).total_cmp(&long(y)))
                .unwrap_or(sides[0]);
            let half = (p + q) / 2.0;
            pieces.extend([[p, half, other], [half, q, other]]);
        }
    }
    Ok(ceiling)
}

struct Surface {
    triangles: Vec<Triangle>,
    tree: Bvh,
}

impl Surface {
    fn new(mesh: &[[DVec3; 3]]) -> Self {
        let triangles: Vec<_> = mesh.iter().map(|t| Triangle::from(*t)).collect();
        let boxes: Vec<_> = triangles
            .iter()
            .map(|t| {
                let (low, high) = (t.a.min(t.b).min(t.c), t.a.max(t.b).max(t.c));
                // Épaisseur : l'arbre se construit d'après les volumes, tous nuls sur un sol plat.
                let pad = 1e-6 + 0.01 * (high - low).max_element();
                Aabb::new(low - pad, high + pad)
            })
            .collect();
        Self {
            tree: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes),
            triangles,
        }
    }

    fn nearest(&self, at: DVec3) -> (f64, &Triangle) {
        let project = |t: u32, _| Some(self.triangles[t as usize].project_local_point(at, true));
        let found = self.tree.project_point(at, f64::MAX, project);
        // Le maillage n'est pas vide : il y a toujours un plus proche.
        let (rank, (_, seen)) = found.expect("maillage non vide");
        (seen.point.distance(at), &self.triangles[rank as usize])
    }
}
