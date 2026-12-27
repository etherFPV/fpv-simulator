/// Table linéaire par morceaux, bornée aux extrémités. Abscisses strictement croissantes.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    x: Vec<f64>,
    y: Vec<f64>,
}

impl Table {
    /// `None` si les longueurs diffèrent, s'il y a moins de deux points, si une valeur
    /// n'est pas finie ou si les abscisses ne croissent pas.
    pub fn new(x: &[f64], y: &[f64]) -> Option<Self> {
        let ok = x.len() >= 2
            && x.len() == y.len()
            && x.iter().chain(y).all(|v| v.is_finite())
            && x.windows(2).all(|w| w[0] < w[1]);
        ok.then(|| Self {
            x: x.into(),
            y: y.into(),
        })
    }

    pub fn at(&self, x: f64) -> f64 {
        let last = self.x.len() - 1;
        if x >= self.x[last] {
            return self.y[last];
        }
        // Un NaN tombe ici aussi : la valeur reste bornée.
        if x.is_nan() || x <= self.x[0] {
            return self.y[0];
        }
        let i = self.x.partition_point(|v| *v <= x) - 1;
        let t = (x - self.x[i]) / (self.x[i + 1] - self.x[i]);
        self.y[i] + t * (self.y[i + 1] - self.y[i])
    }

    pub fn x(&self) -> &[f64] {
        &self.x
    }

    pub fn y(&self) -> &[f64] {
        &self.y
    }
}
