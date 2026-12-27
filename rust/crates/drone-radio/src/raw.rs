//! État brut d'un appareil : la dernière valeur de chaque axe et de chaque bouton.

/// Nombre de codes d'axes possibles sous Linux.
pub const AXIS_COUNT: usize = 64;
/// Nombre de codes de boutons possibles sous Linux.
pub const BUTTON_COUNT: usize = 768;

/// Valeurs brutes, indexées par les codes Linux. Un code hors limites se lit 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawState {
    pub(crate) axes: [i32; AXIS_COUNT],
    pub(crate) buttons: [u64; BUTTON_COUNT / 64],
}

impl Default for RawState {
    fn default() -> Self {
        Self {
            axes: [0; AXIS_COUNT],
            buttons: [0; BUTTON_COUNT / 64],
        }
    }
}

impl RawState {
    pub fn axis(&self, code: u16) -> i32 {
        self.axes.get(usize::from(code)).copied().unwrap_or(0)
    }

    pub fn button(&self, code: u16) -> bool {
        self.buttons
            .get(usize::from(code / 64))
            .is_some_and(|word| word >> (code % 64) & 1 == 1)
    }

    /// Un code hors limites est ignoré.
    pub fn set_axis(&mut self, code: u16, value: i32) {
        if let Some(axis) = self.axes.get_mut(usize::from(code)) {
            *axis = value;
        }
    }

    /// Un code hors limites est ignoré.
    pub fn set_button(&mut self, code: u16, pressed: bool) {
        if let Some(word) = self.buttons.get_mut(usize::from(code / 64)) {
            let bit = 1 << (code % 64);
            *word = if pressed { *word | bit } else { *word & !bit };
        }
    }
}
