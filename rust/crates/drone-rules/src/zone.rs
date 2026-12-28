use serde::{Deserialize, Serialize};

/// Le générateur prolonge le sol de 50 m autour d'une carte ouverte : cette bande prévient le
/// pilote. Une carte fermée n'en a pas. Limite connue : rien ne dit
/// qu'une carte est fermée, donc une salle de plus de 100 m avertit près de ses murs.
const EDGE_M: f64 = 50.0;

/// Rectangle vu de dessus où la carte a un décor. Au-delà, il n'y a plus de sol. Pas de plafond.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Inside,
    /// Dans la bande de bord : avertir.
    NearEdge,
    Outside,
}

impl Zone {
    pub fn place(&self, x: f64, y: f64) -> Place {
        // Le plus petit écart au bord, négatif dehors.
        let gap = |p: f64, k: usize| (p - self.min[k]).min(self.max[k] - p);
        let gap = gap(x, 0).min(gap(y, 1));
        let open = (0..2).all(|k| self.max[k] - self.min[k] > 2.0 * EDGE_M);
        if gap < 0.0 {
            Place::Outside
        } else if open && gap < EDGE_M {
            Place::NearEdge
        } else {
            Place::Inside
        }
    }
}
