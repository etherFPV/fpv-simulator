//! Pilote d'une poursuite : il règle son allure pour rester derrière le drone de tête.
use std::collections::VecDeque;

/// Écart visé, au milieu de la zone qui compte [supposé].
const AIM_M: f64 = 8.0;
/// Allure ajoutée par mètre d'écart en trop, et par m/s dont l'écart grandit [supposé].
const PER_METRE: f64 = 0.06;
const PER_SPEED: f64 = 0.05;
const SLOWEST: f64 = 0.3;
/// Pour se rattraper, un peu plus que la vitesse prévue par le tracé, à tous les niveaux [supposé].
pub const FASTEST: f64 = 1.1;

/// Un vol, du décollage à la chute.
pub struct Pursuit {
    /// Allure qui, seule, garderait l'écart.
    cruise: f64,
    /// Il voit l'écart avec ce retard ; jamais dans la stabilisation.
    reaction_s: f64,
    /// Écarts vus, avec leur date, du plus ancien au plus récent.
    seen: VecDeque<(f64, f64)>,
}

impl Pursuit {
    /// `cruise` : vitesse du drone de tête sur celle du tracé.
    pub fn new(cruise: f64, reaction_s: f64) -> Self {
        Self {
            cruise: cruise.clamp(SLOWEST, FASTEST),
            reaction_s,
            seen: VecDeque::new(),
        }
    }

    /// Allure à prendre maintenant : une part de la vitesse prévue du tracé.
    pub fn pace(&mut self, time_s: f64, gap_m: f64) -> f64 {
        self.seen.push_back((time_s, gap_m));
        // Garde deux écarts d'avant le retard : ils donnent aussi la tendance.
        let latest = time_s - self.reaction_s;
        while self.seen.get(2).is_some_and(|s| s.0 <= latest) {
            self.seen.pop_front();
        }
        let (old, new) = (self.seen[0], self.seen.get(1).copied());
        let new = new.filter(|s| s.0 <= latest && s.0 > old.0);
        let growth = new.map_or(0.0, |n| (n.1 - old.1) / (n.0 - old.0));
        let gap = new.map_or(old.1, |n| n.1);
        let pace = self.cruise + PER_METRE * (gap - AIM_M) + PER_SPEED * growth;
        pace.clamp(SLOWEST, FASTEST)
    }
}
