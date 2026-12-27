//! D'où l'on regarde : du point de l'image au rayon, et du monde à l'image.
use glam::{DVec3, dvec3};

pub struct Camera {
    /// Œil, ou centre du plan de départ des rayons parallèles.
    pub from: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub ahead: DVec3,
    /// Points d'image par mètre ; en perspective, par mètre à un mètre de l'œil.
    pub scale: f64,
    pub perspective: bool,
    /// Milieu de l'image.
    pub middle: [f64; 2],
    /// Rien ne se voit au-dessus de cette altitude.
    pub cut_z: Option<f64>,
}

impl Camera {
    /// Regarde dans la direction `ahead`, le haut de l'image vers le ciel ou vers le nord.
    pub fn axes(ahead: DVec3) -> [DVec3; 3] {
        let up = if ahead.z.abs() > 0.999 {
            DVec3::Y
        } else {
            DVec3::Z
        };
        let right = ahead.cross(up).normalize();
        [right, right.cross(ahead), ahead]
    }

    /// Rayons parallèles, réglés pour que tous les points tiennent dans l'image, avec un bord.
    pub fn fitted(ahead: DVec3, points: &[DVec3], [w, h]: [usize; 2], cut_z: Option<f64>) -> Self {
        let [right, up, ahead] = Self::axes(ahead);
        let range = |axis: DVec3| {
            let on = points.iter().map(|p| p.dot(axis));
            on.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(x), b.max(x))
            })
        };
        let ((x0, x1), (y0, y1), (z0, _)) = (range(right), range(up), range(ahead));
        let (w, h) = (w as f64, h as f64);
        let scale = ((w - 40.0) / (x1 - x0).max(1.0)).min((h - 60.0) / (y1 - y0).max(1.0));
        Self {
            from: right * (x0 + x1) / 2.0 + up * (y0 + y1) / 2.0 + ahead * (z0 - 1.0),
            right,
            up,
            ahead,
            scale,
            perspective: false,
            middle: [w / 2.0, h / 2.0 + 8.0],
            cut_z,
        }
    }

    /// Départ et direction du rayon qui passe par ce point de l'image.
    pub fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
        let across = self.right * (x - self.middle[0]) - self.up * (y - self.middle[1]);
        let across = across / self.scale;
        let (from, toward) = if self.perspective {
            (self.from, (self.ahead + across).normalize())
        } else {
            (self.from + across, self.ahead)
        };
        // Coupe : le rayon commence sous le plan.
        match self.cut_z {
            Some(z) if from.z > z && toward.z < 0.0 => {
                (from + toward * ((z - from.z) / toward.z), toward)
            }
            _ => (from, toward),
        }
    }

    /// Place dans l'image ; rien pour un point derrière l'œil.
    pub fn project(&self, p: DVec3) -> Option<[f64; 2]> {
        let to = p - self.from;
        let far = if self.perspective {
            to.dot(self.ahead)
        } else {
            1.0
        };
        (far > 0.05).then(|| {
            [
                self.middle[0] + to.dot(self.right) * self.scale / far,
                self.middle[1] - to.dot(self.up) * self.scale / far,
            ]
        })
    }
}

/// Direction de regard, plongeante, vers cet azimut.
pub fn slanted(azimuth_deg: f64) -> DVec3 {
    let (s, c) = libm::sincos(azimuth_deg.to_radians());
    // Isométrie : un tiers de la direction sur chaque axe.
    let flat = (2.0f64 / 3.0).sqrt();
    dvec3(c * flat, s * flat, -(1.0f64 / 3.0).sqrt())
}
