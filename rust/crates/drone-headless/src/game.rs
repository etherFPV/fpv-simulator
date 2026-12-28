//! Événements du mode de jeu, une ligne chacun : le vol et son rejeu doivent donner les mêmes.
use drone_runtime::GameEvent;

pub fn line(step: u64, e: &GameEvent) -> String {
    format!("  jeu {step} {e:?}")
}
