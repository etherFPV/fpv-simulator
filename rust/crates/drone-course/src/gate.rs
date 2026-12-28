use serde::{Deserialize, Serialize};

/// Objet à franchir.
///
/// # Orientation
///
/// - **Sens de passage** : `azimuth_deg`, puis `tilt_deg` relève (positif) ou
///   abaisse (négatif) ce sens. `tilt_deg` est l'angle entre le sens de passage
///   et l'horizontale : 0 pour un portique debout, -90 pour un plongeon.
/// - **Axe d'inclinaison** : l'horizontale qui traverse `center_m` et pointe vers
///   la **droite** du sens de passage. `tilt_deg` tourne autour de cet axe selon
///   la règle de la main droite. La largeur reste donc toujours horizontale.
/// - Avec a l'azimut et t l'inclinaison :
///   avant = (cos a cos t, sin a cos t, sin t), gauche = (-sin a, cos a, 0),
///   haut = (-cos a sin t, -sin a sin t, cos t).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    /// Identifiant unique, non vide.
    pub id: String,
    pub kind: GateKind,
    pub center_m: [f64; 3],
    pub azimuth_deg: f64,
    /// Entre -90 et 90. Zéro obligatoire pour un drapeau ou une haie.
    pub tilt_deg: f64,
    pub width_m: f64,
    pub height_m: f64,
    /// Côté où passer, vu dans le sens de l'azimut, quel que soit le sens du
    /// passage. Obligatoire pour un drapeau, interdit sinon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GateKind {
    /// Le rectangle est l'ouverture à traverser, bords compris.
    Gate,
    /// `center_m` est sur le mât. On passe dans le demi-plan vertical situé du
    /// côté `side`, sans limite de hauteur ni d'éloignement. Largeur et hauteur
    /// décrivent l'objet et ne limitent pas le passage.
    Flag,
    /// Le rectangle est l'obstacle. On passe au-dessus de son bord haut, dans sa
    /// largeur, sans limite de hauteur.
    Hurdle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

/// Franchissement du plan d'un objet, dans ses limites.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// Instant dans le segment, de 0 (`p0`) à 1 (`p1`).
    pub t: f64,
    /// Vrai dans le sens de l'azimut.
    pub forward: bool,
}

/// Le plan de l'objet, coupé même hors de ses limites.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneCrossing {
    /// Comme [`Crossing::t`].
    pub t: f64,
    /// Vrai dans le sens de l'azimut.
    pub forward: bool,
    /// Écarts depuis le centre, vus dans le sens de l'azimut, quel que soit le sens du passage.
    pub left_m: f64,
    pub up_m: f64,
    /// Dans les limites : l'objet est franchi.
    pub inside: bool,
}

impl Gate {
    /// Franchissement de cet objet par le segment `p0` → `p1`, en mètres ENU.
    ///
    /// Un point situé exactement sur le plan compte du côté « après » (vers
    /// l'azimut). Un pas qui finit sur le plan et le suivant qui en part ne
    /// donnent donc qu'un seul franchissement au total, dans les deux sens.
    /// Glisser le long du plan n'en donne aucun.
    ///
    /// Le sens est rendu, pas jugé : c'est à l'appelant de le comparer au
    /// passage attendu. Une coordonnée non finie ne franchit rien.
    pub fn crossed(&self, p0: [f64; 3], p1: [f64; 3]) -> Option<Crossing> {
        let c = self.plane_crossed(p0, p1).filter(|c| c.inside)?;
        Some(Crossing {
            t: c.t,
            forward: c.forward,
        })
    }

    /// Comme [`Gate::crossed`], mais aussi hors des limites : dit où le plan est coupé.
    pub fn plane_crossed(&self, p0: [f64; 3], p1: [f64; 3]) -> Option<PlaneCrossing> {
        let [ahead, left, up] = self.axes();
        let from_center = |p: [f64; 3]| std::array::from_fn(|i| p[i] - self.center_m[i]);
        let (r0, r1): ([f64; 3], [f64; 3]) = (from_center(p0), from_center(p1));
        if !r0.iter().chain(&r1).all(|v| v.is_finite()) {
            return None;
        }

        let (d0, d1) = (dot(ahead, r0), dot(ahead, r1));
        let forward = match (d0 >= 0.0, d1 >= 0.0) {
            (false, true) => true,
            (true, false) => false,
            _ => return None,
        };
        let t = d0 / (d0 - d1);
        let hit = std::array::from_fn(|i| r0[i] + t * (r1[i] - r0[i]));
        let (left_m, up_m) = (dot(left, hit), dot(up, hit));
        Some(PlaneCrossing {
            t,
            forward,
            left_m,
            up_m,
            inside: self.allows(left_m, up_m),
        })
    }

    /// Distance d'un point du plan au bord de l'ouverture, négative dehors. `None` pour un
    /// drapeau ou une haie.
    pub fn edge_distance(&self, left_m: f64, up_m: f64) -> Option<f64> {
        let side = self.width_m / 2.0 - left_m.abs();
        let height = self.height_m / 2.0 - up_m.abs();
        let distance = if side < 0.0 && height < 0.0 {
            -(side * side + height * height).sqrt()
        } else {
            side.min(height)
        };
        (self.kind == GateKind::Gate).then_some(distance)
    }

    /// Le point du plan, mesuré depuis le centre, est-il dans les limites ?
    fn allows(&self, left: f64, up: f64) -> bool {
        let in_width = left.abs() <= self.width_m / 2.0;
        match self.kind {
            GateKind::Gate => in_width && up.abs() <= self.height_m / 2.0,
            GateKind::Hurdle => in_width && up >= self.height_m / 2.0,
            GateKind::Flag => match self.side {
                Some(Side::Left) => left >= 0.0,
                Some(Side::Right) => left <= 0.0,
                None => false,
            },
        }
    }

    /// Avant, gauche et haut, selon les formules de [`Gate`].
    fn axes(&self) -> [[f64; 3]; 3] {
        let (sa, ca) = self.azimuth_deg.to_radians().sin_cos();
        let (st, ct) = self.tilt_deg.to_radians().sin_cos();
        [
            [ca * ct, sa * ct, st],
            [-sa, ca, 0.0],
            [-ca * st, -sa * st, ct],
        ]
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
